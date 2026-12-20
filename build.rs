fn main() {
    println!("cargo:rerun-if-changed=assets/manga.ico");
    println!("cargo:rerun-if-changed=assets/manga.rc");
    let target = std::env::var("TARGET").unwrap();
    if target.ends_with("apple-darwin") {
        macos(&target);
    }
    if target.ends_with("windows-gnu") {
        let out =
            std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("moxim-res.o");
        let tool = if cfg!(windows) {
            "windres"
        } else {
            "x86_64-w64-mingw32-windres"
        };
        let status = std::process::Command::new(tool)
            .args(["-i", "assets/manga.rc", "-O", "coff", "-o"])
            .arg(&out)
            .status()
            .expect("windres");
        assert!(status.success(), "Could not embed the application icon");
        println!("cargo:rustc-link-arg-bin=moxim={}", out.display());
    } else if target.ends_with("windows-msvc") {
        let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("moxim.res");
        match std::process::Command::new("rc.exe")
            .args(["/nologo", "/fo"])
            .arg(&out)
            .arg("assets/manga.rc")
            .status()
        {
            Ok(status) if status.success() => {
                println!("cargo:rustc-link-arg-bin=moxim={}", out.display())
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => println!(
                "cargo:warning=Use a Visual Studio developer shell to embed the icon with rc.exe"
            ),
            _ => panic!("Could not compile Windows resources"),
        }
    }
}

// The Objective-C bridge is compiled only for native macOS targets.
fn macos(target: &str) {
    use std::{env, path::PathBuf, process::Command};
    let dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let mut archive = Command::new("xcrun");
    archive.args(["ar", "rcs"]).arg(dir.join("libmanga_mac.a"));
    let arch = if target.starts_with("aarch64") {
        "arm64"
    } else {
        "x86_64"
    };
    for name in ["audio", "desktop", "screen"] {
        let src = format!("src/macos/{name}.m");
        let obj = dir.join(format!("{name}.o"));
        println!("cargo:rerun-if-changed={src}");
        let status = Command::new("xcrun")
            .args([
                "clang",
                "-arch",
                arch,
                "-mmacosx-version-min=14.0",
                "-fobjc-arc",
                if cfg!(debug_assertions) {
                    "-DMANGA_QA"
                } else {
                    "-UMANGA_QA"
                },
                "-O2",
                "-c",
                &src,
                "-o",
            ])
            .arg(&obj)
            .status()
            .unwrap();
        assert!(status.success(), "could not compile {src}");
        archive.arg(obj);
    }
    assert!(archive.status().unwrap().success());
    println!("cargo:rustc-link-search=native={}", dir.display());
    println!("cargo:rustc-link-lib=static=manga_mac");
    for framework in [
        "AppKit",
        "CoreGraphics",
        "Carbon",
        "SystemConfiguration",
        "Security",
        "UniformTypeIdentifiers",
        "AVFoundation",
        "CoreAudio",
        "AudioToolbox",
        "CoreMedia",
        "CoreVideo",
        "ScreenCaptureKit",
    ] {
        println!("cargo:rustc-link-lib=framework={framework}");
    }
}
