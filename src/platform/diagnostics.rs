//! No network client. Files stay encrypted until the user explicitly exports.
use super::{
    peers::LocalVault,
    protection::{
        bounded, create_directory, create_new, directory, open, present, protect, replace,
    },
};
use anyhow::{Context, Result, ensure};
use flate2::{Compression, read::DeflateDecoder, write::DeflateEncoder};
use peer_rooms::metrics::Report;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};

const PURPOSE: &[u8] = b"Fluxo/P2P/metrics/1";
const MAX_FILES: usize = 30;
const MAX_BYTES: u64 = 12 * 1024 * 1024;
const DEFLATE: &[u8] = b"FMR\x02";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Recording {
    build: [u32; 3],
    report: Report,
}

/// Private file metadata for the local picker. Wall-clock times never enter exports.
pub struct SavedReport {
    pub run: String,
    pub modified: SystemTime,
}
fn build() -> [u32; 3] {
    [
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR"),
        env!("CARGO_PKG_VERSION_PATCH"),
    ]
    .map(|v| v.parse().unwrap_or_default())
}
fn valid(run: &str) -> bool {
    run.len() == 17
        && run.starts_with('r')
        && run
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}

impl LocalVault {
    fn report_file(&self, run: &str) -> Result<PathBuf> {
        ensure!(valid(run), "Identificador de relatório inválido.");
        let folder = self.0.join("Metricas");
        if present(&folder)? {
            directory(&folder, false)?;
        }
        Ok(folder.join(format!("{run}.fmr")))
    }
    fn reports(&self) -> Result<Vec<(SystemTime, PathBuf)>> {
        let dir = self.0.join("Metricas");
        if !present(&dir)? {
            return Ok(vec![]);
        }
        directory(&dir, false)?;
        let mut found = Vec::new();
        for entry in fs::read_dir(dir)?.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|s| s == "fmr")
                && path.file_stem().and_then(|s| s.to_str()).is_some_and(valid)
                && entry.file_type()?.is_file()
            {
                found.push((entry.metadata()?.modified()?, path));
            }
        }
        found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        Ok(found)
    }
    fn retained(&self) -> Result<Vec<(SystemTime, PathBuf)>> {
        let mut retained = Vec::new();
        for (i, (time, path)) in self.reports()?.into_iter().enumerate() {
            if i >= MAX_FILES || time.elapsed().is_ok_and(|d| d.as_secs() > 30 * 86400) {
                if let Err(e) = fs::remove_file(path)
                    && e.kind() != std::io::ErrorKind::NotFound
                {
                    return Err(e.into());
                }
            } else {
                retained.push((time, path));
            }
        }
        Ok(retained)
    }
    pub fn saved_reports(&self) -> Result<Vec<SavedReport>> {
        Ok(self
            .retained()?
            .into_iter()
            .filter_map(|(modified, path)| {
                Some(SavedReport {
                    run: path.file_stem()?.to_str()?.to_owned(),
                    modified,
                })
            })
            .collect())
    }
    pub(super) fn persist_report(&self, report: &Report) -> Result<()> {
        let path = self.report_file(&report.run)?;
        let initial = !path.exists();
        #[derive(Serialize)]
        struct Payload<'a> {
            build: [u32; 3],
            report: &'a Report,
        }
        let raw = serde_json::to_vec(&Payload {
            build: build(),
            report,
        })?;
        ensure!(raw.len() as u64 <= MAX_BYTES, "Relatório grande demais.");
        let mut encoded = DeflateEncoder::new(DEFLATE.to_vec(), Compression::fast());
        encoded.write_all(&raw)?;
        replace(&path, &protect(&encoded.finish()?, PURPOSE)?)?;
        if initial {
            self.retained()?;
        }
        Ok(())
    }
    pub(super) fn discard(&self, run: &str) -> Result<()> {
        let file = self.report_file(run)?;
        if file.exists() {
            fs::remove_file(file)?;
        }
        Ok(())
    }
    pub fn erase_reports(&self) -> Result<()> {
        for (_, path) in self.reports()? {
            fs::remove_file(path)?;
        }
        Ok(())
    }
    fn load_report(file: &Path) -> Result<Recording> {
        let payload = open(&bounded(file, MAX_BYTES + 65536)?, PURPOSE)?;
        // Authenticate first. Retain support for the initial uncompressed snapshots.
        let rec: Recording = if let Some(stream) = payload.strip_prefix(DEFLATE) {
            let mut decompressed = Vec::new();
            DeflateDecoder::new(stream)
                .take(MAX_BYTES + 1)
                .read_to_end(&mut decompressed)?;
            ensure!(
                decompressed.len() as u64 <= MAX_BYTES,
                "Relatório grande demais."
            );
            super::protection::decode_record(&decompressed, "Formato de relatório inválido.")?
        } else {
            super::protection::decode_record(&payload, "Formato de relatório inválido.")?
        };
        ensure!(
            valid(&rec.report.run)
                && file.file_stem().and_then(|v| v.to_str()) == Some(&rec.report.run)
                && rec.report.schema == 1
                && rec.report.draft == 1
                && (1..=8640).contains(&rec.report.samples.len()),
            "Formato de relatório inválido."
        );
        Ok(rec)
    }
    /// Rebuild every row from typed numeric fields. No arbitrary file from
    /// the app data folder is ever copied into a diagnostics export.
    pub fn export(&self, only_run: Option<&str>) -> Result<(PathBuf, usize)> {
        let mut files = self.retained()?;
        if let Some(run) = only_run {
            let wanted = self.report_file(run)?;
            files.retain(|(_, path)| *path == wanted);
        }
        ensure!(
            !files.is_empty(),
            "Nenhuma sessão salva ainda. Aguarde a primeira amostra."
        );
        let parent = self.0.join("Exportacoes");
        directory(&parent, true)?;
        let dir = parent.join(format!(
            "Manga-{}-{:08x}",
            moxim::core::now(),
            moxim::core::random_id() as u32
        ));
        create_directory(&dir, false)?;
        let json = dir.join("metricas.json");
        let csv = dir.join("metricas.csv");
        let export = (|| -> Result<()> {
            let mut j = std::io::BufWriter::new(create_new(&json)?);
            let mut c = std::io::BufWriter::new(create_new(&csv)?);
            j.write_all(b"[")?;
            for (i, (_, path)) in files.iter().enumerate() {
                let mut record = Self::load_report(path)?;
                // Keep JSON and CSV rows joinable without carrying a stable
                // local recording identifier into a second export.
                record.report.run = (i + 1).to_string();
                let [a, b, d] = record.build;
                if i > 0 {
                    j.write_all(b",")?;
                }
                serde_json::to_writer(&mut j, &record)?;
                for (row, line) in record.report.csv().lines().enumerate() {
                    if row > 0 {
                        write!(c, "{a}.{b}.{d},{line}\r\n")?;
                    } else if i == 0 {
                        write!(c, "build,{line}\r\n")?;
                    }
                }
            }
            j.write_all(b"]\n")?;
            j.flush()?;
            c.flush()?;
            Ok(())
        })();
        if export.is_err() {
            let _ = fs::remove_file(&json);
            let _ = fs::remove_file(&csv);
            let _ = fs::remove_dir(&dir);
        }
        export.map_err(|_| anyhow::anyhow!("Falha na exportação das métricas."))?;
        Ok((dir, files.len()))
    }
}

