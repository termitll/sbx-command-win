// SPDX-License-Identifier: MIT OR Apache-2.0

//! Per-user Windows autostart via `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`
//! (does NOT require administrator privileges).

#[cfg(windows)]
mod imp {
    use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RegCloseKey,
        RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    };
    use windows_core::PCWSTR;

    const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const VALUE_NAME: &str = "sbx-command-win";

    fn wide_z(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn is_enabled() -> bool {
        let subkey = wide_z(RUN_SUBKEY);
        let name = wide_z(VALUE_NAME);
        let mut hkey = HKEY::default();
        let err = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(subkey.as_ptr()), None, KEY_QUERY_VALUE, &mut hkey) };
        if err != ERROR_SUCCESS {
            return false;
        }
        let mut size = 0u32;
        let qerr = unsafe {
            RegQueryValueExW(hkey, PCWSTR(name.as_ptr()), None, None, None, Some(&mut size))
        };
        unsafe { let _ = RegCloseKey(hkey); }
        qerr == ERROR_SUCCESS && size > 0
    }

    pub fn set_enabled(enabled: bool, start_minimized: bool) -> Result<(), String> {
        let subkey = wide_z(RUN_SUBKEY);
        let name = wide_z(VALUE_NAME);
        let mut hkey = HKEY::default();
        let err = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(subkey.as_ptr()), None, KEY_SET_VALUE, &mut hkey) };
        if err != ERROR_SUCCESS {
            return Err(format!("RegOpenKeyExW(HKCU\\...\\Run) failed: error {}", err.0));
        }
        let res = if enabled {
            let exe = std::env::current_exe().map_err(|e| format!("current_exe failed: {e}"))?;
            let cmd = if start_minimized {
                format!("\"{}\" --minimized", exe.display())
            } else {
                format!("\"{}\"", exe.display())
            };
            let wide = wide_z(&cmd);
            let bytes = unsafe {
                core::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2)
            };
            let serr = unsafe { RegSetValueExW(hkey, PCWSTR(name.as_ptr()), None, REG_SZ, Some(bytes)) };
            if serr == ERROR_SUCCESS {
                Ok(())
            } else {
                Err(format!("RegSetValueExW failed: error {}", serr.0))
            }
        } else {
            let derr = unsafe { RegDeleteValueW(hkey, PCWSTR(name.as_ptr())) };
            if derr == ERROR_SUCCESS || derr == ERROR_FILE_NOT_FOUND {
                Ok(())
            } else {
                Err(format!("RegDeleteValueW failed: error {}", derr.0))
            }
        };
        unsafe { let _ = RegCloseKey(hkey); }
        res
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn is_enabled() -> bool {
        false
    }

    pub fn set_enabled(_enabled: bool, _start_minimized: bool) -> Result<(), String> {
        Err("Autostart uses HKCU\\...\\Run and is available on Windows 11.".to_string())
    }
}

pub use imp::{is_enabled, set_enabled};
