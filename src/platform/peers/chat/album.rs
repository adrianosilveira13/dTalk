//! The personal sticker collection contains only explicit imports. It is
//! scoped to the current device and server, separate from chat history.
//! Hidden local labels and the source path are never part of a post.
use super::*;
use anyhow::Context;
use peer_rooms::attachment::File;

pub const STICKER: &str = "Manga-Sticker.png";
const GIF: &str = "Manga.gif";
const MAX_ITEMS: usize = 48;
const ALBUM_BYTES: usize = 16 * 1024 * 1024;
const MAX_SEALED: u64 = (ALBUM_BYTES + 128 * 1024) as u64;
const MAX_ITEM: usize = 4 * 1024 * 1024;
static ACCESS: Mutex<()> = Mutex::new(());

#[derive(Clone)]
pub struct Item {
    pub name: String,
    pub favorite: bool,
    pub animated: bool,
    data: Arc<[u8]>,
}

impl Item {
    pub fn new(name: String, data: Vec<u8>) -> Result<Self> {
        ensure!(
            (1..=MAX_ITEM).contains(&data.len()) && valid_name(&name),
            INVALID
        );
        let animated = match image::guess_format(&data)? {
            image::ImageFormat::Png => false,
            image::ImageFormat::Gif => true,
            _ => anyhow::bail!(INVALID),
        };
        Ok(Self {
            name,
            favorite: false,
            animated,
            data: data.into(),
        })
    }
    pub fn key(&self) -> [u8; 32] {
        *blake3::hash(&self.data).as_bytes()
    }
    pub fn attachment(&self) -> Result<File> {
        // Each send has a fresh transfer token, including repeat sends.
        File::new(
            if self.animated { GIF } else { STICKER }.into(),
            self.data.to_vec(),
        )
    }
}

fn valid_name(name: &str) -> bool {
    !name.trim().is_empty() && name.chars().count() <= 42 && name.chars().all(|c| !c.is_control())
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    name: String,
    favorite: bool,
    size: usize,
}

