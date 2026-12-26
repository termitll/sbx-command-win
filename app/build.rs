//! Optional zero-dependency PE resource compiler for Windows builds.
//! Embeds `assets/sbx-command-win.ico` and `VERSIONINFO` when `rc.exe` is available.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn find_rc_exe() -> Option<PathBuf> {
    if let Ok(output) = Command::new("where.exe").arg("rc.exe").output()
        && output.status.success()
    {
        let stdout = String::from_utf8_lossy(&output.stdout);
        if let Some(first) = stdout.lines().map(str::trim).find(|l| !l.is_empty()) {
            let p = PathBuf::from(first);
            if p.is_file() {
                return Some(p);
            }
        }
    }

    let kits_bin = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    if let Ok(entries) = fs::read_dir(kits_bin) {
        let mut candidates: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path().join("x64").join("rc.exe"))
            .filter(|p| p.is_file())
            .collect();
        candidates.sort();
        return candidates.pop();
    }
    None
}

fn main() {
    println!("cargo::rerun-if-changed=assets/sbx-command-win.ico");
    println!("cargo::rerun-if-changed=build.rs");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let ico_path = manifest_dir.join("assets").join("sbx-command-win.ico");
    if !ico_path.is_file() {
        println!("cargo::warning=Icon file not found at {}; skipping PE icon.", ico_path.display());
        return;
    }

    let Some(rc_exe) = find_rc_exe() else {
        println!("cargo::warning=rc.exe not found; building without embedded PE icon/VERSIONINFO.");
        return;
    };

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let rc_path = out_dir.join("sbx-command-win.rc");
    let res_path = out_dir.join("sbx-command-win.res");

    let ver = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.1.0".to_string());
    let parts: Vec<u32> = ver
        .split('.')
        .map(|s| s.parse::<u32>().unwrap_or(0))
        .collect();
    let (v0, v1, v2) = (
        parts.first().copied().unwrap_or(0),
        parts.get(1).copied().unwrap_or(1),
        parts.get(2).copied().unwrap_or(0),
    );
    let ico_escaped = ico_path.to_string_lossy().replace('\\', "\\\\");

    let rc_content = format!(
        r#"1 ICON "{ico_escaped}"
1 VERSIONINFO
FILEVERSION {v0},{v1},{v2},0
PRODUCTVERSION {v0},{v1},{v2},0
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904B0"
        BEGIN
            VALUE "FileDescription", "sbx-command-win (Sound Blaster AE-7 Controller)"
            VALUE "FileVersion", "{ver}.0"
            VALUE "InternalName", "sbx-command-win"
            VALUE "OriginalFilename", "sbx-command-win.exe"
            VALUE "ProductName", "sbx-command-win"
            VALUE "ProductVersion", "{ver}.0"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x0409, 1200
    END
END
"#
    );

    if fs::write(&rc_path, rc_content).is_err() {
        println!("cargo::warning=Failed to write generated .rc file.");
        return;
    }

    let status = Command::new(&rc_exe)
        .args(["/nologo", "/fo"])
        .arg(&res_path)
        .arg(&rc_path)
        .status();

    match status {
        Ok(s) if s.success() && res_path.is_file() => {
            println!("cargo::rustc-link-arg-bins={}", res_path.display());
        }
        Ok(s) => {
            println!("cargo::warning=rc.exe exited with {s}; continuing without PE icon.");
        }
        Err(e) => {
            println!("cargo::warning=Failed to launch rc.exe ({e}); continuing without PE icon.");
        }
    }
}
