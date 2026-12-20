//! User-initiated, password-protected transfer of server memberships, history
//! and pinned media. Neither the OS vault key nor relay credentials travel.
use super::{LocalVault, folder};
use crate::platform::protection::{
    create_directory, create_new, directory, ordinary_file, present,
};
use age::{Decryptor, Encryptor, scrypt, secrecy::SecretString};
use anyhow::{Context, Result, ensure};
use parking_lot::Mutex;
use std::{
    cell::Cell,
    fmt, fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

mod archive;
#[cfg(test)]
mod tests;

const WORK_FACTOR: u8 = 17;
const HEADER_LIMIT: usize = 4096;
const FILE_LIMIT: u64 = (4_u64 << 30) - 1;
const BUSY: &str = "Uma cópia ou recuperação já está em andamento.";
const OCCUPIED: &str = "Use um perfil sem servidores. Nenhum acesso existente foi substituído.";
const INVALID: &str =
    "Senha incorreta ou cópia de recuperação inválida, incompleta ou incompatível.";
const WRITE_ERROR: &str =
    "Não foi possível proteger a cópia. Confira o cofre do sistema e o espaço disponível.";
const READ_ERROR: &str =
    "Não foi possível preparar a recuperação. Confira o cofre do sistema e o espaço disponível.";
static RECOVERY: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecoverySummary {
    pub servers: usize,
    /// Number of unique pinned objects. Disposable cache is never transferred.
    pub files: usize,
    /// Uncompressed, authenticated record bytes, excluding framing.
    pub bytes: u64,
}

#[derive(Debug)]
struct Notice(&'static str);
impl fmt::Display for Notice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for Notice {}

/// Drop parser diagnostics, system paths, identifiers and error chains before
/// crossing the worker boundary. Only our own fixed messages reach the UI.
fn public(error: anyhow::Error, fallback: &'static str) -> anyhow::Error {
    anyhow::anyhow!(error.downcast_ref::<Notice>().map_or(fallback, |m| m.0))
}

fn password(text: &str) -> Result<SecretString> {
    ensure!(
        text.len() <= 1024 && text.trim().len() >= 12,
        "Use uma senha de 12 a 1024 bytes, sem contar espaços nas pontas para o mínimo."
    );
    Ok(SecretString::from(text.to_owned()))
}

/// Keep malicious headers from feeding unlimited data to the generic age
/// parser. Once the header and nonce are parsed, only FILE_LIMIT applies.
struct Capped<'a, R> {
    remaining: &'a Cell<usize>,
    inner: R,
}
impl<R: Read> Read for Capped<'_, R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let left = self.remaining.get();
        let size = out.len().min(left);
        let read = self.inner.read(&mut out[..size])?;
        self.remaining.set(left - read);
        Ok(read)
    }
}

struct Part(PathBuf);
impl Drop for Part {
    fn drop(&mut self) {
        if !self.0.as_os_str().is_empty() {
            let _ = fs::remove_file(&self.0);
        }
    }
}

impl Part {
    /// No overwrite, including the race between the picker and publication.
    /// Use a hard link where supported. FAT removable media get a fresh copy
    /// of the completed ciphertext, never a plaintext temporary file.
    fn publish(&self, destination: &Path) -> Result<()> {
        if fs::hard_link(&self.0, destination).is_ok() {
            return Ok(());
        }
        let mut input = ordinary_file(&self.0)?;
        let output = create_new(destination)?;
        let mut pending = Part(destination.to_owned());
        let mut output = output;
        let size = input.metadata()?.len();
        ensure!(
            io::copy(&mut input, &mut output)? == size,
            "Cópia incompleta."
        );
        output.sync_all()?;
        drop(output);
        pending.0.clear();
        Ok(())
    }
}

struct Stage(PathBuf);
impl Stage {
    fn new(target: &Path) -> Result<Self> {
        let parent = target.parent().context("Pasta ausente.")?;
        folder::ordinary(parent, true)?;
        let root = parent.join(format!("Recuperacao-{:016x}", moxim::core::random_id()));
        create_directory(&root, false)?;
        Ok(Self(root))
    }

