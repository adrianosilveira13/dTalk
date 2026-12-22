//! Fixed membership private conversations. A different set of devices
//! always denotes a different conversation. The digest is a local index.
//! Authorization always uses the actual authenticated public keys.
use anyhow::{Result, ensure};
use iroh::PublicKey;
use std::{collections::HashSet, sync::Arc};

pub(crate) mod mail;
pub use mail::{GroupLog, GroupStore};

pub const MAX_GROUP: usize = 10;
pub const MAX_PRIVATE_GROUPS: usize = 24;
pub type GroupId = [u8; 32];

#[derive(Clone, PartialEq, Eq)]
pub struct PrivateGroup {
    server: PublicKey,
    members: Arc<[PublicKey]>,
    id: GroupId,
}
impl PrivateGroup {
    pub fn new(server: PublicKey, mut members: Vec<PublicKey>) -> Result<Self> {
        ensure!(
            (3..=MAX_GROUP).contains(&members.len()),
            "Grupo privado inválido."
        );
        members.sort_unstable_by_key(|k| *k.as_bytes());
        let ids = members
            .iter()
            .map(|&k| crate::short_id(server, k))
            .collect::<HashSet<_>>();
        ensure!(
            ids.len() == members.len(),
            "Os dispositivos precisam ser diferentes."
        );
        let mut input = b"Manga/private/group/1/".to_vec();
        input.extend_from_slice(server.as_bytes());
        for k in &members {
            input.extend_from_slice(k.as_bytes());
        }
        let id = crate::identity::digest(input);
        Ok(Self {
            server,
            members: members.into(),
            id,
        })
    }
    pub fn from_keys(server: PublicKey, keys: &[[u8; 32]]) -> Result<Self> {
        ensure!(
            (3..=MAX_GROUP).contains(&keys.len()) && keys.windows(2).all(|w| w[0] < w[1]),
            "Grupo privado inválido."
        );
        let members = keys
            .iter()
            .map(PublicKey::from_bytes)
            .collect::<Result<Vec<_>, _>>()?;
        Self::new(server, members)
    }
    pub fn id(&self) -> GroupId {
        self.id
    }
    pub fn server(&self) -> PublicKey {
        self.server
    }
    pub fn members(&self) -> &[PublicKey] {
        &self.members
    }
    pub fn keys(&self) -> Vec<[u8; 32]> {
        self.members.iter().map(|k| *k.as_bytes()).collect()
    }
    pub fn contains(&self, key: PublicKey) -> bool {
        self.members.contains(&key)
    }
}
