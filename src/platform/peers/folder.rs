//! Move only protected server records. The preference switch is the commit
//! point. A failed copy or preference write leaves the original authoritative.
use super::*;
use crate::platform::protection::{bounded, create_new, ordinary_file, present};
use moxim::i18n::tr;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
#[cfg(windows)]
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::{io::Write, path::Path};
#[cfg(windows)]
use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_REPARSE_POINT, FILE_SHARE_READ};

pub(super) static DIRECTORY: RwLock<()> = RwLock::new(());
const PURPOSE: &[u8] = b"Manga/servers/folder/1";
const MARKER: &str = ".manga-folder";

#[derive(Serialize, Deserialize)]
struct Location {
    folder: PathBuf,
    token: u64,
}

pub(super) fn ordinary(path: &Path, directory: bool) -> Result<()> {
    let meta = fs::symlink_metadata(path)?;
    #[cfg(windows)]
    let link = meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0;
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    let link = meta.is_symlink();
    ensure!(
        !link
            && if directory {
                meta.is_dir()
            } else {
                meta.is_file()
            },
        "Escolha uma pasta local sem atalhos ou links."
    );
    Ok(())
}

fn managed(path: &Path) -> bool {
    if path.file_name().is_some_and(|s| s == "ultimo.fpr") {
        return true;
    }
    matches!(
        path.extension().and_then(|s| s.to_str()),
        Some("fp2" | "fpc")
    ) && path
        .file_stem()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()))
}

fn records(root: &Path) -> Result<Vec<PathBuf>> {
    if !root.try_exists()? {
        return Ok(vec![]);
    }
    ordinary(root, true)?;
    let mut files = vec![];
    for entry in fs::read_dir(root)? {
        let path = entry?.path();
        if managed(&path) {
            ordinary(&path, false)?;
            files.push(path);
        }
    }
    files.extend(super::files::records(root)?);
    Ok(files)
}

// Never remove or replace files that preceded this attempt.
#[derive(Default)]
struct Pending {
    files: Vec<PathBuf>,
    directories: Vec<PathBuf>,
    committed: bool,
}
impl Pending {
    fn create(&mut self, path: PathBuf) -> Result<fs::File> {
        let file = create_new(&path)?;
        self.files.push(path);
        Ok(file)
    }
}
impl Drop for Pending {
    fn drop(&mut self) {
        if !self.committed {
            for path in &self.files {
                let _ = fs::remove_file(path);
            }
            for dir in self.directories.iter().rev() {
                let _ = fs::remove_dir(dir);
            }
        }
    }
}

fn digest(mut file: fs::File) -> Result<blake3::Hash> {
    let mut hasher = blake3::Hasher::new();
    std::io::copy(&mut file, &mut hasher)?;
    Ok(hasher.finalize())
}

impl LocalVault {
    fn location_file(&self) -> PathBuf {
        self.0.join("PastaServidores.fpl")
    }

    pub fn default_servers(&self) -> PathBuf {
        self.0.join("Servidores")
    }

    fn configured(&self) -> Result<Option<Location>> {
        let path = self.location_file();
        if !present(&path)? {
            return Ok(None);
        }
        let data = bounded(&path, 131072)?;
        let loc: Location = super::decode_record(&open(&data, PURPOSE)?, "Pasta inválida.")?;
        ensure!(
            loc.folder.is_absolute() && loc.folder.ends_with("Servidores"),
            "Pasta inválida."
        );
        Ok(Some(loc))
    }

    pub fn servers(&self) -> Result<PathBuf> {
        let Some(loc) = self.configured()? else {
            return Ok(self.default_servers());
        };
        ordinary(&loc.folder, true).context(
            "A pasta de servidores não está disponível. Reconecte a unidade e atualize a lista.",
        )?;
        let mark = loc.folder.join(MARKER);
        ordinary(&mark, false).context("A identificação da pasta de servidores está ausente.")?;
        let token = bounded(&mark, 8)?;
        ensure!(
            token == loc.token.to_le_bytes(),
            "Esta unidade não contém a pasta de servidores escolhida."
        );
        Ok(loc.folder)
    }

    /// Return the number of old files which could not be removed after commit.
    pub fn relocate(&self, destination: &Path) -> Result<usize> {
        self.move_with(destination, replace)
    }

    fn move_with(
        &self,
        destination: &Path,
        commit: impl FnOnce(&Path, &[u8]) -> Result<()>,
    ) -> Result<usize> {
        // This also covers snapshot writers spawned before the move. They
        // resolve the new folder on their next operation, under a read lock.
        let _guard = DIRECTORY.write();
        let src = self.servers()?;
        self.move_locked(src, destination, false, commit)
    }

