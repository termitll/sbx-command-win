// SPDX-License-Identifier: MIT OR Apache-2.0

//! Disk loading/saving for user profiles and read-only discovery of Creative AE-7 presets.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::schema::{CreativeEqPreset, CreativeProfile};

/// Upper bound on any single profile, preset, or settings JSON file (1 MiB).
pub const MAX_JSON_BYTES: u64 = 1024 * 1024;
/// Upper bound on JSON files loaded per directory scan.
pub const MAX_FILES_PER_DIR: usize = 256;

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Read a regular, non-symlink JSON file with a strict size limit (protects against FIFO/OOM).
pub fn read_json_bounded(path: &Path) -> io::Result<String> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.file_type().is_file() || meta.file_type().is_symlink() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "path is not a regular file",
        ));
    }
    if meta.len() > MAX_JSON_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "file exceeds maximum allowed JSON size",
        ));
    }
    let file = fs::File::open(path)?;
    let mut buf = Vec::with_capacity(meta.len().min(MAX_JSON_BYTES) as usize);
    file.take(MAX_JSON_BYTES + 1).read_to_end(&mut buf)?;
    if buf.len() as u64 > MAX_JSON_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "file exceeds maximum allowed JSON size",
        ));
    }
    String::from_utf8(buf).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// Atomically write bytes to `path` via a sibling temp file, `sync_all`, and `rename`.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("data.json");
    let tmp = parent.join(format!(".{file_name}.{}.{}.tmp", std::process::id(), seq));

    let write_res = (|| -> io::Result<()> {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)
    })();
    if write_res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    write_res
}

/// App-owned user profiles directory (`%AppData%\sbx-command-win\profiles` or `$XDG_CONFIG_HOME`).
pub fn user_profiles_dir() -> PathBuf {
    user_subdir("profiles")
}

/// App-owned user EQ presets directory (`%AppData%\sbx-command-win\eq-presets` or `$XDG_CONFIG_HOME`).
pub fn user_eq_presets_dir() -> PathBuf {
    user_subdir("eq-presets")
}

fn user_subdir(leaf: &str) -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        return PathBuf::from(appdata).join("sbx-command-win").join(leaf);
    }
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        return PathBuf::from(xdg).join("sbx-command-win").join(leaf);
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home)
            .join(".config")
            .join("sbx-command-win")
            .join(leaf);
    }
    PathBuf::from(leaf)
}

/// Safely validate a profile/preset filename stem (ASCII alphanumeric, `-`, `_`, non-empty, <= 64 chars).
pub fn is_safe_stem(stem: &str) -> bool {
    !stem.is_empty()
        && stem.len() <= 64
        && stem
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        && !matches!(
            stem.to_ascii_uppercase().as_str(),
            "CON"
                | "PRN"
                | "AUX"
                | "NUL"
                | "COM1"
                | "COM2"
                | "COM3"
                | "COM4"
                | "COM5"
                | "COM6"
                | "COM7"
                | "COM8"
                | "COM9"
                | "LPT1"
                | "LPT2"
                | "LPT3"
                | "LPT4"
                | "LPT5"
                | "LPT6"
                | "LPT7"
                | "LPT8"
                | "LPT9"
        )
}

/// Delete a user-owned `<id>.json` file inside `dir`, refusing symlinks or path traversal.
pub fn delete_user_json(dir: &Path, id: &str) -> io::Result<()> {
    if !is_safe_stem(id) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid profile or preset id",
        ));
    }
    let path = dir.join(format!("{id}.json"));
    let meta = fs::symlink_metadata(&path)?;
    if !meta.file_type().is_file() || meta.file_type().is_symlink() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "refusing to delete non-regular file or symlink",
        ));
    }
    fs::remove_file(path)
}

fn creative_product_subdirs(product_hints: &[&str], leaf: &str) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    for hint in product_hints {
        if hint.is_empty() || !hint.chars().all(|c| c.is_ascii_alphanumeric()) {
            continue;
        }
        if let Ok(pd) = std::env::var("ProgramData") {
            let p = PathBuf::from(pd)
                .join("Creative")
                .join("SBCommand")
                .join("Product")
                .join(hint)
                .join(leaf);
            if p.is_dir() && !dirs.contains(&p) {
                dirs.push(p);
            }
        }
        if let Ok(lad) = std::env::var("LOCALAPPDATA") {
            let root = PathBuf::from(lad).join("Creative");
            if let Ok(entries) = fs::read_dir(root) {
                for entry in entries.flatten().take(MAX_FILES_PER_DIR) {
                    let p = entry.path().join("Product").join(hint).join(leaf);
                    if p.is_dir() && !dirs.contains(&p) {
                        dirs.push(p);
                    }
                }
            }
        }
    }
    dirs
}

