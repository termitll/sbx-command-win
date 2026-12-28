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
    #[serde(default)]
    html_url: String,
}

/// Compare two simple `vX.Y.Z` / `X.Y.Z` version strings. Returns `true` if `latest > current`.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn is_newer_semver(current: &str, latest: &str) -> bool {
    let parse = |s: &str| -> Option<(u64, u64, u64)> {
        let core = s.trim().trim_start_matches(['v', 'V']);
        let main = core.split(['-', '+']).next()?;
        let mut it = main.split('.');
        let major = it.next()?.parse().ok()?;
        let minor = it.next().unwrap_or("0").parse().ok()?;
        let patch = it.next().unwrap_or("0").parse().ok()?;
        Some((major, minor, patch))
    };
    match (parse(current), parse(latest)) {
        (Some(c), Some(l)) => l > c,
        _ => false,
    }
}

/// Fetch the latest GitHub release tag synchronously (call on user button press only).
pub fn check_latest_release(current_version: &str) -> UpdateCheckResult {
    #[cfg(windows)]
    {
        match fetch_github_latest_json() {
            Ok(body) => {
                let parsed: GhLatestRelease = match serde_json::from_str(&body) {
                    Ok(v) => v,
                    Err(e) => return UpdateCheckResult::Failed(format!("Invalid response: {e}")),
                };
                let url = if parsed
                    .html_url
                    .starts_with("https://github.com/termitll/sbx-command-win")
                {
                    parsed.html_url
                } else {
                    format!("{}/releases/latest", crate::platform_ui::APP_REPO_URL)
                };
                if is_newer_semver(current_version, &parsed.tag_name) {
                    UpdateCheckResult::UpdateAvailable {
                        latest: parsed.tag_name,
                        url,
                    }
                } else {
                    UpdateCheckResult::UpToDate(parsed.tag_name)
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
    use super::is_newer_semver;

    #[test]
    fn compares_semver_tags() {
        assert!(is_newer_semver("0.2.0", "v0.3.0"));
        assert!(is_newer_semver("0.2.0", "0.2.1"));
        assert!(is_newer_semver("0.9.9", "v1.0.0"));
        assert!(!is_newer_semver("0.2.0", "v0.2.0"));
        assert!(!is_newer_semver("0.3.0", "v0.2.9"));
        assert!(!is_newer_semver("0.2.0", "invalid"));
    }
}
