// SPDX-License-Identifier: MIT OR Apache-2.0

//! Manual (user-triggered) GitHub release update check using native Windows `WinHTTP`.
//! Performs zero background network requests and sends zero telemetry.

#[cfg(windows)]
use serde::Deserialize;

#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone)]
pub enum UpdateCheckResult {
    UpToDate(String),
    UpdateAvailable { latest: String, url: String },
    Failed(String),
}

#[cfg(windows)]
#[derive(Deserialize)]
struct GhLatestRelease {
    tag_name: String,
}

/// Validate a release tag strictly (`vX.Y.Z` or `vX.Y.Z-prerelease`, safe ASCII characters only).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn is_valid_release_tag(tag: &str) -> bool {
    let body = tag.trim().strip_prefix(['v', 'V']).unwrap_or(tag.trim());
    let Some((core, pre)) = body
        .split_once('-')
        .map_or(Some((body, None)), |(c, p)| Some((c, Some(p))))
    else {
        return false;
    };
    let mut parts = core.split('.');
    let valid_core = parts
        .clone()
        .count()
        == 3
        && parts.all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    if !valid_core {
        return false;
    }
    match pre {
        None => true,
        Some(p) => {
            !p.is_empty()
                && p.len() <= 32
                && p.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        }
    }
}

/// Compare two `vX.Y.Z(-pre)` strings. Returns `true` if `latest > current`.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn is_newer_semver(current: &str, latest: &str) -> bool {
    let parse = |s: &str| -> Option<((u64, u64, u64), Option<String>)> {
        let core = s.trim().trim_start_matches(['v', 'V']);
        let (nums, pre) = match core.split_once(['-', '+']) {
            Some((n, rest)) => {
                let pre_part = if core[n.len()..].starts_with('-') {
                    Some(rest.split('+').next().unwrap_or("").to_string())
                } else {
                    None
                };
                (n, pre_part)
            }
            None => (core, None),
        };
        let mut it = nums.split('.');
        let major = it.next()?.parse().ok()?;
        let minor = it.next().unwrap_or("0").parse().ok()?;
        let patch = it.next().unwrap_or("0").parse().ok()?;
        Some(((major, minor, patch), pre))
    };
    match (parse(current), parse(latest)) {
        (Some((c_num, c_pre)), Some((l_num, l_pre))) => {
            if l_num != c_num {
                return l_num > c_num;
            }
            match (c_pre, l_pre) {
                (Some(_), None) => true,
                (None, Some(_)) => false,
                (Some(cp), Some(lp)) => lp > cp,
                (None, None) => false,
            }
        }
        _ => false,
    }
}

