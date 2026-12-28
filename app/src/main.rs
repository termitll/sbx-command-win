//! Entrypoint for `sbx-command-win`.
//!
//! Supports:
//! - `--mock`              : run the GUI with the deterministic mock backend (no hardware needed)
//! - `--mock-model <code>` : simulate a card (`ae7`, `ae5plus`, `ae5`, `ae3`, `ae9`, `ae9pe`, `sbz`, `sbzse`, `sbzx`, `sbzxr`, `recon3d`, `generic`)
//! - `--list-devices`      : list active supported Sound Blaster render endpoints and exit
//! - `--device <id|model>` : select a target endpoint by ID, model code, or name substring
//! - `--minimized`         : start hidden in the Windows system tray (used by autostart)
//! - `--probe`             : run a read-only Core Audio + `CtxHdC64.dll` (`ISoundCore`) probe to stdout
//! - `--probe-file <path>` : write the read-only probe report directly to a UTF-8 file
//! - `--probe-mock`        : print the mock probe report and exit (useful for CI/Linux checks)

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod autostart;
mod foreground;
mod i18n;
mod icons;
mod platform_ui;
mod presets;
mod settings;
mod style;
mod tray_hotkeys;
mod ui_eq_curve;
mod updater;

use sbx_win_core::{Ae7Backend, CardModel, MockBackend};

