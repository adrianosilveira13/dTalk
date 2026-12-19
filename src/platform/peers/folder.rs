//! Move only protected server records. The preference switch is the commit
//! point. A failed copy or preference write leaves the original authoritative.
use super::*;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
#[cfg(windows)]
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::{
    io::{ErrorKind, Write},
    path::Path,
};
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
    #[cfg(target_os = "linux")]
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
        let file = fs::File::options()
            .create_new(true)
            .write(true)
            .open(&path)?;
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
        let mut data = vec![];
        match fs::File::open(self.location_file()) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            other => other?,
        }
        .take(131073)
        .read_to_end(&mut data)?;
        ensure!(data.len() <= 131072, "Referência de pasta inválida.");
        let loc: Location = serde_json::from_slice(&open(&data, PURPOSE)?)?;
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
        let mut token = vec![];
        fs::File::open(mark)?.take(9).read_to_end(&mut token)?;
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
            records(destination)?.is_empty() && !destination.join(MARKER).try_exists()?,
            "O destino já contém servidores. Escolha outra pasta para não misturar os dados."
        );

        let mut validated = Vec::with_capacity(files.len());
        for source in files {
            let name = source.strip_prefix(&src)?;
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
            let mut options = fs::File::options();
            #[cfg(windows)]
            options.share_mode(FILE_SHARE_READ);
            #[cfg(target_os = "linux")]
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
pub fn choose_photo() -> Result<Option<PathBuf>> {
    pick(Pick::Photo)
}

pub fn choose_sound() -> Result<Option<PathBuf>> {
    pick(Pick::Sound)
}
pub fn choose_backgrounds() -> Result<Vec<PathBuf>> {
    pick_many(Pick::Background)
}

enum Pick {
    Directory,
    Background,
    Photo,
    Sound,
}
fn pick(file: Pick) -> Result<Option<PathBuf>> {
    Ok(pick_many(file)?.into_iter().next())
}
#[cfg(windows)]
fn pick_many(file: Pick) -> Result<Vec<PathBuf>> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt};
    use windows::{
        Win32::{Foundation::ERROR_CANCELLED, System::Com::*, UI::Shell::*},
        core::{HRESULT, w},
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
        let mode = if matches!(file, Pick::Directory) {
            dialog.SetTitle(w!("Manga · Escolher local para a pasta Servidores"))?;
            FOS_PICKFOLDERS
        } else if matches!(file, Pick::Background) {
            dialog.SetTitle(w!("Manga · Escolher imagens para o canal"))?;
            dialog.SetFileTypes(&[Common::COMDLG_FILTERSPEC {
                pszName: w!("Imagens PNG, JPEG ou WebP"),
                pszSpec: w!("*.png;*.jpg;*.jpeg;*.webp"),
            }])?;
            FOS_FILEMUSTEXIST | FOS_ALLOWMULTISELECT
        } else if matches!(file, Pick::Sound) {
            dialog.SetTitle(w!("Manga · Escolher áudio de até 1 minuto"))?;
            dialog.SetFileTypes(&[Common::COMDLG_FILTERSPEC {
                pszName: w!("Áudios MP3, WAV ou OGG"),
                pszSpec: w!("*.mp3;*.wav;*.ogg"),
            }])?;
            FOS_FILEMUSTEXIST
        } else {
            dialog.SetTitle(w!("Manga · Escolher foto"))?;
            dialog.SetFileTypes(&[Common::COMDLG_FILTERSPEC {
                pszName: w!("Imagens PNG ou JPEG"),
                pszSpec: w!("*.png;*.jpg;*.jpeg"),
            }])?;
            FOS_FILEMUSTEXIST
        };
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
        if !matches!(file, Pick::Background) {
            let name = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = PathBuf::from(OsString::from_wide(name.as_wide()));
            CoTaskMemFree(Some(name.as_ptr().cast()));
            return Ok(vec![path]);
        }
        let selection = dialog.GetResults()?;
        let mut paths = Vec::new();
        let count = selection.GetCount()?;
        ensure!(
            count <= super::files::wall::MAX_SLIDES as u32,
            "Escolha até 12 imagens por vez."
        );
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
fn pick_many(file: Pick) -> Result<Vec<PathBuf>> {
    use ashpd::desktop::{
        ResponseError,
        file_chooser::{FileFilter, SelectedFiles},
    };
    let images = FileFilter::new("Imagens")
        .mimetype("image/png")
        .mimetype("image/jpeg");
    let request = SelectedFiles::open_file().modal(true);
    let request = match file {
        Pick::Directory => request
            .title("Manga · Escolher local para a pasta Servidores")
            .directory(true),
        Pick::Background => request
            .title("Manga · Escolher imagens para o canal")
            .multiple(true)
            .filter(images.mimetype("image/webp")),
        Pick::Photo => request.title("Manga · Escolher foto").filter(images),
        Pick::Sound => request
            .title("Manga · Escolher áudio de até 1 minuto")
            .filter(
                FileFilter::new("Áudios MP3, WAV ou OGG")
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
    ensure!(
        files.uris().len() <= super::files::wall::MAX_SLIDES,
        "Escolha até 12 imagens por vez."
    );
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
