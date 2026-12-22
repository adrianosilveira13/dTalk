use super::common::Memory;
use anyhow::{Result, ensure};
use hmac::{Hmac, KeyInit, Mac};
use peer_rooms::{GroupId, GroupStore, PublicKey, Summary, Vault};
use sha2::Sha256;
use std::sync::{Arc, Mutex};
use zeroize::Zeroizing;

// The restart fixture also authenticates the log. The application uses the
// account vault instead. This key only lives as long as the in-memory profile.
struct TestAccount(Zeroizing<[u8; 32]>);
impl Default for TestAccount {
    fn default() -> Self {
        let mut key = Zeroizing::new([0; 32]);
        getrandom::fill(key.as_mut()).unwrap();
        Self(key)
    }
}

#[derive(Clone, Default)]
pub struct ProfileStore {
    account: Arc<TestAccount>,
    pub membership: Memory,
    pub groups: Arc<Mutex<std::collections::HashMap<GroupId, Vec<u8>>>>,
    pub fail: Arc<std::sync::atomic::AtomicBool>,
    pub fail_removing: Arc<Mutex<Option<GroupId>>>,
}
impl ProfileStore {
    fn authenticator(&self, server: PublicKey, device: PublicKey, id: GroupId) -> Hmac<Sha256> {
        let mut mac = Hmac::<Sha256>::new_from_slice(self.account.0.as_ref()).unwrap();
        mac.update(server.as_bytes());
        mac.update(device.as_bytes());
        mac.update(&id);
        mac
    }
}
impl GroupStore for ProfileStore {
    fn groups(&self, _: PublicKey, _: PublicKey) -> Result<Vec<GroupId>> {
        Ok(self.groups.lock().unwrap().keys().copied().collect())
    }
    fn read(&self, server: PublicKey, device: PublicKey, id: GroupId) -> Result<Vec<u8>> {
        let rows = self.groups.lock().unwrap();
        let (tag, bytes) = rows
            .get(&id)
            .and_then(|row| row.split_at_checked(32))
            .ok_or_else(|| anyhow::anyhow!("invalid log"))?;
        let mut mac = self.authenticator(server, device, id);
        mac.update(bytes);
        mac.verify_slice(tag)
            .map_err(|_| anyhow::anyhow!("invalid log"))?;
        Ok(bytes.to_vec())
    }
    fn erase(&self, _: PublicKey, _: PublicKey, id: GroupId) -> Result<()> {
        ensure!(
            !self.fail.load(std::sync::atomic::Ordering::Relaxed)
                && *self.fail_removing.lock().unwrap() != Some(id),
            "disk error"
        );
        self.groups.lock().unwrap().remove(&id);
        Ok(())
    }
    fn write(&self, server: PublicKey, device: PublicKey, id: GroupId, bytes: &[u8]) -> Result<()> {
        anyhow::ensure!(
            !self.fail.load(std::sync::atomic::Ordering::Relaxed),
            "disk full"
        );
        let mut mac = self.authenticator(server, device, id);
        mac.update(bytes);
        let mut row = mac.finalize().into_bytes().to_vec();
        row.extend_from_slice(bytes);
        self.groups.lock().unwrap().insert(id, row);
        Ok(())
    }
}
impl Vault for ProfileStore {
    fn store(&mut self, info: &Summary, data: &[u8]) -> Result<()> {
        self.membership.store(info, data)
    }
    fn group_store(&self) -> Option<Box<dyn GroupStore>> {
        Some(Box::new(self.clone()))
    }
}
