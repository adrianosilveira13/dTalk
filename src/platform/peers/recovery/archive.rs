//! Framing inside age v1. No path, external resource, compression, or OS
//! ciphertext is accepted. Bound counts and lengths before allocation.
use super::{FILE_LIMIT, Notice, READ_ERROR, RecoverySummary};
use crate::platform::peers::{LocalVault, MediaOptions, files::RecoveryFiles, folder, media};
use anyhow::{Result, ensure};
use peer_rooms::{Device, MAX_SNAPSHOT, RelaySet, Vault};
use serde::Deserialize;
use std::{
    collections::BTreeSet,
    fs,
    io::{Read, Write},
};
use zeroize::Zeroizing;

const START: &[u8; 17] = b"Manga/Recovery/1\0";
const END: &[u8; 8] = b"MangaEnd";
const MAX_SERVERS: usize = 128;
// Leave headroom for counts, length fields, the age header and chunk tags.
const MAX_DATA: u64 = FILE_LIMIT - (2 << 20);
const TOO_LARGE: &str = "A cópia excede o limite de recuperação.";
const CUSTOM_NETWORK: &str =
    "Importe o código do relay original antes de recuperar estes servidores.";

impl RecoverySummary {
    fn new(servers: usize) -> Result<Self> {
        ensure!(
            servers != 0,
            Notice("Não há servidores salvos para copiar.")
        );
        ensure!(servers <= MAX_SERVERS, Notice(TOO_LARGE));
        Ok(Self {
            servers,
            files: 0,
            bytes: 0,
        })
    }

    fn accept(&mut self, length: usize, maximum: usize) -> Result<()> {
        ensure!((1..=maximum).contains(&length), Notice(TOO_LARGE));
        self.bytes += length as u64;
        ensure!(self.bytes <= MAX_DATA, Notice(TOO_LARGE));
        Ok(())
    }

    fn write(&mut self, out: &mut impl Write, data: &[u8], max: usize) -> Result<()> {
        self.accept(data.len(), max)?;
        out.write_all(&u32::try_from(data.len())?.to_le_bytes())?;
        out.write_all(data)?;
        Ok(())
    }

    fn read(&mut self, input: &mut impl Read, max: usize) -> Result<Zeroizing<Vec<u8>>> {
        let length = count(input)?;
        self.accept(length, max)?;
        let mut data = Zeroizing::new(vec![0; length]);
        input.read_exact(&mut data)?;
        Ok(data)
    }
}

fn count(input: &mut impl Read) -> Result<usize> {
    let mut bytes = [0u8; 4];
    input.read_exact(&mut bytes)?;
    Ok(u32::from_le_bytes(bytes) as usize)
}

fn network(vault: &LocalVault, id: Option<&str>) -> Result<RelaySet> {
    Ok(match id {
        None => RelaySet::default(),
        Some(id) => {
            ensure!(!id.is_empty() && id.len() <= 256, "Rede inválida.");
            vault
                .relay(id)
                .map_err(|_| Notice(CUSTOM_NETWORK))?
                .into_relays()
        }
    })
}

/// No other file in the selected folder becomes part of an archive, including
/// a stale shortcut, a diagnostic report or an unrelated file with a similar
/// name. Never report a successful backup if a server cannot be opened.
pub(super) fn write(vault: &LocalVault, out: &mut impl Write) -> Result<RecoverySummary> {
    let _guard = folder::DIRECTORY.read_recursive();
    let root = vault.servers()?;
    ensure!(
        root.try_exists()?,
        Notice("Não há servidores salvos para copiar.")
    );
    folder::ordinary(&root, true)?;
    let mut expected = 0;
    for entry in fs::read_dir(root)? {
        let file = entry?.path();
        if file
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("fp2"))
        {
            folder::ordinary(&file, false)?;
            expected += 1;
            ensure!(expected <= MAX_SERVERS, Notice(TOO_LARGE));
        }
    }
    let (servers, failed) = vault.saved()?;
    ensure!(
        failed == 0 && servers.len() == expected,
        Notice("Há servidores que o cofre não conseguiu abrir. Nenhuma cópia foi criada.")
    );
    let mut summary = RecoverySummary::new(servers.len())?;
    let mut files = RecoveryFiles::read(vault)?;
    out.write_all(START)?;
    out.write_all(&(summary.servers as u32).to_le_bytes())?;
    for server in servers {
        let relays = network(vault, server.network.as_deref())?;
        let device = vault.load(server.server, &relays)?;
        let snapshot = Zeroizing::new(device.snapshot()?);
        summary.write(out, &snapshot, MAX_SNAPSHOT)?;
        let options = Zeroizing::new(serde_json::to_vec(&vault.media_options(server.server)?)?);
        summary.write(out, &options, media::MAX_BYTES as usize)?;
        summary.write(
            out,
            &files.take_index(server.server)?,
            RecoveryFiles::MAX_BYTES,
        )?;
    }
    let objects = files.keys();
    summary.files = objects.len();
    out.write_all(&(objects.len() as u32).to_le_bytes())?;
    for key in objects {
        summary.write(out, &files.get(&key)?, RecoveryFiles::MAX_BYTES)?;
    }
    out.write_all(END)?;
    Ok(summary)
}

