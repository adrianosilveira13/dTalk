//! Desktop profiles reference a random key in Secret Service or the macOS Keychain.
//! Never recreate a missing key for an existing profile or save cleartext records.
use super::*;
use ring::aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
#[cfg(target_os = "linux")]
use secret_service::{EncryptionType, SecretService};
#[cfg(target_os = "linux")]
use std::collections::HashMap;
use std::{path::PathBuf, sync::OnceLock};
use zeroize::Zeroizing;

const MAGIC: &[u8; 4] = b"MLX\x01";
const KEY_BYTES: usize = 32;
static PROFILE: OnceLock<PathBuf> = OnceLock::new();
static KEY: OnceLock<LessSafeKey> = OnceLock::new();
static ACCESS: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

fn random<const N: usize>() -> Result<[u8; N]> {
    let mut data = [0; N];
    getrandom::fill(&mut data).map_err(|_| anyhow::anyhow!("Gerador aleatório indisponível."))?;
    Ok(data)
}

fn cipher(data: &[u8]) -> Result<LessSafeKey> {
    let key = UnboundKey::new(&AES_256_GCM, data)
        .map_err(|_| anyhow::anyhow!("Chave do perfil inválida."))?;
    Ok(LessSafeKey::new(key))
}

pub(in crate::platform) fn init(dir: &Path, qa: bool) -> Result<()> {
    #[cfg(debug_assertions)]
    if qa {
        // Only disposable debug profiles use a private local test key. They never
        // prompt for credentials or write to the user's desktop keyring.
        let path = dir.join(".qa-key");
        if !path.try_exists()? {
            replace(&path, &random::<KEY_BYTES>()?)?;
        }
        let bytes = Zeroizing::new(fs::read(path)?);
        let _ = KEY.set(cipher(&bytes)?);
        return Ok(());
    }
    ensure!(!qa, "Perfil de teste indisponível.");
    let marker = dir.join(".cofre");
    let existing = present(&marker)?;
    ensure!(
        existing || !crate::platform::peers::LocalVault(dir.to_path_buf()).has_protected_data()?,
        "O perfil protegido não tem referência ao cofre. Use uma cópia de recuperação em outro perfil."
    );
    PROFILE
        .set(marker)
        .map_err(|_| anyhow::anyhow!("Perfil já iniciado."))?;
    if existing {
        key(false)?;
    }
    Ok(())
}

async fn lookup(marker: &Path, create: bool) -> Result<LessSafeKey> {
    let existing = present(marker)?;
    ensure!(existing || create, "Referência do cofre ausente.");
    let id = if existing {
        ensure!(
            fs::symlink_metadata(marker)?.is_file() && fs::metadata(marker)?.len() == 32,
            "Referência do cofre inválida."
        );
        let id = String::from_utf8(bounded(marker, 32)?)
            .map_err(|_| anyhow::anyhow!("Referência do cofre inválida."))?;
        ensure!(
            id.bytes().all(|b| b.is_ascii_hexdigit()),
            "Referência do cofre inválida."
        );
        id
    } else {
        // The marker can disappear between startup and the first write.
        // Refuse a replacement key before contacting or unlocking the vault.
        let dir = marker.parent().context("Perfil indisponível.")?;
        ensure!(
            !crate::platform::peers::LocalVault(dir.to_path_buf()).has_protected_data()?,
            "Referência do cofre ausente."
        );
        format!("{:032x}", u128::from_le_bytes(random()?))
    };
    secret(marker, id, existing).await
}

#[cfg(target_os = "macos")]
async fn secret(marker: &Path, id: String, existing: bool) -> Result<LessSafeKey> {
    use std::ffi::{CString, c_char};
    unsafe extern "C" {
        fn mg_key(account: *const c_char, create: *const u8, dest: *mut u8) -> bool;
    }
    let name = CString::new(id.as_bytes())?;
    let fresh = if existing {
        None
    } else {
        Some(Zeroizing::new(random::<KEY_BYTES>()?))
    };
    let mut saved = Zeroizing::new([0u8; KEY_BYTES]);
    // SAFETY: both byte buffers are 32 bytes, and the keychain copies the
    // new secret before returning. A null create pointer requests read only.
    let ok = unsafe {
        mg_key(
            name.as_ptr(),
            fresh.as_ref().map_or(std::ptr::null(), |v| v.as_ptr()),
            saved.as_mut_ptr(),
        )
    };
    ensure!(ok, "Não foi possível acessar o cofre do macOS.");
    if let Some(key) = fresh {
        ensure!(
            key.as_slice() == saved.as_slice(),
            "O cofre não confirmou a chave."
        );
        replace(marker, id.as_bytes())?;
    }
    cipher(saved.as_slice())
}

#[cfg(target_os = "linux")]
async fn secret(marker: &Path, id: String, existing: bool) -> Result<LessSafeKey> {
    let service = SecretService::connect(EncryptionType::Dh).await?;
    let attributes = HashMap::from([
        ("application", crate::platform::APP_ID),
        ("profile", id.as_str()),
    ]);
    let secret = if existing {
        let results = service.search_items(attributes).await?;
        ensure!(
            results.unlocked.len() + results.locked.len() <= 1,
            "O cofre tem mais de uma chave para o perfil."
        );
        let item = if let Some(item) = results.unlocked.first() {
            item
        } else {
            let item = results
                .locked
                .first()
                .context("Chave do Manga ausente no cofre do sistema.")?;
            item.unlock().await?;
            item
        };
        Zeroizing::new(item.get_secret().await?)
    } else {
        let collection = service.get_default_collection().await?;
        if collection.is_locked().await? {
            collection.unlock().await?;
        }
        let bytes = Zeroizing::new(random::<KEY_BYTES>()?);
        let item = collection
            .create_item(
                "Manga · perfil local",
                attributes,
                bytes.as_slice(),
                false,
                "application/octet-stream",
            )
            .await?;
        let saved = Zeroizing::new(item.get_secret().await?);
        ensure!(
            saved.as_slice() == bytes.as_slice(),
            "O cofre não confirmou a chave."
        );
        replace(marker, id.as_bytes())?;
        saved
    };
    cipher(&secret)
}