    fn activate(mut self, vault: &LocalVault, target: &Path) -> Result<()> {
        let staged = LocalVault(self.0.clone()).default_servers();
        vault.install_recovery(target, &staged)?;
        let original = std::mem::take(&mut self.0);
        // A fresh destination now owns Servidores directly. A preexisting
        // home photo uses the committed location inside this directory.
        let _ = fs::remove_dir(original);
        Ok(())
    }
}
impl Drop for Stage {
    fn drop(&mut self) {
        if !self.0.as_os_str().is_empty() {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

impl LocalVault {
    /// Run outside the paint thread. Requires a new, user-chosen file.
    pub fn backup(&self, path: &Path, passphrase: &str) -> Result<RecoverySummary> {
        let _guard = RECOVERY.try_lock().context(BUSY)?;
        let secret = password(passphrase)?;
        self.export_to(path, secret)
            .map_err(|e| public(e, WRITE_ERROR))
    }

    fn export_to(&self, path: &Path, secret: SecretString) -> Result<RecoverySummary> {
        ensure!(
            path.is_absolute() && !present(path)?,
            Notice("Escolha um novo arquivo para a cópia de recuperação.")
        );
        let parent = path.parent().context("Pasta ausente.")?;
        folder::ordinary(parent, true)?;
        let part = parent.join(format!(".manga-{:016x}.tmp", moxim::core::random_id()));
        let output = create_new(&part)?;
        let pending = Part(part);
        let mut output = output;
        let mut recipient = scrypt::Recipient::new(secret);
        recipient.set_work_factor(WORK_FACTOR);
        let encryptor = Encryptor::with_recipients(std::iter::once(&recipient as _))?;
        let mut encrypted = encryptor.wrap_output(&mut output)?;
        let summary = archive::write(self, &mut encrypted)?;
        encrypted.finish()?;
        ensure!(
            output.metadata()?.len() <= FILE_LIMIT,
            "Cópia muito grande."
        );
        output.sync_all()?;
        drop(output);
        pending.publish(path)?;
        Ok(summary)
    }

    /// Does not join a server or contact a relay. A restored identity is still
    /// subject to a fresh membership check on every connection.
    pub fn restore_backup(&self, path: &Path, passphrase: &str) -> Result<RecoverySummary> {
        let _guard = RECOVERY.try_lock().context(BUSY)?;
        let secret = password(passphrase)?;
        let target = self
            .recovery_target()
            .map_err(|_| anyhow::anyhow!(OCCUPIED))?;
        let input = ordinary_file(path)
            .map_err(|_| anyhow::anyhow!("Não foi possível abrir a cópia escolhida."))?;
        self.import_from(&target, input, secret)
            .map_err(|e| public(e, INVALID))
    }

    fn import_from(
        &self,
        target: &Path,
        input: fs::File,
        secret: SecretString,
    ) -> Result<RecoverySummary> {
        ensure!(input.metadata()?.len() <= FILE_LIMIT, "Cópia muito grande.");
        let remaining = Cell::new(HEADER_LIMIT);
        let decryptor = Decryptor::new(Capped {
            remaining: &remaining,
            inner: input.take(FILE_LIMIT + 1),
        })?;
        ensure!(decryptor.is_scrypt(), "A cópia precisa de senha.");
        remaining.set(usize::MAX);
        let mut identity = scrypt::Identity::new(secret);
        identity.set_max_work_factor(WORK_FACTOR);
        let mut decrypted = decryptor.decrypt(std::iter::once(&identity as _))?;
        if target == self.default_servers() {
            directory(&self.0, true).map_err(|_| Notice(READ_ERROR))?;
        }
        let stage = Stage::new(target).map_err(|_| Notice(READ_ERROR))?;
        let mut incoming = LocalVault(stage.0.clone());
        let summary = archive::read(self, &mut incoming, &mut decrypted)?;
        drop(decrypted);
        stage
            .activate(self, target)
            .map_err(|_| Notice(READ_ERROR))?;
        Ok(summary)
    }
}
