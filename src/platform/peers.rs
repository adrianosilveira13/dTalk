//! Each identity has a separately protected index and payload in one file.
//! Listing servers does not require decoding their chat histories.
use super::protection::{
    bounded, decode_record, open, protect, read_snapshot, remove_snapshot, replace,
};
use anyhow::{Context, Result, ensure};
use peer_rooms::{Choices, Device, Help, MAX_SNAPSHOT, PublicKey, Summary, Vault, metrics::Report};
use std::{fs, io::Read, path::PathBuf};

pub mod chat;
pub mod files;
mod folder;
mod hub;
pub use folder::{
    choose_attachment, choose_backgrounds, choose_backup_destination, choose_backup_source,
    choose_download_directory, choose_hub_batch, choose_hub_file, choose_parent, choose_photo,
    choose_sound,
};
mod media;
mod profile;
mod recovery;
pub use recovery::RecoverySummary;
mod relays;
pub use media::MediaOptions;
pub use relays::RelayInfo;

// DPAPI entropy belongs to the on-disk format. Renaming the application must
// never change it, including for metrics, relays and per-room media settings.
const RECENT: &[u8] = b"Fluxo/P2P/recent/1";
const MAX_INDEX: usize = 16 * 1024;
const INDEX: &[u8] = b"Fluxo/P2P/index/1";
const PRIVATE: &[u8] = b"Fluxo/P2P/device/1";
const MAGIC: &[u8; 4] = b"FP2\x01";

#[derive(Clone)]
pub struct LocalVault(pub PathBuf);

pub(crate) fn desktop_choices() -> Choices {
    Choices {
        help: Help::Viewing,
        mbps: Choices::FOLLOW_PC,
        limit_mib: Choices::UNLIMITED_MIB,
        ..Choices::default()
    }
}

fn desktop_summary(bytes: &[u8]) -> Result<Summary> {
    // The library defaults to Never. Only a missing desktop choice should
    // inherit the new setting. A stored Never is indistinguishable from an
    // explicit opt-out, including in profiles created before 1.10.
    #[derive(serde::Deserialize)]
    struct Header {
        choices: Preference,
    }
    #[derive(serde::Deserialize)]
    struct Preference {
        help: Option<Help>,
        limit_mib: Option<u32>,
    }
    let mut info: Summary = decode_record(bytes, "Formato de servidor desconhecido.")?;
    let saved = decode_record::<Header>(bytes, "Formato de servidor desconhecido.")?.choices;
    if saved.help.is_none() {
        info.choices.help = desktop_choices().help;
    }
    if saved.limit_mib.is_none() {
        info.choices.limit_mib = desktop_choices().limit_mib;
    }
    Ok(info)
}

/// Applied before the first link opens, including for restored memberships.
/// Flattened in the desktop profile to preserve previous photo settings.
#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct FilePreferences {
    pub download_photos: bool,
    pub share_cached_photos: bool,
    pub download_sounds: bool,
    pub share_cached_sounds: bool,
}
impl Default for FilePreferences {
    fn default() -> Self {
        Self {
            download_photos: true,
            share_cached_photos: true,
            download_sounds: true,
            share_cached_sounds: true,
        }
    }
}

impl LocalVault {
    pub fn session(self, lock: Option<super::Instance>, files: FilePreferences) -> impl Vault {
        SessionVault {
            local: self,
            _lock: lock,
            files,
            saving: None,
        }
    }
    fn filename(key: PublicKey) -> String {
        format!("{}.fp2", blake3::hash(key.as_bytes()).to_hex())
    }
    fn file(&self, key: PublicKey) -> Result<PathBuf> {
        Ok(self.servers()?.join(Self::filename(key)))
    }
    fn last_file(&self) -> Result<PathBuf> {
        Ok(self.servers()?.join("ultimo.fpr"))
    }

