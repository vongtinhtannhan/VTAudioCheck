use std::{env, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=assets/branding/app.ico");
    println!("cargo:rerun-if-changed=assets/branding/windows.rc");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let kits = PathBuf::from(
        env::var("ProgramFiles(x86)").unwrap_or_else(|_| "C:/Program Files (x86)".into()),
    )
    .join("Windows Kits/10/bin");
    let mut versions: Vec<_> = std::fs::read_dir(kits)
        .expect("Windows SDK required")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .collect();
    versions.sort();
    let rc = versions
        .into_iter()
        .rev()
        .map(|p| p.join("x64/rc.exe"))
        .find(|p| p.is_file())
        .expect("Windows SDK resource compiler required");
    let resource = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("app.res");
    assert!(
        Command::new(rc)
            .args(["/nologo", "/fo"])
            .arg(&resource)
            .arg("assets/branding/windows.rc")
            .status()
            .expect("run rc.exe")
            .success(),
        "compile app icon"
    );
    println!(
        "cargo:rustc-link-arg-bin=vt-audio-check={}",
        resource.display()
    );
}