type ExportResult = Result<(PathBuf, usize)>;

/// Keep just one export per window. Closing the dialog does not detach a
/// half-written plaintext export or switch it to a newly selected scope.
#[derive(Default)]
pub struct ReportExport(Option<std::thread::JoinHandle<ExportResult>>);

impl ReportExport {
    pub fn busy(&self) -> bool {
        self.0.is_some()
    }
    pub fn start(&mut self, vault: LocalVault, only: Option<String>) -> Result<()> {
        ensure!(!self.busy(), "Uma exportação já está em andamento.");
        self.0 = Some(
            std::thread::Builder::new()
                .name("moxim-exportacao".into())
                .spawn(move || vault.export(only.as_deref()))
                .context("Não foi possível iniciar a exportação.")?,
        );
        Ok(())
    }
    pub fn poll(&mut self) -> Option<ExportResult> {
        if !self.0.as_ref()?.is_finished() {
            return None;
        }
        self.finish()
    }
    fn finish(&mut self) -> Option<ExportResult> {
        Some(
            self.0
                .take()?
                .join()
                .unwrap_or_else(|_| Err(anyhow::anyhow!("A exportação foi interrompida."))),
        )
    }
}

impl Drop for ReportExport {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use peer_rooms::{Policy, metrics::Sample};
    #[test]
    fn a_pending_write_never_resurrects_a_discarded_or_older_recording() -> Result<()> {
        use peer_rooms::Vault;
        let tmp = std::env::temp_dir().join(format!("moxim-writes-{}", moxim::core::random_id()));
        fs::create_dir(&tmp)?;
        let v = LocalVault(tmp.clone());
        let mut writer = v.clone().session(None, Default::default());
        let mut report = Report {
            run: "r0000000000000001".into(),
            schema: 1,
            draft: 1,
            policy: Policy::Community,
            samples: vec![Sample::default(); 240],
        };
        let file = v.report_file(&report.run)?;
        writer.checkpoint(&report)?;
        report.samples.push(Sample {
            elapsed_ms: 10_000,
            ..Default::default()
        });
        writer.record(&report)?;
        assert_eq!(LocalVault::load_report(&file)?.report.samples.len(), 241);
        writer.checkpoint(&report)?;
        writer.discard_recording(&report.run)?;
        drop(writer);
        assert!(!file.exists());
        assert_eq!(v.saved_reports()?.len(), 0);
        fs::remove_dir_all(tmp)?;
        Ok(())
    }

