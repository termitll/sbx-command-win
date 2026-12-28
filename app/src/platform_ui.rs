// SPDX-License-Identifier: MIT OR Apache-2.0

//! Platform helpers for the About & Diagnostics Collector tab (open URL, save dialog, redaction).

use std::path::PathBuf;

pub const APP_REPO_URL: &str = "https://github.com/termitll/sbx-command-win";
pub const APP_THIRD_PARTY_LICENSES_URL: &str =
    "https://github.com/termitll/sbx-command-win/blob/main/THIRD_PARTY_LICENSES.txt";
pub const APP_LICENSE: &str = "MIT OR Apache-2.0";

/// Redact user-specific environment values (`USERPROFILE`, `HOME`, `USERNAME`, `COMPUTERNAME`)
/// so diagnostic reports can be shared safely in GitHub issues.
pub fn redact_sensitive(raw: &str) -> String {
    let mut out = raw.to_string();
    let pairs = [
        ("USERPROFILE", "<USERPROFILE>"),
        ("HOME", "<HOME>"),
        ("COMPUTERNAME", "<HOST>"),
        ("USERDOMAIN", "<DOMAIN>"),
        ("USERNAME", "<USER>"),
    ];
    for (var, placeholder) in pairs {
        if let Ok(val) = std::env::var(var) {
            let trimmed = val.trim();
            if trimmed.len() >= 3 {
                out = replace_case_insensitive(&out, trimmed, placeholder);
            }
        }
    }
    out
}

fn replace_case_insensitive(haystack: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() {
        return haystack.to_string();
    }
    let h_lower = haystack.to_ascii_lowercase();
    let n_lower = needle.to_ascii_lowercase();
    let mut result = String::with_capacity(haystack.len());
    let mut start = 0usize;
    // Byte indices stay aligned only for ASCII; fall back to exact match on non-ASCII inputs.
    if h_lower.len() != haystack.len() || n_lower.len() != needle.len() {
        return haystack.replace(needle, replacement);
    }
    while let Some(rel) = h_lower[start..].find(&n_lower) {
        let abs = start + rel;
        result.push_str(&haystack[start..abs]);
        result.push_str(replacement);
        start = abs + needle.len();
    }
    result.push_str(&haystack[start..]);
    result
}

/// Open the hardcoded GitHub repository URL in the default browser (never invokes a shell).
pub fn open_repo_url() -> Result<(), String> {
    open_allowlisted_url(APP_REPO_URL)
}