    /// Only a local shortcut. Reopening still requires the original device
    /// and a fresh validation of its protected membership.
    pub fn remember(&self, key: PublicKey) -> Result<()> {
        let _dir = folder::DIRECTORY.read_recursive();
        ensure!(self.exists(key), "Servidor ausente.");
        replace(&self.last_file()?, &protect(key.as_bytes(), RECENT)?)
    }

    pub fn recent(&self) -> Option<PublicKey> {
        let _dir = folder::DIRECTORY.read_recursive();
        let encrypted = bounded(&self.last_file().ok()?, 4096).ok()?;
        let bytes = open(&encrypted, RECENT).ok()?;
        let key = PublicKey::from_bytes(bytes.as_slice().try_into().ok()?).ok()?;
        self.exists(key).then_some(key)
    }

    fn read_header(input: &mut fs::File) -> Result<Summary> {
        ensure!(
            input.metadata()?.len() <= MAX_SNAPSHOT as u64 + 65536,
            "Arquivo local muito grande."
        );
        let mut header = [0; 8];
        input.read_exact(&mut header)?;
        let len = u32::from_le_bytes(header[4..].try_into()?) as usize;
        ensure!(
            &header[..4] == MAGIC && (1..=MAX_INDEX).contains(&len),
            "Formato de servidor desconhecido."
        );
        let mut bytes = vec![0; len];
        input.read_exact(&mut bytes)?;
        desktop_summary(&open(&bytes, INDEX)?)
    }
    pub fn saved(&self) -> Result<(Vec<Summary>, usize)> {
        let _dir = folder::DIRECTORY.read_recursive();
        let dir = self.servers()?;
        if !dir.try_exists()? {
            return Ok((vec![], 0));
        }
        let mut list = vec![];
        let mut failed = 0;
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().is_none_or(|e| e != "fp2") || !entry.file_type()?.is_file() {
                continue;
            }
            let info = read_snapshot(&path, Self::read_header);
            match info {
                Ok(info) if path == dir.join(Self::filename(info.server)) => list.push(info),
                _ => failed += 1,
            }
        }
        list.sort_by_cached_key(|s| (s.name.to_lowercase(), s.server));
        Ok((list, failed))
    }
    pub fn exists(&self, server: PublicKey) -> bool {
        let _dir = folder::DIRECTORY.read_recursive();
        self.file(server).is_ok_and(|path| path.is_file())
    }
    pub fn load(&self, server: PublicKey, relays: &peer_rooms::RelaySet) -> Result<Device> {
        let _dir = folder::DIRECTORY.read_recursive();
        let (header, body) = read_snapshot(&self.file(server)?, |file| {
            let header = Self::read_header(file)?;
            ensure!(header.server == server, "Índice local inconsistente.");
            let mut body = vec![];
            file.take(MAX_SNAPSHOT as u64 + 65536)
                .read_to_end(&mut body)?;
            Ok((header, body))
        })
        .map_err(|error| {
            if error
                .downcast_ref::<std::io::Error>()
                .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound)
            {
                error.context("Servidor salvo não encontrado.")
            } else {
                error
            }
        })?;
        let d = relays.restore(&open(&body, PRIVATE)?).map_err(|error| {
            // A device snapshot contains profile data, history and keys. Keep
            // useful fixed diagnostics (revocation, wrong relay) and discard
            // parser detail and any error chain from the private payload.
            // Keep the canonical text until the UI chooses its language.
            let message = error.to_string();
            if moxim::i18n::known_message(&message).is_some() {
                anyhow::Error::msg(message)
            } else {
                anyhow::anyhow!("Formato de servidor desconhecido.")
            }
        })?;
        ensure!(
            d.summary().server == server
                && d.summary().owner == header.owner
                && d.summary().network == header.network
                && d.summary().scope == header.scope,
            "Identidade de outra comunidade."
        );
        Ok(d)
    }
    pub fn forget(&self, server: PublicKey) -> Result<()> {
        let _dir = folder::DIRECTORY.read_recursive();
        let _lock = super::entry::exclusive(server)?;
        let path = self.file(server)?;
        ensure!(
            read_snapshot(&path, Self::read_header)?.server == server,
            "Índice local inconsistente."
        );
        if self.recent() == Some(server) {
            remove_snapshot(&self.last_file()?)?;
        }
        self.remove_media_options(server)?;
        self.forget_files(server)?;
        self.forget_chat(server)?;
        self.forget_hub(server)?;
        remove_snapshot(&path)?;
        Ok(())
    }
}