    /// A profile and its global photo can already exist on the new machine.
    /// Do not merge identities, even if a local index cannot be decrypted.
    pub(super) fn recovery_target(&self) -> Result<PathBuf> {
        let _guard = DIRECTORY.read_recursive();
        self.clean_folder()
    }

    fn clean_folder(&self) -> Result<PathBuf> {
        let root = self.servers()?;
        if present(&root)? {
            ordinary(&root, true)?;
            for entry in fs::read_dir(&root)? {
                let path = entry?.path();
                ensure!(
                    !path.extension().and_then(|v| v.to_str()).is_some_and(|e| e
                        .eq_ignore_ascii_case("fp2")
                        || e.eq_ignore_ascii_case("fpc")),
                    "O perfil já contém servidores."
                );
            }
            ensure!(
                files::recovery_empty(self)?,
                "Há arquivos de servidor no destino."
            );
        }
        Ok(root)
    }

    /// One commit point, after the complete archive has been authenticated.
    /// Normal fresh profiles keep the default path. For existing photo data,
    /// use the same atomic directory preference as a verified folder move.
    pub(super) fn install_recovery(&self, expected: &Path, staged: &Path) -> Result<()> {
        let _guard = DIRECTORY.write();
        let src = self.clean_folder()?;
        ensure!(
            src == expected,
            "A pasta de servidores mudou durante a recuperação."
        );
        ordinary(staged, true)?;
        if src == self.default_servers() && !present(&src)? {
            fs::rename(staged, src)?;
        } else {
            self.move_locked(src, staged, true, replace)?;
        }
        Ok(())
    }

    fn move_locked(
        &self,
        src: PathBuf,
        destination: &Path,
        restoring: bool,
        commit: impl FnOnce(&Path, &[u8]) -> Result<()>,
    ) -> Result<usize> {
        let default = self.default_servers();
        ensure!(
            destination.is_absolute() && destination.ends_with("Servidores"),
            "Pasta de destino inválida."
        );
        let parent = destination
            .parent()
            .context("Escolha a pasta de destino.")?;
        ordinary(parent, true)?;
        let files = records(&src)?;
        ensure!(src != destination, "Esta já é a pasta em uso.");
        if src.try_exists()? {
            let here = src.canonicalize()?;
            let there = parent.canonicalize()?.join("Servidores");
            ensure!(
                !there.starts_with(&here) && !here.starts_with(&there),
                "Escolha uma pasta separada da atual."
            );
        }
        let mut pending = Pending::default();
        if !destination.try_exists()? {
            fs::create_dir(destination)?;
            pending.directories.push(destination.to_owned());
        }
        ordinary(destination, true)?;
        ensure!(
            (restoring || records(destination)?.is_empty()) && !present(&destination.join(MARKER))?,
            "O destino já contém servidores. Escolha outra pasta para não misturar os dados."
        );

        let mut validated = Vec::with_capacity(files.len());
        for source in files {
            let name = source.strip_prefix(&src)?;
            if restoring && name == Path::new("ultimo.fpr") {
                continue;
            }
            let mut parent = destination.to_owned();
            for part in name.parent().context("Arquivo de origem inválido.")? {
                parent.push(part);
                if !parent.try_exists()? {
                    fs::create_dir(&parent)?;
                    pending.directories.push(parent.clone());
                }
                ordinary(&parent, true)?;
            }
            let path = destination.join(name);
            if restoring && present(&path)? {
                let file = ordinary_file(&source)?;
                ensure!(
                    files::matching_object(&source, &path)?,
                    "Conflito de mídia no destino."
                );
                validated.push((source, digest(file)?));
                continue;
            }
            let mut options = fs::File::options();
            #[cfg(windows)]
            options.share_mode(FILE_SHARE_READ);
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, libc::O_NOFOLLOW);
            let mut from = options.read(true).open(&source)?;
            let size = from.metadata()?.len();
            ensure!(
                size <= MAX_SNAPSHOT as u64 + 65536,
                "Arquivo local muito grande."
            );
            let mut to = pending.create(path.clone())?;
            ensure!(
                std::io::copy(&mut from, &mut to)? == size,
                "Cópia incompleta."
            );
            to.sync_all()?;
            drop(to);
            use std::io::Seek;
            from.rewind()?;
            let hash = digest(from)?;
            ensure!(
                digest(fs::File::open(&path)?)? == hash,
                "Falha ao conferir os dados copiados."
            );
            validated.push((source, hash));
        }
        if destination == default {
            // Returning home restores the original no-preference layout.
            fs::remove_file(self.location_file())?;
        } else {
            let location = Location {
                folder: destination.to_owned(),
                token: moxim::core::random_id(),
            };
            let mark = destination.join(MARKER);
            let mut marker = pending.create(mark.clone())?;
            marker.write_all(&location.token.to_le_bytes())?;
            marker.sync_all()?;
            drop(marker);
            ensure!(
                fs::read(mark)? == location.token.to_le_bytes(),
                "Falha ao validar a pasta escolhida."
            );
            let encoded = protect(&serde_json::to_vec(&location)?, PURPOSE)?;
            commit(&self.location_file(), &encoded)?;
        }
        pending.committed = true;
        let mut left = 0;
        for (file, hash) in validated {
            if !fs::File::open(&file)
                .map_err(anyhow::Error::from)
                .and_then(digest)
                .is_ok_and(|old| old == hash)
                || fs::remove_file(&file).is_err()
            {
                left += 1;
            } else if let Some(parent) = file.parent()
                && parent != src
            {
                let _ = fs::remove_dir(parent);
            }
        }
        if src != default && fs::remove_file(src.join(MARKER)).is_err() {
            left += 1;
        }
        let _ = fs::remove_dir(src.join("Arquivos"));
        // An unrelated file or a backup in this folder belongs to the user.
        let _ = fs::remove_dir(&src);
        Ok(left)
    }
}

