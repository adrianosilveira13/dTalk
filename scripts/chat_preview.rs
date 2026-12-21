//! Standalone local review launcher. Built with rustc by package_chat_preview.py.
//! Each launch starts fresh. An explicit offline restart can reuse only the
//! current disposable profile until the launcher exits.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::{
    env, fs,
    io::{self, Write},
    path::PathBuf,
    process::{Command, Stdio},
};

const ROOM: &str = env!("MANGA_PREVIEW_ROOM");

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> io::Result<Self> {
        let temp = env::temp_dir().canonicalize()?;
        #[cfg(windows)]
        let builder = fs::DirBuilder::new();
        #[cfg(unix)]
        let builder = {
            use std::os::unix::fs::DirBuilderExt;
            let mut b = fs::DirBuilder::new();
            b.mode(0o700);
            b
        };
        for suffix in 0..128 {
            let path = temp.join(format!("Manga-Test-{}-{suffix}", std::process::id()));
            match builder.create(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::other(
            "Não foi possível criar a pasta temporária.",
        ))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Err(err) = fs::remove_dir_all(&self.0) {
            eprintln!("Pasta de teste pendente de limpeza ({err}).");
        }
    }
}

fn run() -> io::Result<()> {
    let resources = env::current_exe()?.with_file_name("recursos");
    let client = resources.join(if cfg!(windows) {
        "Manga-QA.exe"
    } else {
        "Manga-QA"
    });
    let profile = Scratch::new()?;
    #[cfg(target_os = "macos")]
    let data = profile.0.join("Library/Application Support/MoximStudio-QA");
    #[cfg(not(target_os = "macos"))]
    let data = profile.0.join("MoximStudio-QA");
    let mut reopen = false;
    loop {
        let mut command = Command::new(&client);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
            command.env("LOCALAPPDATA", &profile.0);
        }
        #[cfg(target_os = "linux")]
        for key in [
            "XDG_DATA_HOME",
            "XDG_STATE_HOME",
            "XDG_CONFIG_HOME",
            "XDG_CACHE_HOME",
        ] {
            command.env(key, &profile.0);
        }
        #[cfg(target_os = "macos")]
        command.env("HOME", &profile.0);

        command.current_dir(&resources).args([
            "--qa",
            "--qa-no-route",
            "--qa-state-only",
            "--qa-save-media",
            "--size=1240x875",
        ]);
        if reopen {
            command
                .args(["--qa-keep-language", "--test=p2p-chat-review"])
                .stdin(Stdio::null());
        } else {
            command
                .args(["--qa-lang=pt-BR", "--test=p2p-chat-preview", "--p2p"])
                .stdin(Stdio::piped());
        }
        let mut child = command.spawn()?;
        let sent = if let Some(mut input) = child.stdin.take() {
            input.write_all(ROOM.as_bytes())
        } else {
            Ok(())
        };
        let status = child.wait()?;
        sent?;
        if data.join("qa-timeout").exists() {
            return Err(io::Error::other(
                "Não foi possível iniciar o servidor de teste.",
            ));
        }
        if !status.success() {
            return Err(io::Error::other("A prévia não terminou normalmente."));
        }
        // Only the explicit "reopen offline" action sets this flag. Reuse
        // exactly this temporary profile, with no shell or user-supplied args.
        let flag = data.join("qa-review-request");
        if !flag.is_file() {
            return Ok(());
        }
        fs::remove_file(flag)?;
        reopen = true;
    }
}

fn main() -> io::Result<()> {
    if env::args_os().nth(1).is_some_and(|arg| arg == "--version") {
        println!("Manga {} (prévia local)", env!("MANGA_PREVIEW_VERSION"));
        return Ok(());
    }
    run()
}