impl Vault for LocalVault {
    fn group_store(&self) -> Option<Box<dyn peer_rooms::GroupStore>> {
        Some(Box::new(self.clone()))
    }
    fn hub_store(&self) -> Option<Box<dyn peer_rooms::hub::Store>> {
        Some(Box::new(self.clone()))
    }
    fn wall_store(&self) -> Option<Box<dyn peer_rooms::wall::Store>> {
        Some(self.gallery_store())
    }
    fn sound_store(&self) -> Option<Box<dyn peer_rooms::soundboard::Store>> {
        Some(Box::new(self.clone()))
    }
    fn record(&mut self, report: &peer_rooms::metrics::Report) -> Result<()> {
        self.persist_report(report)
    }
    fn discard_recording(&mut self, run: &str) -> Result<()> {
        self.discard(run)
    }
    fn store(&mut self, info: &Summary, private: &[u8]) -> Result<()> {
        let _dir = folder::DIRECTORY.read_recursive();
        let index = protect(&serde_json::to_vec(info)?, INDEX)?;
        ensure!(index.len() <= MAX_INDEX, "Índice do servidor muito grande.");
        let mut out = Vec::with_capacity(private.len() + index.len() + 4096);
        out.extend(MAGIC);
        out.extend((index.len() as u32).to_le_bytes());
        out.extend(index);
        out.extend(protect(private, PRIVATE)?);
        replace(&self.file(info.server)?, &out)
    }
}

// At most one background report per server. No backlog of full
// reports. The next checkpoint includes every intervening sample.
struct SessionVault {
    local: LocalVault,
    _lock: Option<super::Instance>,
    files: FilePreferences,
    saving: Option<std::thread::JoinHandle<Result<()>>>,
}

impl SessionVault {
    fn finish(&mut self) -> Result<()> {
        if let Some(task) = self.saving.take() {
            task.join()
                .map_err(|_| anyhow::anyhow!("Falha ao salvar a coleta."))??;
        }
        Ok(())
    }
}

impl Drop for SessionVault {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}

