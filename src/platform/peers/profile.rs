//! Migrate the legacy desktop settings in place. A failed unlock, parse or
//! verification must not turn an existing profile into a new default account.
use super::{LocalVault, open, protect, replace};
use crate::platform::protection::{bounded, present};
use anyhow::{Result, ensure};
use serde::{Serialize, de::DeserializeOwned};
use std::fs;
use zeroize::Zeroizing;

const LEGACY: &str = "perfil.json";
const PROFILE: &str = "perfil.mgp";
const PURPOSE: &[u8] = b"Manga/profile/settings/2";
const LIMIT: u64 = 256 * 1024;
const LOCKED: &str = "Não foi possível abrir o perfil protegido. Confira o cofre do sistema ou restaure uma cópia em outro perfil.";
const INVALID: &str = "Não foi possível ler as preferências salvas. O perfil original foi mantido.";

fn decode<T: DeserializeOwned>(data: &[u8]) -> Result<T> {
    ensure!(
        (data.len() as u64) < LIMIT
            && data.iter().find(|b| !b.is_ascii_whitespace()) == Some(&b'{'),
        INVALID
    );
    serde_json::from_slice(data).map_err(|_| anyhow::anyhow!(INVALID))
}

impl LocalVault {
    /// Does not take the session or cache locks. The desktop keyring worker may
    /// need this while an initial identity or media write is waiting for it.
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    pub(in crate::platform) fn has_protected_data(&self) -> Result<bool> {
        for fixed in [PROFILE, "PastaServidores.fpl", "Cache.mfp"] {
            if present(&self.0.join(fixed))? {
                return Ok(true);
            }
        }
        for (folder, suffixes) in [
            ("Servidores", &["fp2", "fpc", "fpr"][..]),
            ("Redes", &["frl"][..]),
            ("Metricas", &["fmr"][..]),
            ("Conversas", &["mgc", "mga", "mgs"][..]),
        ] {
            let dir = self.0.join(folder);
            if present(&dir)? {
                super::folder::ordinary(&dir, true)?;
                for entry in fs::read_dir(dir)? {
                    if entry?
                        .path()
                        .extension()
                        .and_then(|v| v.to_str())
                        .is_some_and(|s| suffixes.contains(&s))
                    {
                        return Ok(true);
                    }
                }
            }
        }
        Ok(!super::files::records(&self.default_servers())?.is_empty())
    }

    fn profile_bytes(&self) -> Result<Zeroizing<Vec<u8>>> {
        let bytes = bounded(&self.0.join(PROFILE), LIMIT + 65_536)?;
        open(&bytes, PURPOSE).map_err(|_| anyhow::anyhow!(LOCKED))
    }

    pub fn read_profile<T: DeserializeOwned>(&self) -> Result<Option<T>> {
        let legacy = self.0.join(LEGACY);
        let protected = self.0.join(PROFILE);
        if present(&protected)? {
            let clear = self.profile_bytes()?;
            let decoded = decode(&clear)?;
            // An interrupted migration can leave both files. Remove only
            // an exact duplicate, never an independent copy edited elsewhere.
            if present(&legacy)? {
                let old = Zeroizing::new(bounded(&legacy, LIMIT)?);
                ensure!(old.as_slice() == clear.as_slice(), INVALID);
                fs::remove_file(legacy)?;
            }
            return Ok(Some(decoded));
        }
        if !present(&legacy)? {
            return Ok(None);
        }
        let original = Zeroizing::new(bounded(&legacy, LIMIT)?);
        let settings = decode(&original)?;
        // Keep unknown 1.x fields intact until the user's next explicit edit.
        let sealed = protect(&original, PURPOSE).map_err(|_| anyhow::anyhow!(LOCKED))?;
        replace(&protected, &sealed)?;
        let reopened = self.profile_bytes()?;
        ensure!(reopened.as_slice() == original.as_slice(), INVALID);
        ensure!(
            Zeroizing::new(bounded(&legacy, LIMIT)?).as_slice() == original.as_slice(),
            INVALID
        );
        fs::remove_file(legacy)?;
        Ok(Some(settings))
    }

