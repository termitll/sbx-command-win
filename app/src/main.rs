//! Entrypoint for `sbx-command-win`.
//!
//! Supports:
//! - `--mock`              : run the GUI with the deterministic mock backend (no hardware needed)
//! - `--minimized`         : start hidden in the Windows system tray (used by autostart)
//! - `--probe`             : run a read-only Core Audio + `CtxHdC64.dll` (`ISoundCore`) probe to stdout
//! - `--probe-file <path>` : write the read-only probe report directly to a UTF-8 file
//! - `--probe-mock`        : print the mock probe report and exit (useful for CI/Linux checks)

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod autostart;
mod presets;
mod settings;
mod style;
mod tray_hotkeys;
mod ui_eq_curve;

use sbx_win_core::{Ae7Backend, MockBackend};

fn make_backend(force_mock: bool) -> Box<dyn Ae7Backend> {
    if force_mock {
        return Box::new(MockBackend::new());
    }
    #[cfg(windows)]
    {
        match sbx_win_core::win::WinAe7Backend::open() {
            Ok(b) => Box::new(b),
            Err(e) => {
                eprintln!("[sbx-command-win] Live AE-7 backend unavailable ({e}); falling back to mock.");
                Box::new(MockBackend::new())
            }
        }
    }
    #[cfg(not(windows))]
    {
        Box::new(MockBackend::new())
    }
}

#[cfg(windows)]
struct SingleInstanceGuard {
    handle: windows::Win32::Foundation::HANDLE,
}

#[cfg(windows)]
impl SingleInstanceGuard {
    fn acquire() -> Option<Self> {
        use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
        use windows::Win32::System::Threading::CreateMutexW;
        use windows_core::PCWSTR;

        let name: Vec<u16> = r"Local\sbx-command-win-single-instance"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let handle = unsafe { CreateMutexW(None, false, PCWSTR(name.as_ptr())) }.ok()?;
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            unsafe {
                let _ = windows::Win32::Foundation::CloseHandle(handle);
            }
            return None;
        }
        Some(Self { handle })
    }

    fn notify_existing_instance() {
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW};
        use windows_core::PCWSTR;

        let cls: Vec<u16> = tray_hotkeys::TRAY_CLASS_NAME
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let title: Vec<u16> = tray_hotkeys::TRAY_WINDOW_TITLE
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        if let Ok(hwnd) = unsafe { FindWindowW(PCWSTR(cls.as_ptr()), PCWSTR(title.as_ptr())) } {
            unsafe {
                let _ = PostMessageW(
                    Some(hwnd),
                    tray_hotkeys::WM_SHOW_EXISTING,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
    }
}

#[cfg(windows)]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(self.handle);
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let force_mock = args.iter().any(|a| a == "--mock" || a == "--probe-mock");
    let probe_file = args
        .windows(2)
        .find(|w| w[0] == "--probe-file")
        .map(|w| w[1].clone());
    let probe_only = probe_file.is_some() || args.iter().any(|a| a == "--probe" || a == "--probe-mock");
    let start_minimized_arg = args.iter().any(|a| a == "--minimized");

    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("sbx-command-win {}", env!("CARGO_PKG_VERSION"));
        println!("Usage: sbx-command-win [--mock] [--minimized] [--probe] [--probe-file <path>] [--probe-mock]");
        println!("  --mock               Launch GUI using the simulated AE-7 backend");
        println!("  --minimized          Start hidden in the system tray (Windows)");
        println!("  --probe              Run read-only Core Audio + CtxHdC64.dll ISoundCore probe to stdout");
        println!("  --probe-file <path>  Write read-only probe report to a UTF-8 file");
        println!("  --probe-mock         Print mock probe report and exit");
        return;
    }

    if probe_only {
        let mut backend = make_backend(force_mock);
        match backend.probe_report() {
            Ok(report) => {
                if let Some(path) = probe_file {
                    if let Err(e) = std::fs::write(&path, &report.text) {
                        eprintln!("Failed to write probe file {path}: {e}");
                        std::process::exit(1);
                    }
                } else {
                    print!("{}", report.text);
                }
                if !report.sound_core_bound && !force_mock {
                    std::process::exit(2);
                }
            }
            Err(e) => {
                eprintln!("Probe error: {e}");
                std::process::exit(1);
            }
        }
        return;
    }

    #[cfg(windows)]
    let _instance_guard = match SingleInstanceGuard::acquire() {
        Some(g) => g,
        None => {
            if !start_minimized_arg {
                SingleInstanceGuard::notify_existing_instance();
            }
            eprintln!("sbx-command-win is already running.");
            return;
        }
    };

    if let Err(e) = app::run_gui(force_mock, start_minimized_arg) {
        eprintln!("GUI error: {e}");
        std::process::exit(1);
    }
}