impl Vault for SessionVault {
    fn group_store(&self) -> Option<Box<dyn peer_rooms::GroupStore>> {
        self.local.group_store()
    }
    fn hub_store(&self) -> Option<Box<dyn peer_rooms::hub::Store>> {
        Some(Box::new(self.local.clone()))
    }
    fn wall_store(&self) -> Option<Box<dyn peer_rooms::wall::Store>> {
        Some(self.local.gallery_store())
    }
    fn sound_store(&self) -> Option<Box<dyn peer_rooms::soundboard::Store>> {
        Some(Box::new(self.local.clone()))
    }
    fn download_photos(&self) -> bool {
        self.files.download_photos
    }
    fn share_cached_photos(&self) -> bool {
        self.files.share_cached_photos
    }
    fn download_sounds(&self) -> bool {
        self.files.download_sounds
    }
    fn share_cached_sounds(&self) -> bool {
        self.files.share_cached_sounds
    }
    fn photo_cache(&self) -> Option<Box<dyn peer_rooms::PhotoCache>> {
        Some(Box::new(self.local.clone()))
    }
    fn background_writer(&self) -> Option<Box<dyn Vault>> {
        // The engine owns ordering of .fp2 writes. These never touch reports.
        Some(Box::new(self.local.clone()))
    }
    fn store(&mut self, info: &Summary, private: &[u8]) -> Result<()> {
        self.local.store(info, private)
    }
    fn checkpoint(&mut self, report: &Report) -> Result<()> {
        if self.saving.as_ref().is_some_and(|t| !t.is_finished()) {
            return Ok(());
        }
        let previous = self.finish();
        let vault = self.local.clone();
        let snapshot = report.clone();
        self.saving = Some(
            std::thread::Builder::new()
                .name("moxim-metricas".into())
                .spawn(move || vault.persist_report(&snapshot))?,
        );
        previous
    }
    fn record(&mut self, report: &Report) -> Result<()> {
        // A newer complete snapshot repairs a failed periodic write.
        let _ = self.finish();
        self.local.persist_report(report)
    }
    fn discard_recording(&mut self, run: &str) -> Result<()> {
        // An in-flight write must not recreate a file after consent is withdrawn.
        let _ = self.finish();
        self.local.discard(run)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use peer_rooms::{
        Channel, Policy,
        model::{Kind, Profile},
    };

    #[test]
    fn listing_servers_does_not_block_the_chat_snapshot_commit() -> Result<()> {
        let tmp = std::env::temp_dir().join(format!("manga-list-{}", moxim::core::random_id()));
        fs::create_dir(&tmp)?;
        let mut vault = LocalVault(tmp.clone());
        let device = Device::create(
            "Synthetic".into(),
            1,
            Policy::Isolated,
            vec![Channel::new("chat", Kind::Text, 0)],
            Profile {
                name: "Test".into(),
                avatar: 0,
            },
        )?;
        let info = device.summary().clone();
        let snapshot = device.snapshot()?;
        vault.store(&info, &snapshot)?;
        let listed = vault.clone();
        let server = info.server;
        // The desktop lists saved servers just as the network commits the
        // new route. Both operations must see a complete protected record.
        let result = std::thread::scope(|scope| -> Result<()> {
            let writes = scope.spawn(move || -> Result<()> {
                for _ in 0..32 {
                    vault.store(&info, &snapshot)?;
                }
                Ok(())
            });
            loop {
                let (servers, failed) = listed.saved()?;
                ensure!(failed == 0 && servers.len() == 1 && servers[0].server == server);
                if writes.is_finished() {
                    break;
                }
            }
            writes.join().unwrap()?;
            listed.load(server, &peer_rooms::RelaySet::default())?;
            Ok(())
        });
        fs::remove_dir_all(tmp)?;
        result
    }

    #[test]
    fn damaged_protected_records_do_not_echo_private_fields() -> Result<()> {
        let tmp = std::env::temp_dir().join(format!("manga-private-{}", moxim::core::random_id()));
        let mut vault = LocalVault(tmp.clone());
        let device = Device::create(
            "Synthetic".into(),
            1,
            Policy::Isolated,
            vec![Channel::new("Voice", Kind::Voice, 1)],
            Profile {
                name: "Test".into(),
                avatar: 0,
            },
        )?;
        const CANARY: &str = "sensitive-profile-identifier";
        let invalid = serde_json::to_vec(&CANARY)?;
        let assert_redacted = |e: anyhow::Error| {
            assert!(!format!("{e:#}").contains(CANARY));
            assert_eq!(e.chain().count(), 1);
        };
        // A type error in a valid encrypted record can quote the invalid
        // string verbatim. Exercise the actual desktop read path.
        assert_redacted(desktop_summary(&invalid).err().unwrap());
        vault.store(device.summary(), &invalid)?;
        let server = device.summary().server;
        assert_redacted(vault.load(server, &Default::default()).err().unwrap());
        let path = tmp.join("PastaServidores.fpl");
        replace(&path, &protect(&invalid, b"Manga/servers/folder/1")?)?;
        assert_redacted(vault.servers().unwrap_err());
        fs::remove_file(path)?;
        replace(
            &tmp.join("Cache.mfp"),
            &protect(&invalid, b"Manga/cache/preferences/1")?,
        )?;
        assert_redacted(vault.files(files::Change::Inspect).err().unwrap());
        fs::remove_dir_all(tmp)?;
        Ok(())
    }

    #[test]
    fn only_an_absent_desktop_choice_inherits_viewing() -> Result<()> {
        let d = Device::create(
            "Test".into(),
            1,
            Policy::Isolated,
            vec![Channel::new("voz", Kind::Voice, 1)],
            Profile {
                name: "Tester".into(),
                avatar: 0,
            },
        )?;
        let mut header = serde_json::to_value(d.summary())?;
        let read = |h: &serde_json::Value| -> Result<Choices> {
            Ok(desktop_summary(&serde_json::to_vec(h)?)?.choices)
        };
        header["choices"]["limit_mib"] = 45.into();
        for choice in [Help::Blind, Help::Viewing, Help::Never] {
            header["choices"]["help"] = serde_json::to_value(choice)?;
            assert_eq!(read(&header)?.help, choice);
        }
        header["choices"].as_object_mut().unwrap().remove("help");
        let choices = read(&header)?;
        assert_eq!(choices.help, Help::Viewing);
        assert_eq!(choices.limit_mib, 45);
        for mib in [0, 1024, 10240, 102400, Choices::UNLIMITED_MIB] {
            header["choices"]["limit_mib"] = mib.into();
            assert_eq!(read(&header)?.limit_mib, mib);
        }
        header["choices"]
            .as_object_mut()
            .unwrap()
            .remove("limit_mib");
        assert_eq!(read(&header)?.session_limit_bytes(), None);
        assert_eq!(choices.effective(Policy::Isolated).help, Help::Never);
        Ok(())
    }

    #[test]
    fn encrypted_directory_is_scoped_and_reloadable() -> Result<()> {
        let tmp = std::env::temp_dir().join(format!("moxim-vault-{}", moxim::core::random_id()));
        fs::create_dir(&tmp)?;
        let mut vault = LocalVault(tmp.clone());
        let d = Device::create(
            "Nonpublic Demo".into(),
            1,
            Policy::Isolated,
            vec![Channel::new("voz", Kind::Voice, 1)],
            Profile {
                name: "Tester".into(),
                avatar: 0,
            },
        )?;
        let server = d.summary().server;
        let data = d.snapshot()?;
        vault.store(d.summary(), &data)?;
        assert!(vault.recent().is_none());
        vault.remember(server)?;
        assert_eq!(vault.recent(), Some(server));
        let shortcut = fs::read(vault.last_file()?)?;
        assert!(!shortcut.windows(32).any(|w| w == server.as_bytes()));
        assert!(open(&shortcut, INDEX).is_err());
        fs::write(vault.last_file()?, b"broken")?;
        assert!(vault.recent().is_none());
        vault.remember(server)?;
        let first = fs::read(vault.file(server)?)?;
        assert!(!first.windows(14).any(|w| w == b"Nonpublic Demo"));
        // Even the largest thumbnail fits the existing encrypted 16 KiB index
        // and is readable without loading the whole membership history.
        let mut cached = d.summary().clone();
        use peer_rooms::model::ServerImage;
        cached.photo = ServerImage::from_rgba(&[31; ServerImage::SIDE * ServerImage::SIDE * 4]);
        vault.store(&cached, &data)?;
        let (saved, damaged) = vault.saved()?;
        assert_eq!(damaged, 0);
        assert_eq!(saved[0].photo, cached.photo);
        // An unauthenticated display cache never changes the restored identity.
        assert!(
            vault
                .load(server, &Default::default())?
                .summary()
                .photo
                .is_none()
        );
        let session = vault.clone().session(None, FilePreferences::default());
        session
            .background_writer()
            .unwrap()
            .store(d.summary(), &data)?;
        assert_ne!(first, fs::read(vault.file(server)?)?);
        assert_eq!(vault.saved()?.0.len(), 1);
        assert_eq!(
            vault.load(server, &Default::default())?.public_key(),
            server
        );
        vault.forget(server)?;
        assert!(!vault.exists(server));
        assert!(!vault.last_file()?.exists());
        assert!(vault.remember(server).is_err());
        fs::remove_dir_all(tmp)?;
        Ok(())
    }
}