fn key(create: bool) -> Result<&'static LessSafeKey> {
    if let Some(k) = KEY.get() {
        return Ok(k);
    }
    let _guard = ACCESS.lock();
    if let Some(k) = KEY.get() {
        return Ok(k);
    }
    // Tests only ever process synthetic records, in temporary directories.
    if cfg!(test) {
        let bytes = Zeroizing::new(random::<KEY_BYTES>()?);
        return Ok(KEY.get_or_init(|| cipher(bytes.as_slice()).expect("AES-256 key length")));
    }
    let marker = PROFILE.get().context("Perfil indisponível.")?;
    // A vault operation may run on a network runtime. Keep the D-Bus executor separate.
    let loaded = std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(lookup(marker, create))
    })
    .join()
    .map_err(|_| anyhow::anyhow!("Falha ao consultar o cofre."))?
    .map_err(|_| {
        anyhow::anyhow!(if cfg!(target_os = "macos") {
            "Desbloqueie as Chaves do macOS para acessar os servidores do Manga."
        } else {
            "Desbloqueie o cofre de senhas do Linux para acessar os servidores do Manga."
        })
    })?;
    Ok(KEY.get_or_init(|| loaded))
}

pub(in crate::platform) fn protect(input: &[u8], purpose: &[u8]) -> Result<Vec<u8>> {
    ensure!(!input.is_empty(), "Sem dados para proteger.");
    let nonce = random::<NONCE_LEN>()?;
    let mut output =
        Vec::with_capacity(MAGIC.len() + NONCE_LEN + input.len() + AES_256_GCM.tag_len());
    output.extend_from_slice(MAGIC);
    output.extend_from_slice(&nonce);
    output.extend_from_slice(input);
    let tag = key(true)?
        .seal_in_place_separate_tag(
            Nonce::assume_unique_for_key(nonce),
            Aad::from(purpose),
            &mut output[MAGIC.len() + NONCE_LEN..],
        )
        .map_err(|_| anyhow::anyhow!("Não foi possível proteger o registro."))?;
    output.extend_from_slice(tag.as_ref());
    Ok(output)
}

pub(in crate::platform) fn open(input: &[u8], purpose: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    let (nonce, data) = input
        .strip_prefix(MAGIC)
        .and_then(|s| s.split_first_chunk::<NONCE_LEN>())
        .context("Registro protegido incompatível com este perfil local.")?;
    let mut buffer = Zeroizing::new(data.to_vec());
    let len = key(false)?
        .open_in_place(
            Nonce::assume_unique_for_key(*nonce),
            Aad::from(purpose),
            &mut buffer,
        )
        .map_err(|_| anyhow::anyhow!("Registro inválido ou de outro perfil."))?
        .len();
    buffer.truncate(len);
    Ok(buffer)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fresh_nonce_and_truncated_records() -> Result<()> {
        let data = protect(b"test", b"photo")?;
        assert_ne!(data, protect(b"test", b"photo")?);
        for n in 0..data.len() {
            assert!(open(&data[..n], b"photo").is_err());
        }
        Ok(())
    }

    #[test]
    #[cfg(target_os = "linux")]
    #[ignore = "Use a disposable Secret Service on an isolated session bus"]
    fn saved_key_can_reopen_a_linux_profile() -> Result<()> {
        ensure!(
            std::env::var("MANGA_TEST_KEYRING").as_deref() == Ok("disposable"),
            "Use a disposable keyring"
        );
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let root = std::env::temp_dir().join(format!("manga-secret-{}", moxim::core::random_id()));
        super::super::super::private_dir(&root)?;
        let marker = root.join(".cofre");
        let first = runtime.block_on(lookup(&marker, true))?;
        let nonce = random::<NONCE_LEN>()?;
        let mut bytes = b"local test profile".to_vec();
        first
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(nonce),
                Aad::from(b"test"),
                &mut bytes,
            )
            .map_err(|_| anyhow::anyhow!("Could not save fixture"))?;
        let second = runtime.block_on(lookup(&marker, false))?;
        let plain = second
            .open_in_place(
                Nonce::assume_unique_for_key(nonce),
                Aad::from(b"test"),
                &mut bytes,
            )
            .map_err(|_| anyhow::anyhow!("Could not reopen fixture"))?;
        assert_eq!(plain, b"local test profile");
        let reference = std::fs::read(&marker)?;
        std::fs::write(root.join("perfil.mgp"), b"synthetic encrypted profile")?;
        std::fs::remove_file(&marker)?;
        assert!(runtime.block_on(lookup(&marker, true)).is_err());
        assert!(!present(&marker)?);
        std::fs::write(&marker, b"00000000000000000000000000000000")?;
        assert!(runtime.block_on(lookup(&marker, true)).is_err());
        assert_eq!(std::fs::read(&marker)?, b"00000000000000000000000000000000");
        std::fs::write(&marker, &reference)?;
        runtime.block_on(lookup(&marker, false))?;
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
}
