//! Durable, server-scoped gallery state. The serial cursor prevents a rejected
//! or revoked proposal being offered again after either device reconnects.
use super::*;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Journal {
    server: PublicKey,
    device: PublicKey,
    signed: Option<Signed>,
    pending: Vec<Suggestion>,
    serial: u64,
    delivered: u64,
    seen: BTreeMap<PublicKey, u64>,
}

#[derive(Clone)]
pub(crate) struct Gallery {
    pub catalog: Catalog,
    pub signed: Option<Signed>,
    pub pending: Vec<Suggestion>,
    pub pictures: HashMap<String, Picture>,
    serial: u64,
    pub delivered: u64,
    pub seen: BTreeMap<PublicKey, u64>,
}

impl Gallery {
    pub fn empty(server: PublicKey) -> Self {
        Self {
            catalog: Catalog {
                server,
                revision: 0,
                images: Vec::new(),
                display: None,
            },
            pending: Vec::new(),
            signed: None,
            pictures: HashMap::new(),
            serial: 0,
            delivered: 0,
            seen: BTreeMap::new(),
        }
    }

    pub fn view(&self) -> View {
        View {
            ready: true,
            revision: self.catalog.revision,
            images: self.catalog.images.clone(),
            display: self.catalog.display.clone(),
            pending: self.pending.clone(),
            delivered: self.delivered,
            pictures: self.pictures.clone(),
            owner_offset_ms: 0,
        }
    }

    pub fn snapshot(&self, device: PublicKey) -> Result<Snapshot> {
        let journal = serde_json::to_vec(&Journal {
            server: self.catalog.server,
            device,
            signed: self.signed.clone(),
            pending: self.pending.clone(),
            serial: self.serial,
            delivered: self.delivered,
            seen: self.seen.clone(),
        })?;
        Ok(Snapshot {
            journal,
            images: self.pictures.values().map(|p| p.data.clone()).collect(),
        })
    }

    pub fn restore(server: PublicKey, device: PublicKey, snapshot: Snapshot) -> Result<Self> {
        let mut gallery = Self::empty(server);
        if snapshot.journal.is_empty() {
            return Ok(gallery);
        }
        ensure!(
            snapshot.journal.len() <= 64 * 1024
                && snapshot.images.len() <= MAX_APPROVED + MAX_PENDING,
            "Galeria de fundos muito grande."
        );
        let journal: Journal = serde_json::from_slice(&snapshot.journal)?;
        ensure!(journal.server == server, "Galeria de outro servidor.");
        if let Some(signed) = journal.signed {
            gallery.catalog = Catalog::open(server, &signed)?;
            gallery.signed = Some(signed);
        }
        // A restored gallery under a new identity may keep the public catalog,
        // but it must never inherit private material or an old outbox.
        if journal.device == device {
            ensure!(
                journal.pending.len() <= MAX_PENDING
                    && journal.seen.len() <= crate::access::MAX_DEVICES
                    && (device == server || journal.seen.is_empty()),
                "Fila de fundos inválida."
            );
            for (i, item) in journal.pending.iter().enumerate() {
                item.image.check()?;
                ensure!(
                    item.serial != 0
                        && (if device == server {
                            item.author != server
                                && journal
                                    .seen
                                    .get(&item.author)
                                    .is_some_and(|n| item.serial <= *n)
                        } else {
                            item.author == device && item.serial <= journal.serial
                        })
                        && !journal.pending[..i]
                            .iter()
                            .any(|p| p.author == item.author && p.serial == item.serial),
                    "Envio de fundo inválido."
                );
            }
            gallery.pending = journal.pending;
            gallery.seen = journal.seen;
            gallery.delivered = journal.delivered;
            gallery.serial = journal.serial;
        }
        for bytes in snapshot.images {
            // A missing or broken approved file must be fetched again. The
            // signed catalog and, in particular, its removals stay intact.
            if let Ok(picture) = Picture::from_jpeg(bytes)
                && gallery.references(picture.description())
            {
                gallery
                    .pictures
                    .insert(picture.description.hash.clone(), picture);
            }
        }
        gallery
            .pending
            .retain(|s| gallery.pictures.contains_key(&s.image.hash));
        Ok(gallery)
    }

    fn references(&self, file: &Artwork) -> bool {
        self.catalog.images.contains(file) || self.pending.iter().any(|s| &s.image == file)
    }

    pub fn insert(&mut self, picture: Picture) -> Result<()> {
        ensure!(
            self.references(picture.description()),
            "O fundo recebido não confere."
        );
        self.pictures
            .insert(picture.description.hash.clone(), picture);
        Ok(())
    }

    pub fn collect(&mut self) {
        self.pictures.retain(|_, p| {
            self.catalog.images.contains(p.description())
                || self.pending.iter().any(|s| &s.image == p.description())
        });
    }

    fn publish(&mut self, key: &SecretKey) -> Result<()> {
        ensure!(
            self.catalog.server == key.public(),
            "Apenas o proprietário pode definir os fundos."
        );
        self.catalog.revision = self
            .catalog
            .revision
            .checked_add(1)
            .context("Revisão esgotada.")?;
        self.catalog.validate(key.public())?;
        self.signed = Some(Signed::make(key, "wall-gallery", &self.catalog)?);
        Ok(())
    }