/// Strictly allowlist the repository URL or subpaths under `APP_REPO_URL/`,
/// rejecting whitespace and ASCII control characters.
pub fn is_allowlisted_repo_url(url: &str) -> bool {
    if url.bytes().any(|b| b <= 0x20 || b == 0x7f) {
        return false;
    }
    url == APP_REPO_URL
        || url
            .strip_prefix(APP_REPO_URL)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// Open a release/repository URL strictly allowlisted under `APP_REPO_URL`.
pub fn open_allowlisted_url(url: &str) -> Result<(), String> {
    if !is_allowlisted_repo_url(url) {
        return Err("Refusing to open non-repository URL".to_string());
    }
    #[cfg(windows)]
    {
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        use windows_core::PCWSTR;

        let op: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
        let url_w: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
        let res = unsafe {
            ShellExecuteW(
                None,
                PCWSTR(op.as_ptr()),
                PCWSTR(url_w.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        if (res.0 as isize) <= 32 {
            return Err(format!("ShellExecuteW failed (code {})", res.0 as isize));
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        Err(format!("Open manually: {url}"))
    }
}

/// Open a native Save File dialog for exporting the diagnostic report (`*.txt`).
/// Returns `Ok(None)` if the user cancelled.
pub fn pick_save_log_path(title: &str) -> Result<Option<PathBuf>, String> {
    pick_save_path(
        title,
        "sbx-command-win-diagnostics.txt",
        "Text files (*.txt)\0*.txt\0All files (*.*)\0*.*\0\0",
        "txt",
    )
}

/// Open a native Save File dialog for exporting a profile/EQ preset (`*.json`).
pub fn pick_save_json_path(title: &str, default_name: &str) -> Result<Option<PathBuf>, String> {
    pick_save_path(
        title,
        default_name,
        "JSON files (*.json)\0*.json\0All files (*.*)\0*.*\0\0",
        "json",
    )
}

fn pick_save_path(
    title: &str,
    default_name: &str,
    filter_spec: &str,
    def_ext_str: &str,
) -> Result<Option<PathBuf>, String> {
    #[cfg(windows)]
    {
        use windows::Win32::UI::Controls::Dialogs::{
            GetSaveFileNameW, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST,
            OPENFILENAMEW,
        };
        use windows_core::{PCWSTR, PWSTR};

        let mut file_buf = [0u16; 512];
        let def_w: Vec<u16> = default_name.encode_utf16().collect();
        let copy_len = def_w.len().min(file_buf.len() - 1);
        file_buf[..copy_len].copy_from_slice(&def_w[..copy_len]);

        let filter: Vec<u16> = filter_spec.encode_utf16().collect();
        let title_w: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
        let def_ext: Vec<u16> = def_ext_str.encode_utf16().chain(std::iter::once(0)).collect();

        let mut ofn = OPENFILENAMEW {
            lStructSize: core::mem::size_of::<OPENFILENAMEW>() as u32,
            lpstrFilter: PCWSTR(filter.as_ptr()),
            lpstrFile: PWSTR(file_buf.as_mut_ptr()),
            nMaxFile: file_buf.len() as u32,
            lpstrTitle: PCWSTR(title_w.as_ptr()),
            lpstrDefExt: PCWSTR(def_ext.as_ptr()),
            Flags: OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
            ..Default::default()
        };

        if unsafe { GetSaveFileNameW(&mut ofn) }.as_bool() {
            let end = file_buf
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(file_buf.len());
            Ok(Some(PathBuf::from(String::from_utf16_lossy(&file_buf[..end]))))
        } else {
            Ok(None)
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (title, filter_spec, def_ext_str);
        Ok(Some(PathBuf::from(default_name)))
    }
}

/// Open a native Open File dialog for importing a profile/EQ preset (`*.json`).
pub fn pick_open_json_path(title: &str) -> Result<Option<PathBuf>, String> {
    #[cfg(windows)]
    {
        use windows::Win32::UI::Controls::Dialogs::{
            GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
        };
        use windows_core::{PCWSTR, PWSTR};

        let mut file_buf = [0u16; 512];
        let filter: Vec<u16> = "JSON files (*.json)\0*.json\0All files (*.*)\0*.*\0\0"
            .encode_utf16()
            .collect();
        let title_w: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();

        let mut ofn = OPENFILENAMEW {
            lStructSize: core::mem::size_of::<OPENFILENAMEW>() as u32,
            lpstrFilter: PCWSTR(filter.as_ptr()),
            lpstrFile: PWSTR(file_buf.as_mut_ptr()),
            nMaxFile: file_buf.len() as u32,
            lpstrTitle: PCWSTR(title_w.as_ptr()),
            Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
            ..Default::default()
        };

        if unsafe { GetOpenFileNameW(&mut ofn) }.as_bool() {
            let end = file_buf
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(file_buf.len());
            Ok(Some(PathBuf::from(String::from_utf16_lossy(&file_buf[..end]))))
        } else {
            Ok(None)
        }
    }
    #[cfg(not(windows))]
    {
        let _ = title;
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        APP_REPO_URL, APP_THIRD_PARTY_LICENSES_URL, is_allowlisted_repo_url,
        replace_case_insensitive,
    };

    #[test]
    fn redacts_paths_case_insensitively() {
        let s = r"settings: C:\Users\Alice\AppData\Roaming\sbx-command-win\settings.json (c:\users\alice)";
        let got = replace_case_insensitive(s, r"C:\Users\Alice", "<USERPROFILE>");
        assert!(!got.to_ascii_lowercase().contains("alice"));
        assert!(got.contains("<USERPROFILE>\\AppData\\Roaming"));
        assert!(got.contains("(<USERPROFILE>)"));
    }

    #[test]
    fn allowlist_enforces_path_boundary_and_rejects_control_chars() {
        assert!(is_allowlisted_repo_url(APP_REPO_URL));
        assert!(is_allowlisted_repo_url(APP_THIRD_PARTY_LICENSES_URL));
        assert!(is_allowlisted_repo_url(&format!("{APP_REPO_URL}/releases/tag/v0.3.1")));
        assert!(!is_allowlisted_repo_url(&format!("{APP_REPO_URL}-evil/releases")));
        assert!(!is_allowlisted_repo_url(&format!("{APP_REPO_URL}/releases foo")));
        assert!(!is_allowlisted_repo_url(&format!("{APP_REPO_URL}/\nfoo")));
    }
}