/// Run on a dedicated thread so calls and rendering continue during selection.
pub fn choose_parent() -> Result<Option<PathBuf>> {
    pick(Pick::Directory)
}
pub fn choose_hub_batch(folders: bool) -> Result<Vec<PathBuf>> {
    pick_many(if folders {
        Pick::HubFolders
    } else {
        Pick::HubFiles
    })
}
pub fn choose_hub_file() -> Result<Option<PathBuf>> {
    pick(Pick::Hub)
}
pub fn choose_attachment() -> Result<Option<PathBuf>> {
    pick(Pick::Attachment)
}
pub fn choose_download_directory() -> Result<Option<PathBuf>> {
    pick(Pick::DownloadDirectory)
}
pub fn choose_photo() -> Result<Option<PathBuf>> {
    pick(Pick::Photo)
}

pub fn choose_sound() -> Result<Option<PathBuf>> {
    pick(Pick::Sound)
}
pub fn choose_backgrounds() -> Result<Vec<PathBuf>> {
    pick_many(Pick::Background)
}

/// Selecting a directory avoids a file dialog that truncates an existing
/// backup before we have captured a single byte. The writer also uses create_new.
pub fn choose_backup_destination() -> Result<Option<PathBuf>> {
    let dir = pick(Pick::BackupDirectory)
        .map_err(|_| anyhow::anyhow!("Não foi possível escolher a pasta da cópia."))?;
    Ok(dir.map(|parent| {
        parent.join(format!(
            "Manga-recuperacao-{:016x}.manga.age",
            moxim::core::random_id()
        ))
    }))
}

pub fn choose_backup_source() -> Result<Option<PathBuf>> {
    pick(Pick::Backup)
        .map_err(|_| anyhow::anyhow!("Não foi possível escolher a cópia de recuperação."))
}

enum Pick {
    Hub,
    HubFiles,
    HubFolders,
    Attachment,
    DownloadDirectory,
    Directory,
    BackupDirectory,
    Backup,
    Background,
    Photo,
    Sound,
}