    #[test]
    fn long_recordings_are_bounded_and_readable_after_an_upgrade() -> Result<()> {
        let tmp = std::env::temp_dir().join(format!("moxim-long-{}", moxim::core::random_id()));
        fs::create_dir(&tmp)?;
        let v = LocalVault(tmp.clone());
        let report = Report {
            run: "r0000000000000000".into(),
            schema: 1,
            draft: 1,
            policy: Policy::Hybrid,
            samples: (1..=8640)
                .map(|i| {
                    let mut row = Sample {
                        elapsed_ms: i * 10_000,
                        ..Default::default()
                    };
                    row.gauges.voice = 5;
                    row.gauges.peers = 4;
                    row.gauges.direct = 4;
                    row.gauges.fps_in = 60;
                    row.gauges.cpu_permille = 80 + (i % 71) as u32;
                    row.rtt_p95_ms = Some((i % 315 + 10) as u32);
                    row.totals.voice_in = i * 3000;
                    row.totals.video_received = i * 600;
                    row.totals.down_bytes = i * 11_388_792;
                    row
                })
                .collect(),
        };
        let file = v.report_file(&report.run)?;
        v.persist_report(&report)?;
        let n = fs::metadata(&file)?.len();
        let raw = serde_json::to_vec(&Recording {
            build: build(),
            report,
        })?;
        println!(
            "8640 samples · JSON {} bytes · encrypted file {} bytes",
            raw.len(),
            n
        );
        assert!(n * 5 < raw.len() as u64);
        assert_eq!(serde_json::to_vec(&LocalVault::load_report(&file)?)?, raw);
        replace(&file, &protect(&raw, PURPOSE)?)?;
        assert_eq!(serde_json::to_vec(&LocalVault::load_report(&file)?)?, raw);
        fs::remove_dir_all(tmp)?;
        Ok(())
    }

    #[test]
    fn background_export_freezes_scope_and_finishes_on_close() -> Result<()> {
        let tmp = std::env::temp_dir().join(format!("moxim-job-{}", moxim::core::random_id()));
        fs::create_dir(&tmp)?;
        let v = LocalVault(tmp.clone());
        let mut worker = ReportExport::default();
        for i in 0..2 {
            v.persist_report(&Report {
                run: format!("r{i:016}"),
                schema: 1,
                draft: 1,
                policy: Policy::Hybrid,
                samples: vec![Sample::default(); 50],
            })?;
        }
        let current = "r0000000000000001";
        worker.start(v.clone(), Some(current.into()))?;
        assert!(worker.busy() && worker.start(v.clone(), None).is_err());
        let start = std::time::Instant::now();
        let (output, count) = loop {
            if let Some(result) = worker.poll() {
                break result?;
            }
            ensure!(start.elapsed().as_secs() < 5);
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        assert!(!worker.busy() && count == 1);
        let json: Vec<Recording> =
            serde_json::from_slice(&fs::read(output.join("metricas.json"))?)?;
        assert_eq!(json[0].report.run, "1");
        assert!(!fs::read_to_string(output.join("metricas.csv"))?.contains(current));
        worker.start(v.clone(), Some("r0000000000000002".into()))?;
        assert!(worker.finish().unwrap().is_err());
        worker.start(v, None)?;
        drop(worker);
        let mut files = Vec::new();
        for folder in fs::read_dir(tmp.join("Exportacoes"))? {
            let dir = folder?.path();
            let rows: Vec<Recording> =
                serde_json::from_slice(&fs::read(dir.join("metricas.json"))?)?;
            let csv = fs::read_to_string(dir.join("metricas.csv"))?;
            assert_eq!(csv.lines().count(), 50 * rows.len() + 1);
            files.push(rows.len());
        }
        files.sort_unstable();
        assert_eq!(files, vec![1, 2]);
        fs::remove_dir_all(tmp)?;
        Ok(())
    }

    #[test]
    fn malformed_reports_do_not_leak_fields_or_publish_partial_exports() -> Result<()> {
        let tmp =
            std::env::temp_dir().join(format!("metrics-malformed-{}", moxim::core::random_id()));
        let vault = LocalVault(tmp.clone());
        let path = vault.report_file("r0000000000000001")?;
        let injected = br#"{"private-device-name":"secret.example","run":"r0000000000000001"}"#;
        replace(&path, &protect(injected, PURPOSE)?)?;
        let read_error = LocalVault::load_report(&path).err().unwrap();
        assert_eq!(format!("{read_error:#}"), "Formato de relatório inválido.");
        let mut compressed = DeflateEncoder::new(DEFLATE.to_vec(), Compression::fast());
        compressed.write_all(injected)?;
        replace(&path, &protect(&compressed.finish()?, PURPOSE)?)?;
        let read_error = LocalVault::load_report(&path).err().unwrap();
        assert_eq!(format!("{read_error:#}"), "Formato de relatório inválido.");
        let error = vault.export(None).unwrap_err();
        let chain = format!("{error:#}");
        assert!(!chain.contains("private-device-name") && !chain.contains("secret.example"));
        assert!(!chain.contains("r0000000000000001"));
        assert_eq!(fs::read_dir(tmp.join("Exportacoes"))?.count(), 0);
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            fs::rename(tmp.join("Metricas"), tmp.join("Saved"))?;
            std::os::unix::fs::symlink(tmp.join("Saved"), tmp.join("Metricas"))?;
            assert!(vault.erase_reports().is_err());
            assert!(path.is_file());
        }
        fs::remove_dir_all(tmp)?;
        Ok(())
    }

