//! Transport profiles require an explicit local choice.
//! Server invitations never carry relay tokens or certificates.
use super::{LocalVault, open, protect, replace};
use anyhow::{Context, Result, ensure};
use peer_rooms::{Invitation, RelayCredential};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

const PURPOSE: &[u8] = b"Fluxo/P2P/relay/1";
const MAX_BYTES: u64 = 32768;

#[derive(Clone)]
pub struct RelayInfo {
    pub id: String,
    pub url: String,
}
impl RelayInfo {
    pub fn from_credential(network: &RelayCredential) -> Self {
        Self {
            id: network.id().to_string(),
            url: network.url().to_owned(),
        }
    }
}

impl LocalVault {
    fn network_file(&self, id: &str) -> PathBuf {
        self.0
            .join("Redes")
            .join(format!("{}.frl", blake3::hash(id.as_bytes()).to_hex()))
    }
    fn read_network(&self, file: &Path) -> Result<RelayCredential> {
        ensure!(
            file.symlink_metadata()?.is_file(),
            "Perfil de rede inválido."
        );
        let mut sealed = Vec::new();
        fs::File::open(file)?
            .take(MAX_BYTES + 1)
            .read_to_end(&mut sealed)?;
        ensure!(
            sealed.len() as u64 <= MAX_BYTES,
            "Perfil de rede muito grande."
        );
        let code = open(&sealed, PURPOSE)?;
        let relay = RelayCredential::parse(std::str::from_utf8(&code)?)?;
        ensure!(
            file == self.network_file(relay.id()),
            "Identificador de rede divergente."
        );
        Ok(relay)
    }
    pub fn relay(&self, id: &str) -> Result<RelayCredential> {
        self.read_network(&self.network_file(id))
            .context("Importe o código original em Início → Relay próprio.")
    }
    pub fn relays(&self) -> Result<(Vec<RelayInfo>, usize)> {
        let folder = self.0.join("Redes");
        if !folder.try_exists()? {
            return Ok((vec![], 0));
        }
        let mut list = vec![];
        let mut unreadable = 0;
        for file in fs::read_dir(folder)? {
            let path = file?.path();
            if path.extension().is_none_or(|e| e != "frl") {
                continue;
            }
            match self.read_network(&path) {
                Ok(relay) => list.push(RelayInfo::from_credential(&relay)),
                Err(_) => unreadable += 1,
            }
        }
        list.sort_by(|a, b| a.url.cmp(&b.url));
        Ok((list, unreadable))
    }
    pub fn save_relay(&self, relay: &RelayCredential) -> Result<()> {
        let existing = self.relays()?.0;
        ensure!(
            existing
                .iter()
                .all(|i| i.url != relay.url() || i.id == relay.id()),
            "Há outro certificado neste endereço. Confira as chaves com o operador."
        );
        replace(
            &self.network_file(relay.id()),
            &protect(relay.export()?.as_bytes(), PURPOSE)?,
        )
    }
    pub fn remove_relay(&self, id: &str) -> Result<()> {
        fs::remove_file(self.network_file(id)).context("Não foi possível remover o código local.")
    }

    /// Preview is local. Always display the matched network before connecting.
    pub fn preview(&self, code: &str) -> Result<(Invitation, Option<RelayInfo>)> {
        match Invitation::parse_on(code, &Default::default()) {
            Ok(offer) => Ok((offer, None)),
            Err(err) => {
                let Some(hint) = Invitation::relay_hint(code)? else {
                    return Err(err);
                };
                let mut matches = Vec::new();
                for item in self.relays()?.0 {
                    let credential = self.relay(&item.id)?;
                    if credential.matches_hint(&hint) {
                        matches
                            .push((Invitation::parse_with_relay(code, &credential)?, Some(item)));
                    }
                }
                ensure!(
                    matches.len() <= 1,
                    "Dois perfis para a mesma rota. Confira os códigos salvos."
                );
                matches.pop().context(
                    "Relay desconhecido. Confira o convite ou importe a rede em Relay próprio.",
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_and_replace_relay_access_under_dpapi() -> Result<()> {
        let tmp = std::env::temp_dir().join(format!("dtalk-relay-{}", moxim::core::random_id()));
        let vault = LocalVault(tmp.clone());
        let generate = || rcgen::generate_simple_self_signed(["127.0.0.1".to_owned()]);
        let host = generate()?;
        let url = "https://127.0.0.1:8443/";
        let first = RelayCredential::new(url, host.cert.der(), &[0; 32])?;
        let fresh = RelayCredential::new(url, host.cert.der(), &[2; 32])?;
        assert_eq!(first.id(), fresh.id());
        vault.save_relay(&first)?;
        let path = vault.network_file(first.id());
        let data = fs::read(&path)?;
        for raw in [
            url.as_bytes(),
            b"P2PN1-",
            first.id().as_bytes(),
            host.cert.der().as_ref(),
        ] {
            assert!(!data.windows(raw.len()).any(|s| s == raw));
        }
        assert!(open(&data, b"Fluxo/P2P/index/1").is_err());
        assert_eq!(vault.relays()?.0.len(), 1);
        let replacement = RelayCredential::new(url, generate()?.cert.der(), &[2; 32])?;
        assert!(vault.save_relay(&replacement).is_err());
        vault.save_relay(&fresh)?;
        let current = vault.relay(first.id())?;
        assert_eq!(fresh.export()?.as_str(), current.export()?.as_str());
        assert_ne!(first.export()?.as_str(), current.export()?.as_str());
        let wrong = vault.network_file(replacement.id());
        fs::copy(&path, &wrong)?;
        assert!(vault.relay(replacement.id()).is_err());
        assert_eq!(vault.relays()?.1, 1);
        fs::write(wrong, b"corrupt")?;
        assert_eq!(vault.relays()?.1, 1);
        vault.remove_relay(first.id())?;
        assert!(vault.relays()?.0.is_empty());
        assert!(vault.relay(first.id()).is_err());
        fs::remove_dir_all(tmp)?;
        Ok(())
    }
}