    pub fn adopt(&mut self, catalog: Catalog, signed: Signed) {
        self.catalog = catalog;
        self.signed = Some(signed);
        // The new gallery may include a locally submitted copy. Reuse it
        // only once the owner has signed the matching hash and length.
        self.pending
            .retain(|s| !self.catalog.images.contains(&s.image));
        self.collect();
    }

    /// Called on a private staging copy before the corresponding bytes are
    /// validated and stored. A failed write must not advance the cursor.
    pub fn receive(&mut self, item: Suggestion) -> Result<()> {
        let seen = self.seen.get(&item.author).copied().unwrap_or_default();
        ensure!(
            item.author != self.catalog.server && item.serial > seen,
            "Proposta de fundo já processada."
        );
        item.image.check()?;
        if !self.catalog.images.contains(&item.image)
            && !self
                .pending
                .iter()
                .any(|s| s.author == item.author && s.image == item.image)
        {
            ensure!(
                self.pending.len() < MAX_PENDING,
                "A fila de análise está cheia."
            );
            self.pending.push(item.clone());
        }
        self.seen.insert(item.author, item.serial);
        Ok(())
    }

    pub fn review_summary(&self, to: PublicKey) -> (u64, Vec<u64>) {
        (
            self.seen.get(&to).copied().unwrap_or_default(),
            self.pending
                .iter()
                .filter(|s| s.author == to)
                .map(|s| s.serial)
                .collect(),
        )
    }

    pub fn acknowledge(&mut self, seen: u64, ids: &[u64]) -> bool {
        let n = self.pending.len();
        self.pending
            .retain(|s| s.serial > seen || ids.contains(&s.serial));
        let changed = n != self.pending.len() || self.delivered != seen;
        self.delivered = seen;
        self.serial = self.serial.max(seen);
        self.collect();
        changed
    }

    fn approve(&mut self, file: Artwork) -> Result<()> {
        ensure!(
            self.catalog.images.len() < MAX_APPROVED,
            "A galeria está cheia. Revogue uma foto antes de adicionar outra."
        );
        ensure!(
            !self.catalog.images.contains(&file),
            "Essa imagem já está na galeria."
        );
        self.pending.retain(|s| s.image != file);
        self.catalog.images.push(file);
        Ok(())
    }

    /// Stage a local action atomically. Only the store worker's successful
    /// checkpoint makes the resulting state visible to the UI and peers.
    pub fn change(&self, key: &SecretKey, action: Request) -> Result<Self> {
        let author = key.public();
        let owner = self.catalog.server == author;
        ensure!(
            owner || matches!(action, Request::Submit(_)),
            "Só o proprietário pode gerenciar os fundos."
        );
        let mut next = self.clone();
        let mut publish = owner;
        match action {
            Request::Submit(images) => {
                ensure!(
                    (1..=MAX_PENDING).contains(&images.len()),
                    "Escolha até 12 fotos."
                );
                for picture in images {
                    let file = picture.description.clone();
                    if owner {
                        next.approve(file)?;
                    } else {
                        ensure!(
                            next.pending.len() < MAX_PENDING,
                            "Há 12 fotos em análise. Aguarde a decisão do proprietário."
                        );
                        ensure!(
                            !next.catalog.images.contains(&file)
                                && !next.pending.iter().any(|s| s.image == file),
                            "Essa imagem já está na galeria ou em análise."
                        );
                        next.serial = next
                            .serial
                            .checked_add(1)
                            .context("Envios esgotados.")?
                            .max(now());
                        next.pending.push(Suggestion {
                            author,
                            serial: next.serial,
                            image: file,
                        });
                    }
                    next.insert(picture)?;
                }
            }
            Request::Review {
                author,
                serial,
                approve,
            } => {
                let pos = next
                    .pending
                    .iter()
                    .position(|s| s.author == author && s.serial == serial)
                    .context("Esta imagem já foi analisada.")?;
                let item = next.pending.remove(pos);
                publish = approve;
                if approve {
                    next.approve(item.image)?;
                }
            }
            Request::Revoke(hash) => {
                let pos = next
                    .catalog
                    .images
                    .iter()
                    .position(|i| i.hash == hash)
                    .context("Essa foto não está mais na galeria.")?;
                next.catalog.images.remove(pos);
                if let Some(display) = &mut next.catalog.display {
                    display.remove(&hash, now());
                }
            }
            Request::Show {
                slides,
                seconds,
                shade,
            } => {
                next.catalog.display =
                    if slides.is_empty() {
                        None
                    } else {
                        ensure!(
                            slides.iter().all(|id| PRESETS.contains(&id.as_str())
                                || next.pictures.contains_key(id)),
                            "Aguarde o download das imagens."
                        );
                        Some(Display {
                            slides,
                            seconds,
                            since: now(),
                            shade,
                        })
                    };
            }
        }
        if publish {
            next.publish(key)?;
        }
        next.collect();
        Ok(next)
    }
}
