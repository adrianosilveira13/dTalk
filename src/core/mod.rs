//! Local types shared by the media client and user interface.
pub mod storage;
pub use fluxo_protocol::*;
use std::time::SystemTime;

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub fn random_id() -> u64 {
    let mut bytes = [0; 8];
    getrandom::fill(&mut bytes).expect("gerador do sistema");
    u64::from_le_bytes(bytes).max(1)
}
