//! The packager emits only ordinary USTAR files. Reject every other kind of
//! entry (including PAX overrides) and never apply archive metadata to disk.
use anyhow::{Context, Result, ensure};
use flate2::bufread::GzDecoder;
use std::{
    collections::HashSet,
    fs::{DirBuilder, File, OpenOptions},
    io::{self, BufRead, BufReader, Read},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::Path,
};

const BLOCK: usize = 512;
const MAX_FILES: usize = 256;
const MAX_EXPANDED: u64 = 384 * 1024 * 1024;

// A partial installation must not displace a working version. New manuals
// and third-party notices may be added without updating the old client.
pub(super) const REQUIRED: &[&str] = &[
    "LEIA-ME.txt",
    "Manga",
    "Manga.png",
    "dfn3_ll.nnef.tar",
    "docs/local-privacy.md",
    "docs/network-privacy.md",
    "docs/pt-BR/linux.md",
    "docs/pt-BR/metricas.md",
    "docs/quickstart.txt",
    "instalar.sh",
    "licencas/DeepFilterNet3.txt",
    "licencas/DroidSansFallback.txt",
    "licencas/Manrope.txt",
    "licencas/NOTICE.md",
    "licencas/Phosphor.txt",
    "licencas/Protocolo.txt",
    "licencas/Rust/COPYRIGHT-library.html",
    "licencas/Rust/licenses/Apache-2.0.txt",
    "licencas/Rust/licenses/BSD-2-Clause.txt",
    "licencas/Rust/licenses/CC-BY-SA-4.0.txt",
    "licencas/Rust/licenses/GCC-exception-3.1.txt",
    "licencas/Rust/licenses/GPL-2.0-only.txt",
    "licencas/Rust/licenses/GPL-3.0-or-later.txt",
    "licencas/Rust/licenses/ISC.txt",
    "licencas/Rust/licenses/LLVM-exception.txt",
    "licencas/Rust/licenses/MIT.txt",
    "licencas/Rust/licenses/NCSA.txt",
    "licencas/Rust/licenses/OFL-1.1.txt",
    "licencas/Rust/licenses/Unicode-3.0.txt",
    "licencas/SpaceGrotesk.txt",
    "licencas/dTalk-MIT.txt",
    "licencas/dependencias.txt",
    "licencas/egui-phosphor.txt",
];

fn octal(field: &[u8]) -> Result<u64> {
    let digits = field.strip_suffix(&[0]).context("Bad USTAR field")?;
    ensure!(
        digits.iter().all(|b| matches!(b, b'0'..=b'7')),
        "Bad USTAR number"
    );
    Ok(u64::from_str_radix(std::str::from_utf8(digits)?, 8)?)
}

fn text(field: &[u8]) -> Result<&str> {
    let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    ensure!(field[end..].iter().all(|&b| b == 0), "Ambiguous USTAR name");
    Ok(std::str::from_utf8(&field[..end])?)
}

fn entry(header: &[u8; BLOCK], root: &str) -> Result<(String, u64)> {
    let sum = header
        .iter()
        .enumerate()
        .map(|(i, &byte)| u64::from(if (148..156).contains(&i) { b' ' } else { byte }))
        .sum::<u64>();
    ensure!(
        header[155] == b' '
            && sum == octal(&header[148..155])?
            && header[156] == b'0'
            && &header[257..265] == b"ustar\x0000"
            && header[157..257].iter().all(|&b| b == 0)
            && header[265..345].iter().all(|&b| b == 0)
            && header[500..].iter().all(|&b| b == 0)
            && octal(&header[108..116])? == 0
            && octal(&header[116..124])? == 0,
        "Unsupported Linux archive entry"
    );
    octal(&header[136..148])?; // Normalized integer timestamp, never applied.
    let prefix = text(&header[345..500])?;
    let name = text(&header[..100])?;
    let path = if prefix.is_empty() {
        name.to_owned()
    } else {
        format!("{prefix}/{name}")
    };
    let relative = path
        .strip_prefix(root)
        .context("Wrong Linux package root")?;
    ensure!(
        relative.split('/').count() <= 8
            && relative.split('/').all(|s| !matches!(s, "" | "." | ".."))
            && !relative.contains('\\')
            && !relative.contains(char::is_control)
            && (REQUIRED.contains(&relative)
                || relative.starts_with("docs/")
                || relative.starts_with("licencas/")),
        "Unexpected Linux package path"
    );
    let executable = matches!(relative, "Manga" | "instalar.sh");
    let limit = match relative {
        "Manga" => 192 * 1024 * 1024,
        "dfn3_ll.nnef.tar" => 128 * 1024 * 1024,
        "instalar.sh" => 256 * 1024,
        _ => 16 * 1024 * 1024,
    };
    let size = octal(&header[124..136])?;
    ensure!(
        (1..=limit).contains(&size)
            && octal(&header[100..108])? == if executable { 0o755 } else { 0o644 },
        "Invalid Linux package member"
    );
    Ok((relative.to_owned(), size))
}

