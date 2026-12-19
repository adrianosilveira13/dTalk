//! Per-user authenticated storage. Purpose strings separate record types.
use anyhow::{Context, Result, ensure};
#[cfg(windows)]
use std::ptr;
use std::{fs, io::Write, path::Path};
#[cfg(target_os = "linux")]
mod keyring;
#[cfg(target_os = "linux")]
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

pub(super) fn replace(path: &Path, data: &[u8]) -> Result<()> {
    fs::create_dir_all(path.parent().context("Sem pasta local.")?)?;
    let tmp = path.with_extension(format!("{}.tmp", moxim::core::random_id()));
    let mut options = fs::File::options();
    #[cfg(target_os = "linux")]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.write(true).create_new(true).open(&tmp)?;
    let result: Result<()> = (|| {
        file.write_all(data)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)?;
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