fn pack(items: &[Item]) -> Result<Zeroizing<Vec<u8>>> {
    ensure!(items.len() <= MAX_ITEMS, INVALID);
    let mut payload = 0usize;
    let mut header = Vec::new();
    for item in items {
        ensure!(valid_name(&item.name), INVALID);
        let size = item.data.len();
        payload += size;
        ensure!(payload <= ALBUM_BYTES, INVALID);
        header.push(Header {
            name: item.name.clone(),
            favorite: item.favorite,
            size,
        });
    }
    let index = serde_json::to_vec(&header)?;
    ensure!(index.len() <= 32 * 1024, INVALID);
    let mut bytes = Zeroizing::new(Vec::with_capacity(payload + 4 + index.len()));
    bytes.extend_from_slice(&(index.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&index);
    for item in items {
        bytes.extend_from_slice(&item.data);
    }
    Ok(bytes)
}

fn unpack(bytes: &[u8]) -> Result<Vec<Item>> {
    let (len, rest) = bytes.split_first_chunk::<4>().context(INVALID)?;
    let len = u32::from_le_bytes(*len) as usize;
    ensure!(len <= 32 * 1024, INVALID);
    let (header, mut payload) = rest.split_at_checked(len).context(INVALID)?;
    let entries: Vec<Header> = decode_record(header, INVALID)?;
    ensure!(
        entries.len() <= MAX_ITEMS && payload.len() <= ALBUM_BYTES,
        INVALID
    );
    let mut items = Vec::new();
    for h in entries {
        let (data, rest) = payload.split_at_checked(h.size).context(INVALID)?;
        let mut item = Item::new(h.name, data.to_vec())?;
        item.favorite = h.favorite;
        items.push(item);
        payload = rest;
    }
    ensure!(payload.is_empty(), INVALID);
    Ok(items)
}

#[derive(Clone)]
pub struct Album(Scope);

impl Archive {
    pub fn album(&self) -> Album {
        Album(self.scope.clone())
    }
}

pub enum Change {
    Read,
    Add(Item),
    Star([u8; 32]),
    Remove([u8; 32]),
}

impl Album {
    fn path(&self) -> PathBuf {
        self.0
            .root
            .join(format!("{}stickers.mgs", self.0.device_prefix()))
    }
    fn purpose(&self) -> Vec<u8> {
        [
            b"Manga/chat/stickers/1/".as_slice(),
            self.0.server.as_bytes(),
            self.0.device.as_bytes(),
        ]
        .concat()
    }
    fn read(&self) -> Result<Vec<Item>> {
        if !present(&self.0.root)? {
            return Ok(vec![]);
        }
        directory(&self.0.root, false)?;
        if !present(&self.path())? {
            return Ok(vec![]);
        }
        let clear = open(&bounded(&self.path(), MAX_SEALED)?, &self.purpose())?;
        unpack(&clear)
    }
    pub fn apply(&self, change: Change) -> Result<Vec<Item>> {
        let _guard = ACCESS.lock();
        let mut entries = self.read()?;
        match change {
            Change::Read => return Ok(entries),
            Change::Add(mut item) => {
                if let Some(i) = entries.iter().position(|v| v.data == item.data) {
                    item.favorite = entries.remove(i).favorite;
                }
                entries.insert(0, item);
            }
            Change::Star(key) => {
                let item = entries
                    .iter_mut()
                    .find(|v| v.key() == key)
                    .context(INVALID)?;
                item.favorite = !item.favorite;
            }
            Change::Remove(key) => {
                let i = entries
                    .iter()
                    .position(|v| v.key() == key)
                    .context(INVALID)?;
                entries.remove(i);
            }
        }
        if entries.is_empty() {
            remove_snapshot(&self.path())?;
        } else {
            let bytes = pack(&entries)?;
            let sealed = protect(&bytes, &self.purpose())?;
            ensure!(sealed.len() as u64 <= MAX_SEALED, INVALID);
            replace(&self.path(), &sealed)?;
        }
        Ok(entries)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_explicit_imports_are_shared_and_directory_cleanup_is_scoped() -> Result<()> {
        let root = std::env::temp_dir().join(format!("manga-album-{}", moxim::core::random_id()));
        let vault = LocalVault(root.clone());
        let (server, device, other) = (
            super::super::tests::key(),
            super::super::tests::key(),
            super::super::tests::key(),
        );
        let mut archive = Archive::new(&vault, server, device);
        let album = archive.album();
        let foreign = Archive::new(&vault, server, other).album();
        let different = Archive::new(&vault, other, device).album();
        let item = Item::new(
            "private local name".into(),
            include_bytes!("../../../../assets/manga.png").to_vec(),
        )?;
        let key = item.key();
        assert!(album.apply(Change::Read)?.is_empty());
        assert_ne!(
            item.attachment()?.info().token(),
            item.attachment()?.info().token()
        );
        assert_eq!(item.attachment()?.info().name, STICKER);
        album.apply(Change::Add(item.clone()))?;
        assert!(foreign.apply(Change::Read)?.is_empty());
        fs::copy(album.path(), foreign.path())?;
        assert!(foreign.apply(Change::Read).is_err());
        assert!(foreign.apply(Change::Add(item.clone())).is_err());
        fs::remove_file(foreign.path())?;
        assert!(!fs::read(album.path())?.windows(7).any(|b| b == b"private"));
        album.apply(Change::Star(key))?;
        let updated = album.apply(Change::Add(item.clone()))?;
        assert_eq!(updated.len(), 1);
        assert!(updated[0].favorite);
        assert!(album.apply(Change::Remove(key))?.is_empty());
        assert!(!present(&album.path())?);
        different.apply(Change::Add(item.clone()))?;
        album.apply(Change::Add(item))?;
        archive.erase_private()?;
        assert_eq!(album.apply(Change::Read)?.len(), 1);
        vault.forget_chat(server)?;
        assert!(album.apply(Change::Read)?.is_empty());
        assert_eq!(different.apply(Change::Read)?.len(), 1);
        fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn prevents_unbounded_or_incomplete_collection_imports() -> Result<()> {
        assert!(Item::new("  ".into(), vec![0]).is_err());
        let item = Item::new(
            "Manga".into(),
            include_bytes!("../../../../assets/manga.png").to_vec(),
        )?;
        let mut bytes = pack(std::slice::from_ref(&item))?;
        assert_eq!(unpack(&bytes)?[0].key(), item.key());
        bytes.pop();
        assert!(unpack(&bytes).is_err());
        assert!(unpack(&[255; 20]).is_err());
        assert!(pack(&vec![item; MAX_ITEMS + 1]).is_err());
        Ok(())
    }
}