fn make_backend(
    force_mock: bool,
    device_selector: Option<&str>,
    mock_model: Option<CardModel>,
) -> Box<dyn Ae7Backend> {
    if force_mock {
        return Box::new(MockBackend::with_model(mock_model.unwrap_or(CardModel::Ae7)));
    }
    #[cfg(windows)]
    {
        match sbx_win_core::win::WinAe7Backend::open_with_selector(device_selector) {
            Ok(b) => Box::new(b),
            Err(e) => {
                eprintln!("[sbx-command-win] Live backend unavailable ({e}); falling back to mock.");
                Box::new(MockBackend::with_model(mock_model.unwrap_or(CardModel::Ae7)))
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = device_selector;
        Box::new(MockBackend::with_model(mock_model.unwrap_or(CardModel::Ae7)))
    }
}

#[cfg(windows)]
struct SingleInstanceGuard {
    handle: windows::Win32::Foundation::HANDLE,
}

#[cfg(windows)]
enum SingleInstanceResult {
    Acquired(SingleInstanceGuard),
    AlreadyRunning,
    Failed(windows_core::Error),
}

#[cfg(windows)]
impl SingleInstanceGuard {
    fn acquire() -> SingleInstanceResult {
        use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
        use windows::Win32::System::Threading::CreateMutexW;
        use windows_core::PCWSTR;

        let name: Vec<u16> = r"Local\sbx-command-win-single-instance"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let handle = match unsafe { CreateMutexW(None, false, PCWSTR(name.as_ptr())) } {
            Ok(h) => h,
            Err(e) => return SingleInstanceResult::Failed(e),
        };
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            unsafe {
                let _ = windows::Win32::Foundation::CloseHandle(handle);
            }
            return SingleInstanceResult::AlreadyRunning;
        }
        SingleInstanceResult::Acquired(Self { handle })
    }

    fn notify_existing_instance() {
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW};
        use windows_core::PCWSTR;

        let msg = tray_hotkeys::wm_show_existing();
        if msg == 0 {
            return;
        }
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
                let _ = PostMessageW(Some(hwnd), msg, WPARAM(0), LPARAM(0));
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
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::LibraryLoader::{
            LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories,
        };
        let _ = SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
    }

    let mut force_mock = false;
    let mut mock_model: Option<CardModel> = None;
    let mut device_selector: Option<String> = None;
    let mut list_devices = false;
    let mut probe_flag = false;
    let mut probe_file: Option<String> = None;
    let mut start_minimized_arg = false;
    let mut show_help = false;

    let mut iter = std::env::args().skip(1);
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--mock" => force_mock = true,
            "--mock-model" => {
                let Some(raw) = iter.next() else {
                    eprintln!("Missing model code after --mock-model");
                    std::process::exit(1);
                };
                if raw.starts_with("--") {
                    eprintln!("Invalid model code after --mock-model: {raw}");
                    std::process::exit(1);
                }
                let Some(parsed) = CardModel::parse(&raw) else {
                    let valid: Vec<&str> = CardModel::ALL.iter().map(|m| m.cli_code()).collect();
                    eprintln!(
                        "Unknown --mock-model '{raw}'. Valid values: {}, generic",
                        valid.join(", ")
                    );
                    std::process::exit(1);
                };
                force_mock = true;
                mock_model = Some(parsed);
            }
            "--device" => {
                let Some(sel) = iter.next() else {
                    eprintln!("Missing device selector after --device");
                    std::process::exit(1);
                };
                if sel.starts_with("--") {
                    eprintln!("Invalid device selector after --device: {sel}");
                    std::process::exit(1);
                }
                device_selector = Some(sel);
            }
            "--list-devices" => list_devices = true,
            "--probe-mock" => {
                force_mock = true;
                probe_flag = true;
            }
            "--probe" => probe_flag = true,
            "--probe-file" => {
                let Some(path) = iter.next() else {
                    eprintln!("Missing file path after --probe-file");
                    std::process::exit(1);
                };
                if path.starts_with("--") {
                    eprintln!("Invalid path after --probe-file: {path}");
                    std::process::exit(1);
                }
                probe_file = Some(path);
            }
            "--minimized" => start_minimized_arg = true,
            "-h" | "--help" => show_help = true,
            other => {
                eprintln!("Unknown argument: {other}");
                std::process::exit(1);
            }
        }
    }
    let probe_only = probe_flag || probe_file.is_some();

    if show_help {
        println!("sbx-command-win {}", env!("CARGO_PKG_VERSION"));
        println!("Usage: sbx-command-win [--mock] [--mock-model <code>] [--list-devices] [--device <id|model>] [--minimized] [--probe] [--probe-file <path>] [--probe-mock]");
        println!("  --mock               Launch GUI using the simulated backend");
        println!("  --mock-model <code>  Simulate: ae7, ae5plus, ae5, ae3, ae9, ae9pe, sbz, sbzse, sbzx, sbzxr, recon3d, generic");
        println!("  --list-devices       List active supported Sound Blaster render endpoints and exit");
        println!("  --device <id|model>  Select endpoint by ID, model code, or name substring");
        println!("  --minimized          Start hidden in the system tray (Windows)");
        println!("  --probe              Run read-only Core Audio + CtxHdC64.dll ISoundCore probe to stdout");
        println!("  --probe-file <path>  Write read-only probe report to a UTF-8 file");
        println!("  --probe-mock         Print mock probe report and exit");
        return;
    }

    if list_devices {
        #[cfg(windows)]
        {
            match sbx_win_core::win::WinAe7Backend::list_devices() {
                Ok(devs) if devs.is_empty() => {
                    println!("No active supported Sound Blaster render endpoints found.");
                    std::process::exit(2);
                }
                Ok(devs) => {
                    for dev in devs {
                        let status = if dev.model.is_verified() {
                            "verified"
                        } else {
                            "experimental"
                        };
                        let default_tag = if dev.is_default_render {
                            "default"
                        } else {
                            "secondary"
                        };
                        println!(
                            "{}\t{}\t{}\t{}\t{}",
                            dev.model.cli_code(),
                            status,
                            default_tag,
                            dev.friendly_name,
                            dev.id
                        );
                    }
                    return;
                }
                Err(e) => {
                    eprintln!("Device enumeration failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        #[cfg(not(windows))]
        {
            println!("Live Core Audio enumeration is only available on Windows.");
            println!("Supported AE-series model codes:");
            for model in CardModel::ALL {
                let status = if model.is_verified() {
                    "verified"
                } else {
                    "experimental"
                };
                println!("{}\t{}\t{}", model.cli_code(), status, model.display_name());
            }
            return;
        }
    }

    if probe_only {
        let mut backend = make_backend(force_mock, device_selector.as_deref(), mock_model);
        match backend.probe_report() {
            Ok(report) => {
                if let Some(path) = probe_file {
                    let target = std::path::Path::new(&path);
                    if let Ok(meta) = std::fs::symlink_metadata(target)
                        && (!meta.file_type().is_file() || meta.file_type().is_symlink())
                    {
                        eprintln!("Refusing to overwrite non-regular file or symlink: {path}");
                        std::process::exit(1);
                    }
                    if let Err(e) = std::fs::write(target, &report.text) {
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
        SingleInstanceResult::Acquired(g) => Some(g),
        SingleInstanceResult::AlreadyRunning => {
            if !start_minimized_arg {
                SingleInstanceGuard::notify_existing_instance();
            }
            eprintln!("sbx-command-win is already running.");
            return;
        }
        SingleInstanceResult::Failed(e) => {
            eprintln!("[sbx-command-win] Single-instance mutex failed ({}); continuing.", e.message());
            None
        }
    };

    if let Err(e) = app::run_gui(force_mock, start_minimized_arg, device_selector, mock_model) {
        eprintln!("GUI error: {e}");
        std::process::exit(1);
    }
}
