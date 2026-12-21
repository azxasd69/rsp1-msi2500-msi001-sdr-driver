//! Сборка Windows-ресурса с иконкой приложения (RT_GROUP_ICON, ID 1).
//! Ищет rc.exe из Windows SDK, затем windres (MinGW/LLVM). Результат (.res)
//! передаётся линкеру MSVC через `cargo:rustc-link-arg-bin`.

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let assets = manifest.join("assets");
    let rc_src = assets.join("icon.rc");
    let ico = assets.join("icon.ico");
    println!("cargo:rerun-if-changed={}", rc_src.display());
    println!("cargo:rerun-if-changed={}", ico.display());

    let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let res = out.join("icon.res");

    let built = matches!(try_rc(&assets, &res), Some(true))
        || matches!(try_windres(&assets, &res), Some(true));
    if !built {
        panic!(
            "не удалось собрать ресурс иконки: нужен rc.exe из Windows SDK \
             (Windows Kits/bin/.../x64/rc.exe) или windres из MinGW/LLVM"
        );
    }

    println!(
        "cargo:rustc-link-arg-bin=rsp-service-panel={}",
        res.display()
    );
}

fn try_rc(assets: &Path, res: &Path) -> Option<bool> {
    let rc = find_rc()?;
    let ok = Command::new(&rc)
        .current_dir(assets)
        .arg("/fo")
        .arg(res)
        .arg("icon.rc")
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    Some(ok)
}

fn try_windres(assets: &Path, res: &Path) -> Option<bool> {
    let wr = find_in_path("windres")?;
    let ok = Command::new(&wr)
        .current_dir(assets)
        .args(["-i", "icon.rc", "-o"])
        .arg(res)
        .args(["-O", "res"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    Some(ok)
}

fn find_rc() -> Option<PathBuf> {
    const KITS: [&str; 2] = [
        r"C:\Program Files (x86)\Windows Kits\10\bin",
        r"C:\Program Files\Windows Kits\10\bin",
    ];
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("x86") => "x86",
        Ok("aarch64") => "arm64",
        _ => "x64",
    };
    for kit in KITS {
        let bin = Path::new(kit);
        let Ok(entries) = std::fs::read_dir(bin) else {
            continue;
        };
        let mut versions: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        versions.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
        for dir in versions {
            let rc = dir.join(arch).join("rc.exe");
            if rc.is_file() {
                return Some(rc);
            }
        }
    }
    find_in_path("rc.exe")
}

fn find_in_path(name: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    for dir in env::split_paths(&path) {
        let cand = dir.join(name);
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}