impl Pick {
    fn multiple(&self) -> bool {
        matches!(self, Self::HubFiles | Self::HubFolders | Self::Background)
    }
    fn validate_count(&self, count: usize) -> Result<()> {
        if matches!(self, Self::HubFiles | Self::HubFolders) {
            ensure!(
                count <= peer_rooms::hub::MAX_FILES,
                "O pacote excede o limite de arquivos ou de nomes."
            );
        } else {
            ensure!(
                count <= super::files::wall::MAX_SLIDES,
                "Escolha até 12 imagens por vez."
            );
        }
        Ok(())
    }
    fn title(&self) -> &'static str {
        tr(match self {
            Self::Hub => "Manga · Disponibilizar arquivo no hub",
            Self::HubFiles => "Manga · Adicionar arquivos",
            Self::HubFolders => "Manga · Adicionar pastas",
            Self::Attachment => "Manga · Anexar arquivo de até 10 MiB",
            Self::DownloadDirectory => "Manga · Onde salvar o arquivo",
            Self::Directory => "Manga · Escolher local para a pasta Servidores",
            Self::BackupDirectory => "Manga · Onde guardar a cópia criptografada",
            Self::Backup => "Manga · Abrir cópia de recuperação",
            Self::Background => "Manga · Escolher imagens para o canal",
            Self::Photo => "Manga · Escolher foto",
            Self::Sound => "Manga · Escolher áudio para o Soundboard",
        })
    }

    fn accept(&self) -> &'static str {
        tr(match self {
            Self::Hub => "Escolher arquivo",
            Self::HubFiles => "Adicionar arquivos",
            Self::HubFolders => "Adicionar pastas",
            Self::Attachment => "Anexar arquivo",
            Self::Directory | Self::DownloadDirectory => "Escolher pasta",
            Self::BackupDirectory => "Criar cópia",
            Self::Backup => "Restaurar cópia",
            Self::Background => "Escolher imagens",
            Self::Photo => "Escolher foto",
            Self::Sound => "Escolher áudio",
        })
    }

    #[cfg(not(target_os = "macos"))]
    fn filter(&self) -> &'static str {
        tr(match self {
            Self::Directory
            | Self::DownloadDirectory
            | Self::BackupDirectory
            | Self::HubFolders => "",
            Self::Attachment | Self::Hub | Self::HubFiles => "Todos os arquivos",
            Self::Backup => "Cópia criptografada do Manga",
            Self::Background => "Imagens PNG, JPEG ou WebP",
            Self::Photo => "Imagens PNG ou JPEG",
            Self::Sound => "Áudios MP3, WAV ou OGG",
        })
    }
}

fn pick(file: Pick) -> Result<Option<PathBuf>> {
    Ok(pick_many(file)?.into_iter().next())
}

fn pick_many(file: Pick) -> Result<Vec<PathBuf>> {
    pick_system(file).map_err(|error| {
        // Portal and shell errors can echo the path or URI of a private file.
        let message = match error.to_string().as_str() {
            "O pacote excede o limite de arquivos ou de nomes." => {
                "O pacote excede o limite de arquivos ou de nomes."
            }
            "Escolha até 12 imagens por vez." => "Escolha até 12 imagens por vez.",
            "Escolha um arquivo local." => "Escolha um arquivo local.",
            _ => "Não foi possível abrir o seletor de arquivos do sistema.",
        };
        anyhow::anyhow!(message)
    })
}

#[cfg(windows)]
fn pick_system(file: Pick) -> Result<Vec<PathBuf>> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt};
    use windows::{
        Win32::{Foundation::ERROR_CANCELLED, System::Com::*, UI::Shell::*},
        core::{HRESULT, HSTRING, PCWSTR, w},
    };
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            // SAFETY: paired with the successful initialization below.
            unsafe { CoUninitialize() }
        }
    }
    // SAFETY: all COM objects stay within this thread and are released
    // before Apartment drops. The shell allocates the NUL-terminated path.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).ok()?;
        let _apartment = Apartment;
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetTitle(&HSTRING::from(file.title()))?;
        dialog.SetOkButtonLabel(&HSTRING::from(file.accept()))?;
        let filter = HSTRING::from(file.filter());
        let (mode, pattern) = match file {
            Pick::Directory | Pick::BackupDirectory | Pick::DownloadDirectory => {
                (FOS_PICKFOLDERS, None)
            }
            Pick::Attachment | Pick::Hub => (FOS_FILEMUSTEXIST, None),
            Pick::HubFiles => (
                FOS_FILEMUSTEXIST | FOS_ALLOWMULTISELECT | FOS_NODEREFERENCELINKS,
                None,
            ),
            Pick::HubFolders => (
                FOS_PICKFOLDERS | FOS_ALLOWMULTISELECT | FOS_NODEREFERENCELINKS,
                None,
            ),
            Pick::Backup => (FOS_FILEMUSTEXIST, Some(w!("*.manga.age;*.age"))),
            Pick::Background => (
                FOS_FILEMUSTEXIST | FOS_ALLOWMULTISELECT,
                Some(w!("*.png;*.jpg;*.jpeg;*.webp")),
            ),
            Pick::Sound => (FOS_FILEMUSTEXIST, Some(w!("*.mp3;*.wav;*.ogg"))),
            Pick::Photo => (FOS_FILEMUSTEXIST, Some(w!("*.png;*.jpg;*.jpeg"))),
        };
        if let Some(pattern) = pattern {
            dialog.SetFileTypes(&[Common::COMDLG_FILTERSPEC {
                pszName: PCWSTR(filter.as_ptr()),
                pszSpec: pattern,
            }])?;
        }
        dialog.SetOptions(
            dialog.GetOptions()?
                | mode
                | FOS_FORCEFILESYSTEM
                | FOS_PATHMUSTEXIST
                | FOS_DONTADDTORECENT
                | FOS_NOCHANGEDIR,
        )?;
        if let Err(error) = dialog.Show(None) {
            if error.code() == HRESULT::from_win32(ERROR_CANCELLED.0) {
                return Ok(vec![]);
            }
            return Err(error.into());
        }
        if !file.multiple() {
            let name = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = PathBuf::from(OsString::from_wide(name.as_wide()));
            CoTaskMemFree(Some(name.as_ptr().cast()));
            return Ok(vec![path]);
        }
        let selection = dialog.GetResults()?;
        let mut paths = Vec::new();
        let count = selection.GetCount()?;
        file.validate_count(count as usize)?;
        for index in 0..count {
            let name = selection
                .GetItemAt(index)?
                .GetDisplayName(SIGDN_FILESYSPATH)?;
            paths.push(PathBuf::from(OsString::from_wide(name.as_wide())));
            CoTaskMemFree(Some(name.as_ptr().cast()));
        }
        Ok(paths)
    }
}