/// Candidate Creative profile directories for the given product folder hints (read-only).
pub fn creative_product_profile_dirs(product_hints: &[&str]) -> Vec<PathBuf> {
    creative_product_subdirs(product_hints, "Profiles")
}

/// Candidate Creative EQ preset directories for the given product folder hints (read-only).
pub fn creative_product_eq_dirs(product_hints: &[&str]) -> Vec<PathBuf> {
    creative_product_subdirs(product_hints, r"Presets\EQ")
}

/// Candidate Creative AE-7 profile directories (read-only).
pub fn creative_ae7_profile_dirs() -> Vec<PathBuf> {
    creative_product_profile_dirs(&["AE7"])
}

/// Candidate Creative AE-7 EQ preset directories (read-only).
pub fn creative_ae7_eq_dirs() -> Vec<PathBuf> {
    creative_product_eq_dirs(&["AE7"])
}

pub fn load_profile(path: &Path) -> io::Result<CreativeProfile> {
    let raw = read_json_bounded(path)?;
    serde_json::from_str(raw.trim_start_matches('\u{feff}'))
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

pub fn save_profile(path: &Path, profile: &CreativeProfile) -> io::Result<()> {
    let json = serde_json::to_string_pretty(profile)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    atomic_write(path, json.as_bytes())
}

pub fn load_eq_preset(path: &Path) -> io::Result<CreativeEqPreset> {
    let raw = read_json_bounded(path)?;
    serde_json::from_str(raw.trim_start_matches('\u{feff}'))
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

pub fn save_eq_preset(path: &Path, preset: &CreativeEqPreset) -> io::Result<()> {
    let json = serde_json::to_string_pretty(preset)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    atomic_write(path, json.as_bytes())
}

pub fn load_profiles_from_dir(dir: &Path) -> Vec<CreativeProfile> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten().take(MAX_FILES_PER_DIR) {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("json"))
            && let Ok(profile) = load_profile(&path)
        {
            out.push(profile);
        }
    }
    out.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.display_name().cmp(&b.display_name())));
    out
}

