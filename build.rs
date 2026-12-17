fn main() {
    println!("cargo:rerun-if-changed=assets/moxim.ico");
    println!("cargo:rerun-if-changed=assets/moxim.rc");
    let target = std::env::var("TARGET").unwrap();
    if target.ends_with("windows-gnu") {
        let out =
            std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("moxim-res.o");
        let tool = if cfg!(windows) {
            "windres"
        } else {
            "x86_64-w64-mingw32-windres"
        };
        let status = std::process::Command::new(tool)
            .args(["-i", "assets/moxim.rc", "-O", "coff", "-o"])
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
            .arg("assets/moxim.rc")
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
