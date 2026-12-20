//! Bounded requests. A public transfer uses serial zero, a private transfer
//! requires the exact submission and a direct owner link. Check every chunk
//! against the current membership, scope and gallery, including after edits.
use super::*;

impl Engine<'_> {
    pub(super) fn wall_file(&self, to: PublicKey, serial: u64, hash: &str) -> Option<&Picture> {
        if !self.wall_link(to) {
            return None;
        }
        let gallery = &self.wall.current;
        let picture = gallery.pictures.get(hash)?;
        let eligible = if serial == 0 {
            gallery.catalog.images.contains(picture.description())
        } else {
            to == self.info.server
                && gallery.pending.iter().any(|p| {
                    p.serial == serial
                        && p.author == self.m.me.device
                        && &p.image == picture.description()
                })
        };
        eligible.then_some(picture)
    }

    pub(super) fn send_wall_files(&mut self) {
        // One chunk per link per tick. Round-robin across links and never
        // spend more than two chunks in a tick on gallery transfers.
        let in_call = self.presence.room != 0;
        if self.wall.writing && self.wall.reply.is_some() {
            // Don't keep sending a private or revoked image while its local
            // removal is being committed. Recheck eligibility on completion.
            return;
        }
        if in_call
            && self
                .wall
                .last_upload
                .is_some_and(|t| t.elapsed() < Duration::from_millis(190))
        {
            return;
        }
        let mut targets: Vec<_> = self
            .peers
            .iter()
            .filter(|(_, p)| p.wall.upload.is_some() && p.bulk_ready())
            .map(|(&key, p)| (p.wall.last_chunk, key))
            .collect();
        targets.sort_unstable();
        for (_, key) in targets.into_iter().take(if in_call { 1 } else { 2 }) {
            let mut upload = self
                .peers
                .get_mut(&key)
                .unwrap()
                .wall
                .upload
                .take()
                .unwrap();
            let Some(file) = self.wall_file(key, upload.serial, &upload.hash) else {
                continue;
            };
            let len = file.bytes().len();
            let end = (upload.offset + CHUNK).min(len);
            let frame = Frame::Chunk {
                request: upload.request,
                offset: upload.offset as u32,
                data: encode(&file.bytes()[upload.offset..end]),
            };
            let link = &mut self.peers.get_mut(&key).unwrap().wall;
            link.last_chunk = Some(Instant::now());
            self.wall.last_upload = link.last_chunk;
            if end < len {
                upload.offset = end;
                link.upload = Some(upload);
            }
            self.wall_frame(key, frame);
        }
    }

    fn wall_source(&self, from: PublicKey, serial: u64, image: &Artwork) -> bool {
        if !self.wall_link(from) {
            return false;
        }
        let link = &self.peers[&from].wall;
        if link.failed.is_some_and(|t| t.elapsed() < RETRY) {
            return false;
        }
        let gallery = &self.wall.current;
        if serial == 0 {
            let catalog = &gallery.catalog;
            !gallery.pictures.contains_key(&image.hash)
                && link.inventory.0 == catalog.revision
                && catalog
                    .images
                    .iter()
                    .position(|i| i == image)
                    .is_some_and(|i| link.inventory.1 & (1 << i) != 0)
        } else {
            self.info.owned_by(self.m.me.device)
                && serial > gallery.seen.get(&from).copied().unwrap_or_default()
                && gallery.pending.len() < MAX_PENDING
                && link
                    .suggestion
                    .as_ref()
                    .is_some_and(|s| s.author == from && s.serial == serial && &s.image == image)
        }
    }

    fn wall_request(&mut self, source: PublicKey, serial: u64, image: Artwork) {
        let request = random_id();
        self.wall_frame(
            source,
            Frame::Get {
                request,
                serial,
                hash: image.hash.clone(),
            },
        );
        self.wall.download = Some(Download {
            request,
            source,
            last: Instant::now(),
            serial,
            image,
            data: Vec::new(),
        });
    }

    pub(super) fn fetch_wall(&mut self) -> Result<()> {
        if let Some(d) = self.wall.download.take() {
            if d.last.elapsed() > RETRY {
                if let Some(p) = self.peers.get_mut(&d.source) {
                    p.wall.failed = Some(Instant::now());
                }
            } else if self.wall_source(d.source, d.serial, &d.image) {
                if d.data.len() == d.image.size as usize {
                    let mut next = self.wall.current.clone();
                    if d.serial != 0 {
                        next.receive(Suggestion {
                            author: d.source,
                            serial: d.serial,
                            image: d.image.clone(),
                        })?;
                    }
                    self.wall.save(next, Some((d.image, d.data)))?;
                    self.wall.checking = Some(d.source);
                } else {
                    self.wall.download = Some(d);
                }
                return Ok(());
            }
        }
        if self.info.owned_by(self.m.me.device) {
            for (&key, peer) in &self.peers {
                let Some(s) = &peer.wall.suggestion else {
                    continue;
                };
                if !self.wall_source(key, s.serial, &s.image) {
                    continue;
                }
                if self.wall.current.catalog.images.contains(&s.image) {
                    let mut next = self.wall.current.clone();
                    next.receive(s.clone())?;
                    return self.wall.save(next, None);
                }
                self.wall_request(key, s.serial, s.image.clone());
                return Ok(());
            }
        }
        let gallery = &self.wall.current;
        let active = self
            .wall
            .view
            .current()
            .map(|(display, index, _)| &display.slides[index]);
        let images = &gallery.catalog.images;
        for image in images
            .iter()
            .filter(|i| Some(&i.hash) == active)
            .chain(images)
        {
            if gallery.pictures.contains_key(&image.hash) {
                continue;
            }
            if let Some(source) = self
                .peers
                .keys()
                .copied()
                .find(|&k| self.wall_source(k, 0, image))
            {
                self.wall_request(source, 0, image.clone());
                break;
            }
        }
        Ok(())
    }

    pub(super) fn wall_chunk(
        &mut self,
        from: PublicKey,
        request: u64,
        offset: u32,
        data: &str,
    ) -> Result<()> {
        ensure!(
            request != 0 && !data.is_empty() && data.len() <= (CHUNK * 4).div_ceil(3),
            "Invalid gallery chunk"
        );
        let Some(d) = &self.wall.download else {
            return Ok(());
        };
        if d.request != request || d.source != from || !self.wall_source(from, d.serial, &d.image) {
            return Ok(());
        }
        let part = decode(data)?;
        let d = self.wall.download.as_mut().unwrap();
        let left = d.image.size as usize - d.data.len();
        ensure!(
            left > 0 && offset as usize == d.data.len() && part.len() == CHUNK.min(left),
            "Invalid gallery chunk offset or length"
        );
        d.data.extend_from_slice(&part);
        d.last = Instant::now();
        Ok(())
    }
}