fn device(local: &LocalVault, bytes: &[u8]) -> Result<(Device, RelaySet)> {
    #[derive(Deserialize)]
    struct Snapshot {
        summary: Access,
    }
    #[derive(Deserialize)]
    struct Access {
        network: Option<String>,
    }
    // This is only a lookup hint into a local allowlist. RelaySet::restore
    // validates the actual membership, signed catalog and relay binding.
    let hints = serde_json::from_slice::<Snapshot>(bytes)?;
    let relays = network(local, hints.summary.network.as_deref())?;
    let identity = relays.restore(bytes)?;
    let info = identity.summary();
    let mut choices = info.choices;
    choices.metrics = false;
    let profile = info.profile.clone();
    let identity = identity.configure(profile, Default::default(), choices)?;
    Ok((identity, relays))
}

pub(super) fn read(
    local: &LocalVault,
    incoming: &mut LocalVault,
    input: &mut impl Read,
) -> Result<RecoverySummary> {
    let mut start = [0; START.len()];
    input.read_exact(&mut start)?;
    ensure!(start == *START, "Formato desconhecido.");
    let mut summary = RecoverySummary::new(count(input)?)?;
    let mut files = RecoveryFiles::staging(incoming)?;
    let mut servers = BTreeSet::new();
    for _ in 0..summary.servers {
        let (device, relays) = device(local, &summary.read(input, MAX_SNAPSHOT)?)?;
        let info = device.summary();
        ensure!(servers.insert(info.server), "Servidor em duplicidade.");
        let prefs: MediaOptions =
            serde_json::from_slice(&summary.read(input, media::MAX_BYTES as usize)?)?;
        files.put_index(info.server, &summary.read(input, RecoveryFiles::MAX_BYTES)?)?;

        let data = Zeroizing::new(device.snapshot()?);
        incoming
            .store(info, &data)
            .map_err(|_| Notice(READ_ERROR))?;
        drop(data);
        incoming
            .save_media_options(info.server, &prefs)
            .map_err(|_| Notice(READ_ERROR))?;
        let verify = incoming
            .load(info.server, &relays)
            .map_err(|_| Notice(READ_ERROR))?;
        ensure!(
            device.public_key() == verify.public_key()
                && incoming.media_options(info.server)? == prefs,
            Notice(READ_ERROR)
        );
    }
    let keys = files.keys();
    summary.files = count(input)?;
    ensure!(keys.len() == summary.files, "Lista de arquivos incompleta.");
    for key in keys {
        let data = summary.read(input, RecoveryFiles::MAX_BYTES)?;
        files.put(&key, &data)?;
    }

    let mut end = [0; END.len()];
    input.read_exact(&mut end)?;
    // Force authentication of the last chunk. Neither a valid prefix nor
    // extra trailing data can activate a staged identity.
    ensure!(
        end == *END && input.read(&mut [0; 1])? == 0,
        "Final de arquivo inválido."
    );
    files.finish(incoming).map_err(|_| Notice(READ_ERROR))?;
    let (verified, failed) = incoming.saved().map_err(|_| Notice(READ_ERROR))?;
    ensure!(
        failed == 0 && verified.len() == summary.servers,
        Notice(READ_ERROR)
    );
    Ok(summary)
}