/// Output must be a fresh private directory. Only generated directories and
/// create-new regular files can ever be present in it during extraction.
pub(super) fn extract(input: impl Read, version: &str, output: &Path) -> Result<()> {
    let mut tar = GzDecoder::new(BufReader::new(input));
    let root = format!("Manga-Linux-{version}-x86_64/");
    let mut seen = HashSet::new();
    let mut directories = HashSet::new();
    let mut expanded = 0u64;
    loop {
        let mut block = [0; BLOCK];
        tar.read_exact(&mut block)?;
        if block == [0; BLOCK] {
            break;
        }
        let (name, size) = entry(&block, &root)?;
        expanded += size;
        ensure!(
            expanded <= MAX_EXPANDED && seen.len() < MAX_FILES && seen.insert(name.clone()),
            "Duplicate or excessive Linux package contents"
        );
        let mut data = tar.by_ref().take(size);
        if name == "instalar.sh" {
            // The user installer itself is neither executed nor installed.
            let mut script = String::new();
            data.read_to_string(&mut script)?;
            let declaration = format!("version='{version}'");
            ensure!(
                script.starts_with("#!/usr/bin/env bash\n")
                    && script
                        .lines()
                        .filter(|s| s.starts_with("version="))
                        .eq([declaration.as_str()]),
                "Unexpected Linux installer"
            );
        } else {
            let path = output.join(&name);
            let mut parent = output.to_owned();
            for segment in name.split('/').take(name.matches('/').count()) {
                parent.push(segment);
                if directories.insert(parent.clone()) {
                    DirBuilder::new().mode(0o700).create(&parent)?;
                }
            }
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(if name == "Manga" { 0o700 } else { 0o600 })
                .open(&path)?;
            io::copy(&mut data, &mut file)?;
            file.sync_all()?;
        }
        ensure!(data.limit() == 0, "Truncated Linux package member");
        let padding = (BLOCK - size as usize % BLOCK) % BLOCK;
        tar.read_exact(&mut block[..padding])?;
        ensure!(
            block[..padding].iter().all(|&b| b == 0),
            "Invalid USTAR padding"
        );
    }
    // Require the second EOF block and the gzip CRC. No concatenated gzip
    // streams, trailing bytes or unbounded zero padding after the tar.
    let mut tail = Vec::new();
    tar.by_ref()
        .take(20 * BLOCK as u64 + 1)
        .read_to_end(&mut tail)?;
    ensure!(
        (BLOCK..=20 * BLOCK).contains(&tail.len())
            && tail.len().is_multiple_of(BLOCK)
            && tail.iter().all(|&b| b == 0)
            && tar.into_inner().fill_buf()?.is_empty(),
        "Invalid Linux package end"
    );
    ensure!(
        REQUIRED.iter().all(|&name| seen.contains(name)),
        "Incomplete Linux package"
    );
    let mut elf = [0; 20];
    File::open(output.join("Manga"))?.read_exact(&mut elf)?;
    ensure!(
        elf.starts_with(b"\x7fELF\x02\x01\x01") && matches!(&elf[16..20], [2 | 3, 0, 0x3e, 0]),
        "Expected x86-64 Linux executable"
    );
    Ok(())
}
