//! Per-user authenticated storage. Purpose strings separate record types.
use anyhow::{Context, Result, ensure};
#[cfg(windows)]
use std::ptr;
use std::{
    fs,
    io::{Read, Write},
    path::Path,
};
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod keyring;
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(super) use keyring::{init, open, protect};
#[cfg(windows)]
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    },
};
#[cfg(windows)]
use zeroize::Zeroizing;

/// A JSON error may echo a string or a field name from the decrypted data.
/// Drop the cause before the error can reach a notification or a debug log.
pub(super) fn decode_record<T: serde::de::DeserializeOwned>(
    bytes: &[u8],
    failure: &'static str,
) -> Result<T> {
    serde_json::from_slice(bytes).map_err(|_| anyhow::anyhow!(failure))
}

#[cfg(windows)]
fn blob(data: &[u8]) -> Result<CRYPT_INTEGER_BLOB> {
    Ok(CRYPT_INTEGER_BLOB {
        cbData: data.len().try_into()?,
        pbData: data.as_ptr().cast_mut(),
    })
}
#[cfg(windows)]
fn transform(input: &[u8], purpose: &[u8], encrypt: bool) -> Result<Vec<u8>> {
    ensure!(!input.is_empty(), "Sem dados para proteger.");
    let data = blob(input)?;
    let extra = blob(purpose)?;
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY: both read-only inputs outlive the call. UI is disabled.
    // DPAPI owns the allocation returned on success.
    let result = unsafe {
        if encrypt {
            CryptProtectData(
                &data,
                ptr::null(),
                &extra,
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &data,
                ptr::null_mut(),
                &extra,
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        }
    };
    ensure!(
        result != 0 && !out.pbData.is_null(),
        "Não foi possível acessar estes dados na conta atual do Windows."
    );
    // SAFETY: DPAPI returns cbData bytes. Copy them before clearing
    // the buffer and releasing it with LocalFree.
    unsafe {
        let decoded = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        if !encrypt {
            ptr::write_bytes(out.pbData, 0, out.cbData as usize);
            std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
        }
        LocalFree(out.pbData.cast());
        Ok(decoded)
    }
}
#[cfg(windows)]
pub(super) fn protect(input: &[u8], purpose: &[u8]) -> Result<Vec<u8>> {
    transform(input, purpose, true)
}
#[cfg(windows)]
pub(super) fn open(input: &[u8], purpose: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    transform(input, purpose, false).map(Zeroizing::new)
}

/// Open only ordinary local files. A dangling link is an error, never a
/// missing profile. Check the opened handle as well as the directory entry.
pub(super) fn ordinary_file(path: &Path) -> Result<fs::File> {
    let mut options = fs::File::options();
    options.read(true);
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    std::os::unix::fs::OpenOptionsExt::custom_flags(
        &mut options,
        libc::O_NOFOLLOW | libc::O_NONBLOCK,
    );
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
        };
        options
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .share_mode(FILE_SHARE_READ);
    }
    let file = options.open(path)?;
    let meta = file.metadata()?;
    ensure!(
        meta.is_file(),
        "O caminho não aponta para um arquivo local."
    );
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        ensure!(
            meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
            "Atalho não permitido."
        );
    }
    Ok(file)
}

// A Windows handle opened with FILE_SHARE_READ prevents replacement or
// deletion until it closes. Coordinate only the read and final file-system
// operation. In particular, never hold a write lock during sync_all.
// A bounded set of locks lets unrelated files make progress in parallel.
#[cfg(windows)]
fn snapshot_gate(path: &Path) -> &'static parking_lot::RwLock<()> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    static GATES: [parking_lot::RwLock<()>; 64] = [const { parking_lot::RwLock::new(()) }; 64];
    let mut key = DefaultHasher::new();
    path.file_name().hash(&mut key);
    &GATES[key.finish() as usize % GATES.len()]
}