    #[test]
    fn diagnostics_stay_private_until_export_and_can_be_erased() -> Result<()> {
        let tmp = std::env::temp_dir().join(format!("moxim-qa-{}", moxim::core::random_id()));
        fs::create_dir(&tmp)?;
        let v = LocalVault(tmp.clone());
        assert!(v.report_file("../../sensitive").is_err());
        assert!(v.export(None).is_err());
        for i in 0..2 {
            let report = Report {
                run: format!("r{i:016}"),
                schema: 1,
                draft: 1,
                policy: Policy::Hybrid,
                samples: vec![Sample::default()],
            };
            v.persist_report(&report)?;
            assert!(!fs::read(v.report_file(&report.run)?)?.starts_with(b"{"));
        }
        let entries = v.saved_reports()?;
        assert_eq!(entries.len(), 2);
        assert!(entries[0].modified >= entries[1].modified);
        assert!(entries.iter().any(|entry| entry.run == "r0000000000000000"));
        let (path, count) = v.export(None)?;
        assert_eq!(count, 2);
        let records: Vec<Recording> =
            serde_json::from_slice(&fs::read(path.join("metricas.json"))?)?;
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].report.run, "1");
        assert_eq!(records[1].report.run, "2");
        let csv = fs::read_to_string(path.join("metricas.csv"))?;
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            use std::os::unix::fs::PermissionsExt;
            for entry in [
                path.clone(),
                path.join("metricas.csv"),
                path.join("metricas.json"),
            ] {
                assert_eq!(fs::metadata(entry)?.permissions().mode() & 0o077, 0);
            }
        }
        assert_eq!(csv.lines().count(), 3);
        assert!(!csv.contains("server"));
        let id = "r0000000000000001";
        let (single, count) = v.export(Some(id))?;
        assert_eq!(count, 1);
        let rows: Vec<Recording> =
            serde_json::from_slice(&fs::read(single.join("metricas.json"))?)?;
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].report.run, "1");
        let csv = fs::read_to_string(single.join("metricas.csv"))?;
        assert!(!csv.contains(id));
        assert!(!fs::read_to_string(single.join("metricas.json"))?.contains(id));
        assert!(!csv.contains("r0000000000000000"));
        assert!(v.export(Some("r0000000000000002")).is_err());
        // A replacement with another valid session cannot change the scope.
        fs::copy(v.report_file("r0000000000000000")?, v.report_file(id)?)?;
        assert!(v.export(Some(id)).is_err());
        v.discard("r0000000000000000")?;
        assert_eq!(v.saved_reports()?.len(), 1);
        v.erase_reports()?;
        assert_eq!(v.saved_reports()?.len(), 0);
        assert!(path.join("metricas.json").exists());
        fs::remove_dir_all(tmp)?;
        Ok(())
    }
}
