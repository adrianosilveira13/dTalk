//! Bounded local storage. Never serialize invitations, window handles,
//! screen captures, audio packets or connection details here.
use anyhow::{Context, Result, ensure};
use serde::{Serialize, de::DeserializeOwned};
use std::{fs, io::Write, path::Path};

pub fn read<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let file = fs::File::open(path)?;
    ensure!(
        file.metadata()?.len() < 256 * 1024,
        "Arquivo de dados muito grande"
    );
    serde_json::from_reader(std::io::BufReader::new(file))
        .context("Não foi possível ler os dados locais")
}

pub fn save<T: Serialize>(path: &Path, data: &T) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    let result: Result<()> = (|| {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(&serde_json::to_vec(data)?)?;
        file.sync_data()?;
        drop(file);
        fs::rename(&tmp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result.context("Falha ao gravar os dados locais")
}