pub(super) fn read_snapshot<T>(
    path: &Path,
    read: impl FnOnce(&mut fs::File) -> Result<T>,
) -> Result<T> {
    #[cfg(windows)]
    let _guard = snapshot_gate(path).read();
    let mut file = ordinary_file(path)?;
    read(&mut file)
}

pub(super) fn remove_snapshot(path: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    let _guard = snapshot_gate(path).write();
    fs::remove_file(path)
}

pub(super) fn bounded(path: &Path, limit: u64) -> Result<Vec<u8>> {
    read_snapshot(path, |file| {
        let large = "Arquivo local muito grande.";
        ensure!(file.metadata()?.len() <= limit, large);
        let mut bytes = Vec::new();
        file.take(limit + 1).read_to_end(&mut bytes)?;
        ensure!(bytes.len() as u64 <= limit, large);
        Ok(bytes)
    })
}

pub(super) fn present(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

/// Do not silently follow a link into another application's records. A new
/// app-owned directory is private even when the inherited umask is permissive.
pub(super) fn directory(path: &Path, create: bool) -> Result<()> {
    if create && !present(path)? {
        create_directory(path, true)?;
    }
    let meta = fs::symlink_metadata(path)?;
    ensure!(meta.is_dir(), "Pasta de dados inválida.");
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        ensure!(
            meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
            "Atalho não permitido."
        );
    }
    Ok(())
}

pub(super) fn create_directory(path: &Path, recursive: bool) -> std::io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(recursive);
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path)
}

pub(super) fn create_new(path: &Path) -> std::io::Result<fs::File> {
    let mut options = fs::File::options();
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.write(true).create_new(true).open(path)
}

pub(super) fn replace(path: &Path, data: &[u8]) -> Result<()> {
    let parent = path.parent().context("Sem pasta local.")?;
    directory(parent, true)?;
    let tmp = path.with_extension(format!("{}.tmp", moxim::core::random_id()));
    let mut file = create_new(&tmp)?;
    let result: Result<()> = (|| {
        file.write_all(data)?;
        file.sync_all()?;
        drop(file);
        #[cfg(windows)]
        let _guard = snapshot_gate(path).write();
        fs::rename(&tmp, path)?;
        // The rename is the transaction's commit point. Reporting an error
        // after it could make the caller delete newly activated records.
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        let _ = fs::File::open(parent).and_then(|dir| dir.sync_all());
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result.context("Não foi possível salvar os dados protegidos.")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn readers_finish_their_copy_during_replacement_and_local_erasure() -> Result<()> {
        let path = std::env::temp_dir().join(format!("manga-read-{}", moxim::core::random_id()));
        create_new(&path)?.write_all(b"old")?;
        for expected in [b"old", b"new"] {
            let path = &path;
            std::thread::scope(|scope| -> Result<()> {
                let writer = read_snapshot(path, |file| {
                    let (tx, rx) = std::sync::mpsc::sync_channel(0);
                    let writer = scope.spawn(move || -> Result<()> {
                        tx.send(()).unwrap();
                        if expected == b"old" {
                            replace(path, b"new")?;
                        } else {
                            remove_snapshot(path)?;
                        }
                        Ok(())
                    });
                    rx.recv().unwrap();
                    let mut data = Vec::new();
                    file.read_to_end(&mut data)?;
                    assert_eq!(data, expected);
                    Ok(writer)
                })?;
                writer.join().unwrap()
            })?;
        }
        assert!(!present(&path)?);
        Ok(())
    }

    #[test]
    fn per_user_roundtrip_and_substitution() -> Result<()> {
        let payload = b"synthetic-test-account";
        let mut data = protect(payload, b"example-purpose")?;
        assert!(!data.windows(payload.len()).any(|b| b == payload));
        assert_eq!(open(&data, b"example-purpose")?.as_slice(), payload);
        assert!(open(&data, b"response").is_err());
        let i = data.len() / 2;
        data[i] ^= 1;
        assert!(open(&data, b"example-purpose").is_err());
        Ok(())
    }
}
