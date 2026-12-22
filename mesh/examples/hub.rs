//! Single-use fixture for examples/python/hub.py. All I/O is synthetic
//! and confined to a fresh temporary directory on the loopback host.
mod common;
use anyhow::{Result, bail, ensure};
use peer_rooms::{
    hub::{Batch, Category, Details, Request, Selection, Status, Store},
    model::Kind,
    *,
};
use std::{fs, path::PathBuf, time::Duration};

#[derive(Clone)]
struct Local(PathBuf);
impl Vault for Local {
    fn store(&mut self, _: &Summary, _: &[u8]) -> Result<()> {
        Ok(())
    }
    fn hub_store(&self) -> Option<Box<dyn Store>> {
        Some(Box::new(self.clone()))
    }
}
impl Store for Local {
    fn directory(&self, _: PublicKey, _: PublicKey) -> Result<PathBuf> {
        Ok(self.0.clone())
    }
    fn load(&self, _: PublicKey, _: PublicKey) -> Result<Option<Vec<u8>>> {
        Ok(None)
    }
    fn save(&mut self, _: PublicKey, _: PublicKey, _: &[u8]) -> Result<()> {
        Ok(())
    }
}

fn main() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let index = tmp.path().join("hashes");
    fs::create_dir(&index)?;
    let source = tmp.path().join("Rust.bin");
    let mut sample = vec![0; 512 * 1024];
    sample.extend_from_slice(b"fixture");
    fs::write(&source, sample)?;
    let (host, _, started) = common::launch(Kind::Text, Local(index))?;
    let act = |request| {
        host.control
            .hub(request)?
            .recv_timeout(Duration::from_secs(3))?
    };
    act(Request::Publish(Selection::inspect(&source)?))?;
    let directory = tmp.path().join("Samples");
    fs::create_dir(&directory)?;
    fs::write(directory.join("A.bin"), b"not selected")?;
    fs::write(directory.join("B.bin"), b"chosen")?;
    let mut published = false;
    let mut expected = vec![77; 65536];
    expected.extend_from_slice(b"Python");
    let mut accepted = None;
    while started.elapsed() < common::TIMEOUT {
        std::thread::sleep(Duration::from_millis(20));
        let v = host.control.view();
        ensure!(v.hub.error.is_none());
        if !published && v.hub.files.iter().any(|f| f.name == "Rust.bin") {
            act(Request::PublishBatch {
                details: Details {
                    title: "Samples".into(),
                    category: Category::Documents,
                    ..Default::default()
                },
                entries: Batch::inspect(std::slice::from_ref(&directory))?.entries,
            })?;
            published = true;
        }
        if let Some(id) = accepted {
            let Some(file) = v.hub.file(id) else {
                // Only the sender can withdraw its publication. The copy
                // downloaded by Rust must still be available afterwards.
                ensure!(fs::read(tmp.path().join("Python.bin"))? == expected);
                let sent = |path: &str| v.hub.files.iter().find(|f| f.name == path).map(|f| f.sent);
                ensure!(sent("Samples/A.bin") == Some(0) && sent("Samples/B.bin") == Some(6));
                host.control.shutdown();
                return Ok(());
            };
            if let Some(t) = &file.download {
                ensure!(t.status != Status::Failed);
                if t.status == Status::Complete {
                    ensure!(fs::read(&t.path)? == expected);
                    ensure!(file.seeding);
                }
            }
        } else if let Some(file) = v.hub.files.iter().find(|f| {
            f.id.author != v.device
                && f.name == "Python.bin"
                && f.size == expected.len() as u64
                && f.available
        }) {
            accepted = Some(file.id);
            act(Request::Download {
                id: file.id,
                directory: tmp.path().to_owned(),
            })?;
        }
    }
    bail!("File hub exchange timed out")
}