/// Fetch the latest GitHub release tag (call from a background thread on user click only).
pub fn check_latest_release(current_version: &str) -> UpdateCheckResult {
    #[cfg(windows)]
    {
        match fetch_github_latest_json() {
            Ok(body) => {
                let parsed: GhLatestRelease = match serde_json::from_str(&body) {
                    Ok(v) => v,
                    Err(e) => return UpdateCheckResult::Failed(format!("Invalid response: {e}")),
                };
                let tag = parsed.tag_name.trim();
                if !is_valid_release_tag(tag) {
                    return UpdateCheckResult::Failed("Invalid release tag format".to_string());
                }
                // Build release URL locally instead of trusting `html_url` from the API JSON.
                let url = format!("{}/releases/tag/{tag}", crate::platform_ui::APP_REPO_URL);
                if is_newer_semver(current_version, tag) {
                    UpdateCheckResult::UpdateAvailable {
                        latest: tag.to_string(),
                        url,
                    }
                } else {
                    UpdateCheckResult::UpToDate(tag.to_string())
                }
            }
            Err(e) => UpdateCheckResult::Failed(e),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = current_version;
        UpdateCheckResult::Failed(format!(
            "Check manually: {}/releases/latest",
            crate::platform_ui::APP_REPO_URL
        ))
    }
}

#[cfg(windows)]
fn fetch_github_latest_json() -> Result<String, String> {
    use core::ffi::c_void;
    use windows::Win32::Networking::WinHttp::{
        INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE,
        WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect,
        WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData,
        WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
    };
    use windows_core::PCWSTR;

    struct HandleGuard(*mut c_void);
    impl Drop for HandleGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    let _ = WinHttpCloseHandle(self.0);
                }
            }
        }
    }

    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let ua = wide("sbx-command-win-updater/1.0");
    let host = wide("api.github.com");
    let verb = wide("GET");
    let path = wide("/repos/termitll/sbx-command-win/releases/latest");
    let headers = wide("Accept: application/vnd.github+json\r\n");

    let session_raw = unsafe {
        WinHttpOpen(
            PCWSTR(ua.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        )
    };
    if session_raw.is_null() {
        return Err("WinHttpOpen failed".to_string());
    }
    let session = HandleGuard(session_raw);
    let _ = unsafe { WinHttpSetTimeouts(session.0, 5000, 5000, 5000, 5000) };

    let conn_raw = unsafe {
        WinHttpConnect(session.0, PCWSTR(host.as_ptr()), INTERNET_DEFAULT_HTTPS_PORT, 0)
    };
    if conn_raw.is_null() {
        return Err("WinHttpConnect failed".to_string());
    }
    let conn = HandleGuard(conn_raw);

    let req_raw = unsafe {
        WinHttpOpenRequest(
            conn.0,
            PCWSTR(verb.as_ptr()),
            PCWSTR(path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            core::ptr::null(),
            WINHTTP_FLAG_SECURE,
        )
    };
    if req_raw.is_null() {
        return Err("WinHttpOpenRequest failed".to_string());
    }
    let req = HandleGuard(req_raw);

    unsafe {
        WinHttpSendRequest(
            req.0,
            Some(&headers[..headers.len() - 1]),
            None,
            0,
            0,
            0,
        )
        .map_err(|e| format!("Network request failed: {}", e.message()))?;
        WinHttpReceiveResponse(req.0, core::ptr::null_mut())
            .map_err(|e| format!("Network response failed: {}", e.message()))?;
    }

    let mut status = 0u32;
    let mut status_len = core::mem::size_of::<u32>() as u32;
    let mut idx = 0u32;
    unsafe {
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut c_void),
            &mut status_len,
            &mut idx,
        )
        .map_err(|e| format!("HTTP status read failed: {}", e.message()))?;
    }
    if status != 200 {
        return Err(format!("GitHub API returned HTTP {status}"));
    }

    let mut body = Vec::new();
    let mut chunk = [0u8; 4096];
    const MAX_BODY: usize = 256 * 1024;
    loop {
        let mut read = 0u32;
        unsafe {
            WinHttpReadData(
                req.0,
                chunk.as_mut_ptr() as *mut c_void,
                chunk.len() as u32,
                &mut read,
            )
            .map_err(|e| format!("HTTP read failed: {}", e.message()))?;
        }
        if read == 0 {
            break;
        }
        if body.len() + read as usize > MAX_BODY {
            return Err("Response exceeded size limit".to_string());
        }
        body.extend_from_slice(&chunk[..read as usize]);
    }
    String::from_utf8(body).map_err(|e| format!("Invalid UTF-8 response: {e}"))
}

#[cfg(test)]
mod tests {
    use super::{is_newer_semver, is_valid_release_tag};

    #[test]
    fn compares_semver_tags() {
        assert!(is_newer_semver("0.2.0", "v0.3.0"));
        assert!(is_newer_semver("0.2.0", "0.2.1"));
        assert!(is_newer_semver("0.9.9", "v1.0.0"));
        assert!(is_newer_semver("0.3.2-rc1", "v0.3.2"));
        assert!(!is_newer_semver("0.3.2", "v0.3.2-rc1"));
        assert!(!is_newer_semver("0.2.0", "v0.2.0"));
        assert!(!is_newer_semver("0.3.0", "v0.2.9"));
        assert!(!is_newer_semver("0.2.0", "invalid"));
        assert!(is_valid_release_tag("v0.3.2"));
        assert!(is_valid_release_tag("v1.0.0-rc.1"));
        assert!(!is_valid_release_tag("v0.3.2/../../evil"));
        assert!(!is_valid_release_tag("v0.3.2;whoami"));
    }
}
