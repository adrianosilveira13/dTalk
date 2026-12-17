//! Periodic history checkpoints must not stall voice. Keep at most one task
//! and a dirty bit. A later synchronous commit always waits for the old writer.
use super::*;
use std::thread::{Builder, JoinHandle};

#[derive(Default)]
pub(super) struct Backup(Option<JoinHandle<Result<()>>>);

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
        if let Some(job) = self.backup.0.take()
            && !matches!(job.join(), Ok(Ok(())))
        {
            self.dirty = true;
            self.app
                .error("Não foi possível salvar o histórico. O aplicativo tentará de novo.");
        }
    }

    pub(super) fn periodic_backup(&mut self) -> Result<()> {
        if self.backup.0.as_ref().is_some_and(|job| !job.is_finished()) {
            return Ok(());
        }
        self.finish_backup();
        if !self.dirty || self.last_save.elapsed() < Duration::from_secs(1) {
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
        let job = Builder::new()
            .name("peer-history".into())
            .spawn(move || device::persist(writer.as_mut(), &info, &key, &membership))
            .context("Não foi possível iniciar a gravação do histórico.")?;
        self.backup.0 = Some(job);
        self.dirty = false;
        Ok(())
    }
}