#[cfg(test)]
mod tests;

#[cfg(target_os = "linux")]
fn pick_system(file: Pick) -> Result<Vec<PathBuf>> {
    use ashpd::desktop::{
        ResponseError,
        file_chooser::{FileFilter, SelectedFiles},
    };
    let images = FileFilter::new(file.filter())
        .mimetype("image/png")
        .mimetype("image/jpeg");
    let request = SelectedFiles::open_file()
        .modal(true)
        .title(file.title())
        .accept_label(file.accept());
    let request = match file {
        Pick::Directory | Pick::BackupDirectory | Pick::DownloadDirectory => {
            request.directory(true)
        }
        Pick::Attachment | Pick::Hub => request,
        Pick::HubFiles => request.multiple(file.multiple()),
        Pick::HubFolders => request.directory(true).multiple(true),
        Pick::Backup => request.filter(FileFilter::new(file.filter()).glob("*.age")),
        Pick::Background => request.multiple(true).filter(images.mimetype("image/webp")),
        Pick::Photo => request.filter(images),
        Pick::Sound => request.filter(
            FileFilter::new(file.filter())
                .mimetype("audio/mpeg")
                .mimetype("audio/x-wav")
                .mimetype("audio/ogg"),
        ),
    };
    let result = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async {
            let connection = ashpd::zbus::Connection::session().await?;
            request
                .connection(Some(connection))
                .send()
                .await?
                .response()
        });
    let files = match result {
        Err(ashpd::Error::Response(ResponseError::Cancelled)) => return Ok(vec![]),
        result => result.context("Não foi possível abrir o seletor de arquivos do sistema.")?,
    };
    file.validate_count(files.uris().len())?;
    files
        .uris()
        .iter()
        .map(|uri| {
            url::Url::parse(uri.as_str())?
                .to_file_path()
                .map_err(|_| anyhow::anyhow!("Escolha um arquivo local."))
        })
        .collect()
}

#[cfg(target_os = "macos")]
fn pick_system(file: Pick) -> Result<Vec<PathBuf>> {
    use std::ffi::{CStr, CString, c_char};
    unsafe extern "C" {
        fn mg_pick(
            title: *const c_char,
            prompt: *const c_char,
            ext: *const c_char,
            multiple: bool,
        ) -> *mut c_char;
    }
    let title = CString::new(file.title())?;
    let prompt = CString::new(file.accept())?;
    let extensions = match file {
        Pick::Directory | Pick::BackupDirectory | Pick::DownloadDirectory | Pick::HubFolders => c"",
        Pick::Attachment | Pick::Hub | Pick::HubFiles => c"*",
        Pick::Backup => c"age",
        Pick::Background => c"png,jpg,jpeg,webp",
        Pick::Photo => c"png,jpg,jpeg",
        Pick::Sound => c"mp3,wav,ogg",
    };
    // SAFETY: the panel returns independently allocated UTF-8 paths as JSON.
    let paths = unsafe {
        let p = mg_pick(
            title.as_ptr(),
            prompt.as_ptr(),
            extensions.as_ptr(),
            file.multiple(),
        );
        ensure!(!p.is_null(), "Escolha um arquivo local.");
        let items = serde_json::from_slice::<Vec<PathBuf>>(CStr::from_ptr(p).to_bytes());
        libc::free(p.cast());
        items?
    };
    file.validate_count(paths.len())?;
    ensure!(
        paths.iter().all(|p| p.is_absolute()),
        "Escolha um arquivo local."
    );
    Ok(paths)
}