pub fn load_eq_presets_from_dir(dir: &Path) -> Vec<CreativeEqPreset> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten().take(MAX_FILES_PER_DIR) {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("json"))
            && let Ok(raw) = read_json_bounded(&path)
            && let Ok(preset) = serde_json::from_str::<CreativeEqPreset>(raw.trim_start_matches('\u{feff}'))
        {
            out.push(preset);
        }
    }
    out.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.display_name().cmp(&b.display_name())));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use sbx_win_core::model::{OutputMode, SbxSettings};

    #[test]
    fn parses_synthetic_profile_schema() {
        let sample = r#"{
            "Version":"1.0.0.0","Type":0,"Id":"SampleProfile","Name":"Sample Profile",
            "DescriptionShort":"","DescriptionLong":"","Product":"SYN",
            "Order":10,"SpeakerMethod":0,
            "Settings":[
                {"Type":0,"Surround":{"Enable":false,"Level":0.42,"Mode":0},"Crystalizer":{"Enable":false,"Level":0.25},"Bass":{"Enable":false,"Level":0.15,"XOver":90.0,"SubWooferGain":false},"SVM":{"Enable":false,"Level":0.55,"Mode":0,"PlusMode":0},"DialogPlus":{"Enable":false,"Level":0.35,"Mode":0},"Scout":{"Enable":false},"SBXMaster":{"Enable":false,"SurroundEnable":true,"CrystalizerEnable":true,"XBassEnable":true,"SVMEnable":true,"DialogPlusEnable":false}},
                {"Type":1,"Surround":{"Enable":false,"Level":0.42,"Mode":0},"Crystalizer":{"Enable":false,"Level":0.25},"Bass":{"Enable":false,"Level":0.15,"XOver":90.0,"SubWooferGain":false},"SVM":{"Enable":false,"Level":0.55,"Mode":0,"PlusMode":0},"DialogPlus":{"Enable":false,"Level":0.35,"Mode":0},"Scout":{"Enable":false},"SBXMaster":{"Enable":true,"SurroundEnable":true,"CrystalizerEnable":true,"XBassEnable":true,"SVMEnable":true,"DialogPlusEnable":false}}
            ]
        }"#;
        let profile: CreativeProfile = serde_json::from_str(sample).unwrap();
        assert_eq!(profile.id, "SampleProfile");
        let hp = profile.to_sbx_settings(OutputMode::Headphones).unwrap();
        assert!(hp.master_enabled);
        assert!((hp.surround_level - 0.42).abs() < 1e-6);
        assert!((hp.crystalizer_level - 0.25).abs() < 1e-6);
        assert!((hp.bass_xover_hz - 90.0).abs() < 1e-6);
        let spk = profile.to_sbx_settings(OutputMode::Speakers).unwrap();
        assert!(!spk.master_enabled);
    }

    #[test]
    fn parses_synthetic_eq_preset_schema() {
        let sample = r#"{
            "Version":"1.0.0.0","Product":"SYN","Id":"SampleEq","Name":"","Type":0,"Order":120,
            "Settings":[
                {"Type":"Speaker","Unit":"dB","PreAmp":0.0,"Bands":[
                    {"Frequency":31,"Value":1},{"Frequency":62,"Value":0},{"Frequency":125,"Value":2},
                    {"Frequency":250,"Value":-1},{"Frequency":500,"Value":0},{"Frequency":1000,"Value":2},
                    {"Frequency":2000,"Value":1},{"Frequency":4000,"Value":0},{"Frequency":8000,"Value":2},
                    {"Frequency":16000,"Value":1}
                ]}
            ]
        }"#;
        let preset: CreativeEqPreset = serde_json::from_str(sample).unwrap();
        let eq = preset.to_eq_state(OutputMode::Speakers).unwrap();
        assert_eq!(eq.preset_name, "Sample Eq");
        assert_eq!(eq.bands_db[2], 2.0);
        assert_eq!(eq.bands_db[3], -1.0);
        assert_eq!(eq.bands_db[9], 1.0);
    }

    #[test]
    fn roundtrip_profile_save_and_load() {
        let dir = std::env::temp_dir().join("sbx_win_profiles_test");
        let path = dir.join("custom.json");
        let profile = CreativeProfile::from_sbx("custom", "Custom", &SbxSettings::default());
        save_profile(&path, &profile).unwrap();
        let loaded = load_profile(&path).unwrap();
        assert_eq!(loaded.id, "custom");
        assert_eq!(loaded.settings.len(), 2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn empty_or_null_profile_names_fall_back_to_pretty_id() {
        let empty = r#"{"Id":"AdventureAndAction","Name":"","Settings":[]}"#;
        let null_name = r#"{"Id":"FPS","Name":null,"Settings":[]}"#;
        let p1: CreativeProfile = serde_json::from_str(empty).unwrap();
        let p2: CreativeProfile = serde_json::from_str(null_name).unwrap();
        assert_eq!(p1.display_name(), "Adventure And Action");
        assert_eq!(p2.display_name(), "FPS");
    }

    #[test]
    fn read_json_bounded_rejects_oversized_file() {
        let dir = std::env::temp_dir().join("sbx_win_profiles_bounded_test");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("huge.json");
        let huge = vec![b' '; (MAX_JSON_BYTES as usize) + 16];
        fs::write(&path, &huge).unwrap();
        assert!(read_json_bounded(&path).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn profile_and_eq_clamps_out_of_range_values() {
        let p: CreativeProfile = serde_json::from_str(
            r#"{"Id":"Bad","Settings":[{"Type":0,"Surround":{"Enable":true,"Level":1e38},"Bass":{"Enable":true,"Level":-5.0,"XOver":-1000.0},"SVM":{"Enable":true,"Level":2.0,"Mode":99999}}]}"#,
        )
        .unwrap();
        let sbx = p.to_sbx_settings(OutputMode::Speakers).unwrap();
        assert_eq!(sbx.surround_level, 1.0);
        assert_eq!(sbx.bass_level, 0.0);
        assert_eq!(sbx.bass_xover_hz, 10.0);
        assert_eq!(sbx.svm_level, 1.0);
        assert_eq!(sbx.svm_mode, 2);

        let eqp: CreativeEqPreset = serde_json::from_str(
            r#"{"Id":"BadEq","Settings":[{"Type":"Speaker","PreAmp":999.0,"Bands":[{"Frequency":31,"Value":-999.0}]}]}"#,
        )
        .unwrap();
        let eq = eqp.to_eq_state(OutputMode::Speakers).unwrap();
        assert_eq!(eq.preamp_db, 12.0);
        assert_eq!(eq.bands_db[0], -24.0);
    }
}
