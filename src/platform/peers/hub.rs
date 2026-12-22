//! Private hub state is bound to this machine's server and device keys.
//! Never include path approvals, partials or proofs in recovery exports.
use super::{LocalVault, PublicKey, bounded, open, protect, replace};
use crate::platform::protection::{directory, present, remove_snapshot};
use anyhow::{Result, ensure};
use peer_rooms::hub::Store;
use std::{fs, path::PathBuf};

const SNAPSHOT: &str = "catalogo.mgh";
const LIMIT: u64 = 96 * 1024 * 1024;

fn purpose(server: PublicKey, device_label: &str) -> Vec<u8> {
    [
        b"Manga/hub/local/1/".as_slice(),
        server.as_bytes(),
        device_label.as_bytes(),
    ]
    .concat()
}
fn label(key: PublicKey) -> String {
    blake3::hash(key.as_bytes()).to_hex().to_string()
}

impl Store for LocalVault {
    fn disposable(&self) -> bool {
        cfg!(debug_assertions)
            && self.0.ends_with("MoximStudio-QA")
            && std::env::args_os().any(|arg| arg == "--test=p2p-chat-preview")
    }
    fn directory(&self, server: PublicKey, device: PublicKey) -> Result<PathBuf> {
        let mut dir = self.0.join("Hub");
        directory(&dir, true)?;
        for key in [server, device] {
            dir.push(label(key));
            directory(&dir, true)?;
        }
        Ok(dir)
    }
    fn load(&self, server: PublicKey, device: PublicKey) -> Result<Option<Vec<u8>>> {
        let file = self.directory(server, device)?.join(SNAPSHOT);
        if !present(&file)? {
            return Ok(None);
        }
        Ok(Some(
            open(&bounded(&file, LIMIT)?, &purpose(server, &label(device)))?.to_vec(),
        ))
    }
    fn save(&mut self, server: PublicKey, device: PublicKey, data: &[u8]) -> Result<()> {
        let path = self.directory(server, device)?.join(SNAPSHOT);
        let encrypted = protect(data, &purpose(server, &label(device)))?;
        ensure!(
            encrypted.len() as u64 <= LIMIT,
            "Catálogo local muito grande."
        );
        replace(&path, &encrypted)
    }
}

impl LocalVault {
    pub(super) fn forget_hub(&self, server: PublicKey) -> Result<()> {
        let base = self.0.join("Hub");
        if !present(&base)? {
            return Ok(());
        }
        directory(&base, false)?;
        let root = base.join(label(server));
        if !present(&root)? {
            return Ok(());
        }
        directory(&root, false)?;
        let hex = |s: &str, n| s.len() == n && s.bytes().all(|b| b.is_ascii_hexdigit());
        for device in fs::read_dir(&root)? {
            let path = device?.path();
            let Some(device) = path
                .file_name()
                .and_then(|s| s.to_str())
                .filter(|s| hex(s, 64))
            else {
                continue;
            };
            directory(&path, false)?;
            // Unavailable drives and damaged checkpoints must not prevent
            // forgetting the server. Never scan the destination for files.
            if let Ok(bytes) = bounded(&path.join(SNAPSHOT), LIMIT)
                && let Ok(state) = open(&bytes, &purpose(server, device))
            {
                let _ = peer_rooms::hub::discard_partials(server, &state);
            }
            for entry in fs::read_dir(&path)? {
                let file = entry?.path();
                if file.file_name().is_some_and(|s| s == SNAPSHOT)
                    || (file.extension().is_some_and(|s| s == "tree")
                        && file
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .is_some_and(|s| hex(s, 16)))
                {
                    remove_snapshot(&file)?;
                }
            }
            let _ = fs::remove_dir(path);
        }
        let _ = fs::remove_dir(root);
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use peer_rooms::{
        Channel, Device, Policy,
        model::{Kind, Profile},
    };

    fn device() -> Result<PublicKey> {
        Ok(Device::create(
            "Loopback".into(),
            0,
            Policy::Isolated,
            vec![Channel::new("Test", Kind::Text, 0)],
            Profile {
                name: "Tester".into(),
                avatar: 0,
            },
        )?
        .public_key())
    }

    #[test]
    fn local_hub_state_is_private_and_bound_to_one_server_and_device() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut vault = LocalVault(tmp.path().to_path_buf());
        let (a, b, client) = (device()?, device()?, device()?);
        let secret = b"/private/path/example-file.txt";
        Store::save(&mut vault, a, client, secret)?;
        let path = Store::directory(&vault, a, client)?;
        let raw = fs::read(path.join(SNAPSHOT))?;
        assert!(!raw.windows(secret.len()).any(|w| w == secret));
        assert_eq!(Store::load(&vault, a, client)?.unwrap(), secret);
        for (server, who) in [(b, client), (a, b)] {
            let dir = Store::directory(&vault, server, who)?;
            replace(&dir.join(SNAPSHOT), &raw)?;
            assert!(Store::load(&vault, server, who).is_err());
        }
        Store::save(&mut vault, b, client, b"other")?;
        let tree = path.join("1234567890abcdef.tree");
        let unrelated = path.join("keep.txt");
        replace(&tree, b"test")?;
        replace(&unrelated, b"mine")?;
        vault.forget_hub(a)?;
        assert!(!path.join(SNAPSHOT).exists() && !tree.exists());
        assert_eq!(fs::read(unrelated)?, b"mine");
        assert_eq!(Store::load(&vault, b, client)?.unwrap(), b"other");
        Ok(())
    }
}
