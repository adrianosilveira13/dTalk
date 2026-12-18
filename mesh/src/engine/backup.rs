//! History and photo checkpoints must not stall voice. Keep at most one task
//! and a dirty bit. A later synchronous commit always waits for the old writer.
use super::*;
use std::thread::{Builder, JoinHandle};

#[derive(Default)]
pub(super) struct Backup(Option<JoinHandle<Result<Checkpoint>>>);
struct Checkpoint {
    photo: Option<u64>,
    board: u64,
}

impl Backup {
    pub(super) fn pending(&self) -> bool {
        self.0.is_some()
    }
}

impl Drop for Backup {
    fn drop(&mut self) {
        if let Some(job) = self.0.take() {
            let _ = job.join();
        }
    }
}

impl Engine<'_> {
    pub(super) fn finish_backup(&mut self) {
        let Some(job) = self.backup.0.take() else {
            return;
        };
        match job.join() {
            Ok(Ok(Checkpoint {
                photo: version,
                board,
            })) => {
                self.confirm_board(board);
                // Another selection may have arrived during this write.
                // Only publish the exact revision that is now durable.
                if self.photos.saving() && version == self.own_photo_version() {
                    self.confirm_photo();
                }
            }
            _ => {
                self.rollback_sounds();
                self.dirty = true;
                self.app
                    .error("Não foi possível salvar o servidor. O aplicativo tentará de novo.");
            }
        }
    }

    fn own_photo_version(&self) -> Option<u64> {
        self.m.photos.get(&self.m.me.device).map(|r| r.version)
    }

    pub(super) fn poll_backup(&mut self) {
        if self.backup.0.as_ref().is_some_and(|job| job.is_finished()) {
            self.finish_backup();
        }
    }

    pub(super) fn periodic_backup(&mut self) -> Result<()> {
        if self.dirty && self.last_save.elapsed() >= Duration::from_secs(1) {
            self.start_backup()?;
        }
        Ok(())
    }

    pub(super) fn start_backup(&mut self) -> Result<()> {
        if self.backup.pending() {
            return Ok(());
        }
        // A new address remains unpublished until its counter is durable.
        if self.pending_route.is_some() {
            return self.save();
        }
        let Some(mut writer) = self.vault.background_writer() else {
            return self.save();
        };
        self.last_save = Instant::now();
        let info = self.info.clone();
        let key = self.key.clone();
        let membership = self.m.clone();
        let version = self.own_photo_version();
        let job = Builder::new()
            .name("peer-history".into())
            .spawn(move || {
                device::persist(writer.as_mut(), &info, &key, &membership)?;
                Ok(Checkpoint {
                    photo: version,
                    board: membership.board.epoch,
                })
            })
            .context("Não foi possível iniciar a gravação do servidor.")?;
        self.backup.0 = Some(job);
        self.dirty = false;
        Ok(())
    }
}