    pub fn save_profile<T: Serialize>(&self, profile: &T) -> Result<()> {
        ensure!(!present(&self.0.join(LEGACY))?, INVALID);
        if present(&self.0.join(PROFILE))? {
            // Do not overwrite another account's file after an unlock error.
            let _settings: serde_json::Value = decode(&self.profile_bytes()?)?;
        }
        let data = Zeroizing::new(serde_json::to_vec(profile)?);
        ensure!(
            (data.len() as u64) < LIMIT && data.starts_with(b"{"),
            INVALID
        );
        let sealed = protect(&data, PURPOSE).map_err(|_| anyhow::anyhow!(LOCKED))?;
        replace(&self.0.join(PROFILE), &sealed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn temporary() -> Result<LocalVault> {
        let root = std::env::temp_dir().join(format!("manga-profile-{}", moxim::core::random_id()));
        fs::create_dir(&root)?;
        Ok(LocalVault(root))
    }

    #[test]
    fn migration_is_verified_resumable_and_preserves_unrecognized_fields() -> Result<()> {
        let vault = temporary()?;
        let legacy = vault.0.join(LEGACY);
        let target = vault.0.join(PROFILE);
        let value = json!({"profile":{"name":"Visitante privado","avatar":2},"forward_percent":null,"other":29});
        let clear = serde_json::to_vec(&value)?;
        fs::write(&legacy, &clear)?;
        assert!(vault.save_profile(&json!({})).is_err());
        assert_eq!(vault.read_profile::<Value>()?, Some(value.clone()));
        assert!(!legacy.exists());
        let original = fs::read(&target)?;
        assert!(
            !original
                .windows(b"Visitante privado".len())
                .any(|w| w == b"Visitante privado")
        );
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        assert!(vault.has_protected_data()?);
        fs::write(&legacy, &clear)?;
        assert_eq!(vault.read_profile::<Value>()?, Some(value.clone()));
        assert!(!legacy.exists());
        fs::write(&legacy, b"{}")?;
        assert!(vault.read_profile::<Value>().is_err());
        assert_eq!(fs::read(&legacy)?, b"{}");
        assert_eq!(fs::read(&target)?, original);
        fs::remove_file(&legacy)?;
        vault.save_profile(&value)?;
        assert_ne!(fs::read(&target)?, original);
        assert_eq!(vault.read_profile::<Value>()?, Some(value));
        fs::remove_dir_all(vault.0)?;
        Ok(())
    }

    #[test]
    fn unavailable_key_and_corruption_never_reset_or_overwrite_the_profile() -> Result<()> {
        let vault = temporary()?;
        assert!(vault.read_profile::<Value>()?.is_none());
        let legacy = vault.0.join(LEGACY);
        fs::write(&legacy, b"{\"name\":\"unclosed")?;
        assert!(vault.read_profile::<Value>().is_err());
        assert_eq!(fs::read(&legacy)?, b"{\"name\":\"unclosed");
        fs::remove_file(legacy)?;
        let path = vault.0.join(PROFILE);
        for invalid in [protect(b"{}", b"another account")?, vec![0; 12]] {
            fs::write(&path, &invalid)?;
            assert!(vault.read_profile::<Value>().is_err());
            assert!(vault.save_profile(&json!({})).is_err());
            assert_eq!(fs::read(&path)?, invalid);
        }
        fs::remove_dir_all(vault.0)?;
        Ok(())
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn a_missing_marker_is_not_a_fresh_keyring() -> Result<()> {
        let vault = temporary()?;
        fs::create_dir_all(vault.default_servers().join("Arquivos/objetos"))?;
        assert!(!vault.has_protected_data()?);
        let snapshot = vault.default_servers().join("old.fp2");
        fs::write(&snapshot, b"locked")?;
        assert!(vault.has_protected_data()?);
        fs::remove_file(snapshot)?;
        let chats = vault.0.join("Conversas");
        fs::create_dir(&chats)?;
        for ext in ["mgc", "mga", "mgs"] {
            let record = chats.join(format!("saved.{ext}"));
            assert!(!vault.has_protected_data()?);
            fs::write(&record, b"locked")?;
            assert!(vault.has_protected_data()?);
            fs::remove_file(record)?;
        }
        fs::write(vault.0.join("PastaServidores.fpl"), b"locked")?;
        assert!(vault.has_protected_data()?);
        fs::remove_dir_all(vault.0)?;
        Ok(())
    }
}
