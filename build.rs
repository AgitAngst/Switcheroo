//! Ресурс значка exe (Windows): компилятор ресурсов из Windows Kits собирает
//! `assets/icon/app.ico` в `.res`, линкер встраивает его в exe. Без Windows или
//! без rc.exe сборка продолжается без значка ресурса (предупреждение cargo).

use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=assets/icon/app.ico");
    println!("cargo:rerun-if-changed=build.rs");
    let target = std::env::var("TARGET").unwrap_or_default();
    if !target.contains("windows") {
        return;
    }
    let Some(rc) = find_rc() else {
        println!("cargo:warning=rc.exe not found; exe keeps the default icon");
        return;
    };
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let ico = manifest.join("assets").join("icon").join("app.ico");
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap_or_default());
    let rc_path = out_dir.join("icon.rc");
    let res_path = out_dir.join("icon.res");
    // rc.exe в quoted-строке съедает обратные слэши как escape — только прямые слэши.
    let ico_forward = ico.display().to_string().replace('\\', "/");
    std::fs::write(&rc_path, format!("1 ICON \"{ico_forward}\"\n")).expect("write icon.rc");
    let status = std::process::Command::new(&rc)
        .args([
            "/nologo",
            "/fo",
            &res_path.to_string_lossy(),
            &rc_path.to_string_lossy(),
        ])
        .status()
        .expect("run rc.exe");
    assert!(status.success(), "rc.exe failed to compile icon resource");
    println!("cargo:rustc-link-arg-bins={}", res_path.display());
}

/// Сначала `$RC`, затем старшая версия Windows Kits (`<PF>\Windows Kits\10\bin\*\x64\rc.exe`).
fn find_rc() -> Option<PathBuf> {
    if let Ok(rc) = std::env::var("RC") {
        let path = PathBuf::from(&rc);
        if path.exists() {
            return Some(path);
        }
    }
    for root_name in ["ProgramFiles(x86)", "ProgramFiles"] {
        let Ok(base) = std::env::var(root_name) else {
            continue;
        };
        let kits_bin = Path::new(&base).join("Windows Kits").join("10").join("bin");
        let Ok(entries) = std::fs::read_dir(&kits_bin) else {
            continue;
        };
        let mut versions: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.join("x64").join("rc.exe").exists())
            .collect();
        versions.sort();
        if let Some(newest) = versions.pop() {
            return Some(newest.join("x64").join("rc.exe"));
        }
    }
    None
}
