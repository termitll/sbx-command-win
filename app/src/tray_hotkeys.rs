// SPDX-License-Identifier: MIT OR Apache-2.0

//! Native Win32 system tray icon (`Shell_NotifyIconW`) and global hotkeys (`RegisterHotKey`).
//! Uses zero external crates beyond `windows 0.62` (and compiles as a clean no-op on non-Windows).

use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};

use sbx_win_core::OutputMode;

#[cfg(windows)]
pub const TRAY_CLASS_NAME: &str = "SbxCommandWinTrayClass";
#[cfg(windows)]
pub const TRAY_WINDOW_TITLE: &str = "sbx-command-win-tray";
#[cfg(windows)]
pub fn wm_show_existing() -> u32 {
    static MSG: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *MSG.get_or_init(|| {
        let name: Vec<u16> = "sbx-command-win.ShowExisting.v1"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            windows::Win32::UI::WindowsAndMessaging::RegisterWindowMessageW(
                windows_core::PCWSTR(name.as_ptr()),
            )
        }
    })
}

/// Commands delivered from the tray menu or global hotkeys to the `iced` UI loop.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone)]
pub enum TrayCommand {
    ToggleWindow,
    #[allow(dead_code)]
    ShowWindow,
    SetOutput(OutputMode),
    ToggleOutput,
    ToggleDirectMode,
    ToggleScout,
    ToggleMute,
    CycleProfile,
    ApplyProfileIndex(usize),
    Quit,
}

/// Snapshot kept in sync by the UI so the right-click tray menu shows live checkmarks & theme.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone)]
pub struct TrayMenuState {
    pub dark_theme: bool,
    pub lbl_show_hide: String,
    pub lbl_output_spk: String,
    pub lbl_output_hp: String,
    pub lbl_mute: String,
    pub lbl_quit: String,
    pub output_mode: OutputMode,
    pub is_direct: bool,
    pub scout_enabled: bool,
    pub muted: bool,
    pub profile_names: Vec<String>,
    pub active_profile_index: Option<usize>,
}

impl Default for TrayMenuState {
    fn default() -> Self {
        Self {
            dark_theme: true,
            lbl_show_hide: "Show / Hide".to_string(),
            lbl_output_spk: "Output: Speakers".to_string(),
            lbl_output_hp: "Output: Headphones".to_string(),
            lbl_mute: "Mute".to_string(),
            lbl_quit: "Quit".to_string(),
            output_mode: OutputMode::Headphones,
            is_direct: true,
            scout_enabled: false,
            muted: false,
            profile_names: Vec::new(),
            active_profile_index: None,
        }
    }
}

/// Parse a hotkey string like `"Ctrl+Alt+D"` into `(win32_modifiers_without_norepeat, vk)`.
/// Supports `Ctrl`, `Alt`, `Shift`, `Win` plus `A..=Z`, `0..=9`, `F1..=F12`.
pub fn parse_hotkey(spec: &str) -> Option<(u32, u32)> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut mods = 0u32;
    let mut vk: Option<u32> = None;
    for raw_part in trimmed.split('+') {
        let p = raw_part.trim().to_ascii_uppercase();
        if p.is_empty() {
            return None;
        }
        match p.as_str() {
            "CTRL" | "CONTROL" => mods |= 0x0002,
            "ALT" => mods |= 0x0001,
            "SHIFT" => mods |= 0x0004,
            "WIN" | "META" | "SUPER" => mods |= 0x0008,
            s if s.len() == 1 => {
                let ch = s.as_bytes()[0];
                if ch.is_ascii_uppercase() || ch.is_ascii_digit() {
                    vk = Some(u32::from(ch));
                } else {
                    return None;
                }
            }
            s if s.starts_with('F') => {
                let n: u32 = s[1..].parse().ok()?;
                if (1..=12).contains(&n) {
                    vk = Some(0x70 + n - 1);
                } else {
                    return None;
                }
            }
            _ => return None,
        }
    }
    if mods == 0 {
        return None;
    }
    vk.map(|code| (mods, code))
}

pub struct TrayController {
    rx: Receiver<TrayCommand>,
    state: Arc<Mutex<TrayMenuState>>,
    #[allow(dead_code)]
    bindings: Arc<Mutex<crate::settings::HotkeyBindings>>,
    #[allow(dead_code)]
    warnings: Vec<String>,
    #[cfg(windows)]
    imp: imp::WinTrayHandle,
}

impl TrayController {
    pub fn start(
        hotkeys_enabled: bool,
        initial_bindings: crate::settings::HotkeyBindings,
        initial_state: TrayMenuState,
    ) -> Option<Self> {
        let (tx, rx) = mpsc::channel::<TrayCommand>();
        let state = Arc::new(Mutex::new(initial_state));
        let bindings = Arc::new(Mutex::new(initial_bindings));
        #[cfg(windows)]
        {
            match imp::WinTrayHandle::spawn(
                tx,
                Arc::clone(&state),
                Arc::clone(&bindings),
                hotkeys_enabled,
            ) {
                Ok((handle, warnings)) => Some(Self {
                    rx,
                    state,
                    bindings,
                    warnings,
                    imp: handle,
                }),
                Err(_) => None,
            }
        }
        #[cfg(not(windows))]
        {
            let _ = (tx, hotkeys_enabled, rx, state, bindings);
            None
        }
    }

    pub fn try_recv(&self) -> Option<TrayCommand> {
        self.rx.try_recv().ok()
    }

    pub fn update_state(&self, next: TrayMenuState) {
        let dark = next.dark_theme;
        if let Ok(mut guard) = self.state.lock() {
            *guard = next;
        }
        #[cfg(windows)]
        self.imp.notify_theme(dark);
        #[cfg(not(windows))]
        let _ = dark;
    }

    pub fn update_hotkeys(&self, enabled: bool, next_bindings: crate::settings::HotkeyBindings) {
        if let Ok(mut guard) = self.bindings.lock() {
            *guard = next_bindings;
        }
        self.set_hotkeys_enabled(enabled);
    }

    pub fn set_hotkeys_enabled(&self, enabled: bool) {
        #[cfg(windows)]
        self.imp.set_hotkeys_enabled(enabled);
        #[cfg(not(windows))]
        let _ = enabled;
    }

    pub fn is_alive(&self) -> bool {
        #[cfg(windows)]
        {
            self.imp.is_alive()
        }
        #[cfg(not(windows))]
        {
            false
        }
    }

    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }
}

#[cfg(windows)]
mod imp {
    use core::cell::Cell;
    use core::ffi::c_void;
    use std::mem::size_of;
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
    use std::sync::mpsc::Sender;
    use std::sync::{Arc, Mutex, mpsc};
    use std::thread::{self, JoinHandle};
    use std::time::Duration;

    use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::System::LibraryLoader::{
        GetModuleHandleW, GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
    };
    use windows::Win32::UI::Shell::{
        NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CW_USEDEFAULT, CreateIconFromResourceEx, CreatePopupMenu, CreateWindowExW,
        DefWindowProcW, DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, GWLP_USERDATA,
        GetCursorPos, GetMessageW, GetWindowLongPtrW, HICON, IDI_APPLICATION, LR_DEFAULTCOLOR,
        LoadIconW, MF_CHECKED, MF_GRAYED, MF_SEPARATOR, MF_STRING, MSG, PostMessageW,
        PostQuitMessage, RegisterClassW, SetForegroundWindow, SetWindowLongPtrW, TPM_NONOTIFY,
        TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage, WM_APP, WM_CLOSE,
        WM_DESTROY, WM_HOTKEY, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_RBUTTONUP, WNDCLASSW,
        WS_OVERLAPPEDWINDOW,
    };
    use windows_core::{PCSTR, PCWSTR};

    use super::{
        TRAY_CLASS_NAME, TRAY_WINDOW_TITLE, TrayCommand, TrayMenuState, parse_hotkey,
        wm_show_existing,
    };
    use crate::settings::HotkeyBindings;
    use sbx_win_core::OutputMode;

    const WM_TRAY_ICON: u32 = WM_APP + 1;
    const WM_RELOAD_HOTKEYS: u32 = WM_APP + 2;
    const WM_SET_THEME: u32 = WM_APP + 4;

    const HK_DIRECT: i32 = 1;
    const HK_OUTPUT: i32 = 2;
    const HK_SCOUT: i32 = 3;
    const HK_MUTE: i32 = 4;
    const HK_PROFILE: i32 = 5;
    const HK_WINDOW: i32 = 6;

    /// Read Windows build number from `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion`
    /// so undocumented `uxtheme.dll` ordinals are only resolved on builds where their ABI is known.
    fn is_supported_dark_menu_build() -> bool {
        use windows::Win32::Foundation::ERROR_SUCCESS;
        use windows::Win32::System::Registry::{
            HKEY, HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, REG_SZ, REG_VALUE_TYPE, RegCloseKey,
            RegOpenKeyExW, RegQueryValueExW,
        };

        let subkey = wide_z(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
        let val = wide_z("CurrentBuildNumber");
        let mut hkey = HKEY::default();
        if unsafe {
            RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                PCWSTR(subkey.as_ptr()),
                None,
                KEY_QUERY_VALUE,
                &mut hkey,
            )
        } != ERROR_SUCCESS
        {
            return false;
        }
        let mut ty = REG_VALUE_TYPE::default();
        let mut buf = [0u16; 32];
        let mut size = (buf.len() * 2) as u32;
        let err = unsafe {
            RegQueryValueExW(
                hkey,
                PCWSTR(val.as_ptr()),
                None,
                Some(&mut ty),
                Some(buf.as_mut_ptr() as *mut u8),
                Some(&mut size),
            )
        };
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        if err != ERROR_SUCCESS || ty != REG_SZ {
            return false;
        }
        let words = (size as usize) / 2;
        let slice = &buf[..words.min(buf.len())];
        let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
        String::from_utf16_lossy(&slice[..end])
            .trim()
            .parse::<u32>()
            .is_ok_and(|build| build >= 19041)
    }

    struct UxThemeFns {
        set_mode: Option<unsafe extern "system" fn(i32) -> i32>,
        flush: Option<unsafe extern "system" fn()>,
    }

    /// Resolve and cache Windows 10 (2004+) / 11 `uxtheme.dll` ordinals `#135` (`SetPreferredAppMode`:
    /// 2=ForceDark, 3=ForceLight) and `#136` (`FlushMenuThemes`) once for the process lifetime.
    /// Loaded strictly from `System32`; silently no-ops if unavailable or on older builds.
    fn uxtheme_fns() -> &'static UxThemeFns {
        static CACHE: std::sync::OnceLock<UxThemeFns> = std::sync::OnceLock::new();
        CACHE.get_or_init(|| {
            if !is_supported_dark_menu_build() {
                return UxThemeFns {
                    set_mode: None,
                    flush: None,
                };
            }
            let dll_name = wide_z("uxtheme.dll");
            let Ok(hmod) = (unsafe {
                LoadLibraryExW(PCWSTR(dll_name.as_ptr()), None, LOAD_LIBRARY_SEARCH_SYSTEM32)
            }) else {
                return UxThemeFns {
                    set_mode: None,
                    flush: None,
                };
            };
            // `hmod` is intentionally held for the process lifetime to keep cached pointers valid.
            unsafe {
                let set_mode = GetProcAddress(hmod, PCSTR(135usize as *const u8)).map(|f| {
                    core::mem::transmute::<
                        unsafe extern "system" fn() -> isize,
                        unsafe extern "system" fn(i32) -> i32,
                    >(f)
                });
                let flush = GetProcAddress(hmod, PCSTR(136usize as *const u8)).map(|f| {
                    core::mem::transmute::<
                        unsafe extern "system" fn() -> isize,
                        unsafe extern "system" fn(),
                    >(f)
                });
                UxThemeFns { set_mode, flush }
            }
        })
    }

    fn apply_win32_menu_theme(dark: bool) {
        let fns = uxtheme_fns();
        unsafe {
            if let Some(set_mode) = fns.set_mode {
                let _ = set_mode(if dark { 2 } else { 3 });
            }
            if let Some(flush) = fns.flush {
                flush();
            }
        }
    }

    const CMD_SHOW_HIDE: usize = 100;
    const CMD_OUT_SPK: usize = 101;
    const CMD_OUT_HP: usize = 102;
    const CMD_DIRECT: usize = 103;
    const CMD_SCOUT: usize = 104;
    const CMD_MUTE: usize = 105;
    const CMD_QUIT: usize = 199;
    const CMD_PROFILE_BASE: usize = 200;

    fn wide_z(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    struct TrayContext {
        tx: Sender<TrayCommand>,
        state: Arc<Mutex<TrayMenuState>>,
        bindings: Arc<Mutex<HotkeyBindings>>,
        hotkeys_requested: Arc<AtomicBool>,
        shutdown_requested: Arc<AtomicBool>,
        hotkeys_registered: Cell<bool>,
        hicon: HICON,
        icon_owned: bool,
    }

    struct AliveGuard(Arc<AtomicBool>);
    impl Drop for AliveGuard {
        fn drop(&mut self) {
            self.0.store(false, Ordering::Release);
        }
    }

    pub struct WinTrayHandle {
        hwnd_raw: AtomicIsize,
        hotkeys_requested: Arc<AtomicBool>,
        shutdown_requested: Arc<AtomicBool>,
        alive: Arc<AtomicBool>,
        thread: Option<JoinHandle<()>>,
    }

    impl WinTrayHandle {
        pub fn spawn(
            tx: Sender<TrayCommand>,
            state: Arc<Mutex<TrayMenuState>>,
            bindings: Arc<Mutex<HotkeyBindings>>,
            hotkeys_enabled: bool,
        ) -> Result<(Self, Vec<String>), String> {
            let hotkeys_requested = Arc::new(AtomicBool::new(hotkeys_enabled));
            let shutdown_requested = Arc::new(AtomicBool::new(false));
            let alive = Arc::new(AtomicBool::new(true));
            let hk_req_clone = Arc::clone(&hotkeys_requested);
            let sd_clone = Arc::clone(&shutdown_requested);
            let alive_clone = Arc::clone(&alive);
            let (ready_tx, ready_rx) = mpsc::channel::<Result<(isize, Vec<String>), String>>();

            let handle = thread::Builder::new()
                .name("sbx-tray".to_string())
                .spawn(move || {
                    let _alive_guard = AliveGuard(alive_clone);
                    if let Err(err) = run_tray_loop(
                        tx,
                        state,
                        bindings,
                        hk_req_clone,
                        sd_clone,
                        &ready_tx,
                    ) {
                        let _ = ready_tx.send(Err(err));
                    }
                })
                .map_err(|e| format!("Failed to spawn tray thread: {e}"))?;

            let (hwnd_val, warnings) = ready_rx
                .recv_timeout(Duration::from_secs(5))
                .map_err(|_| "Tray thread timed out or exited before ready".to_string())??;

            Ok((
                Self {
                    hwnd_raw: AtomicIsize::new(hwnd_val),
                    hotkeys_requested,
                    shutdown_requested,
                    alive,
                    thread: Some(handle),
                },
                warnings,
            ))
        }

        pub fn is_alive(&self) -> bool {
            self.alive.load(Ordering::Acquire)
        }

        pub fn notify_theme(&self, dark: bool) {
            let raw = self.hwnd_raw.load(Ordering::Acquire);
            if raw != 0 {
                let hwnd = HWND(raw as *mut c_void);
                unsafe {
                    let _ = PostMessageW(Some(hwnd), WM_SET_THEME, WPARAM(usize::from(dark)), LPARAM(0));
                }
            }
        }

        pub fn set_hotkeys_enabled(&self, enabled: bool) {
            self.hotkeys_requested.store(enabled, Ordering::Release);
            let raw = self.hwnd_raw.load(Ordering::Acquire);
            if raw != 0 {
                let hwnd = HWND(raw as *mut c_void);
                unsafe {
                    let _ = PostMessageW(Some(hwnd), WM_RELOAD_HOTKEYS, WPARAM(0), LPARAM(0));
                }
            }
        }
    }

    impl Drop for WinTrayHandle {
        fn drop(&mut self) {
            self.shutdown_requested.store(true, Ordering::Release);
            let raw = self.hwnd_raw.swap(0, Ordering::AcqRel);
            if raw != 0 {
                let hwnd = HWND(raw as *mut c_void);
                unsafe {
                    let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
        }
    }

    fn apply_hotkeys(hwnd: HWND, enable: bool, bindings: &HotkeyBindings) -> Vec<String> {
        let mut warnings = Vec::new();
        let entries = [
            (HK_DIRECT, bindings.direct.as_str()),
            (HK_OUTPUT, bindings.output.as_str()),
            (HK_SCOUT, bindings.scout.as_str()),
            (HK_MUTE, bindings.mute.as_str()),
            (HK_PROFILE, bindings.profile.as_str()),
            (HK_WINDOW, bindings.window.as_str()),
        ];
        for (id, spec) in entries {
            unsafe {
                let _ = UnregisterHotKey(Some(hwnd), id);
            }
            if enable && !spec.trim().is_empty() {
                if let Some((mods_raw, vk)) = parse_hotkey(spec) {
                    let mods = HOT_KEY_MODIFIERS(mods_raw) | MOD_NOREPEAT;
                    if let Err(e) = unsafe { RegisterHotKey(Some(hwnd), id, mods, vk) } {
                        warnings.push(format!("Hotkey {spec} unavailable: {}", e.message()));
                    }
                } else {
                    warnings.push(format!("Invalid hotkey syntax: {spec}"));
                }
            }
        }
        warnings
    }

    fn create_tray_icon() -> (HICON, bool) {
        if let Ok(hicon) = unsafe {
            CreateIconFromResourceEx(
                include_bytes!("../assets/icon32.png"),
                true,
                0x0003_0000,
                32,
                32,
                LR_DEFAULTCOLOR,
            )
        } {
            return (hicon, true);
        }
        let fallback = unsafe { LoadIconW(None, IDI_APPLICATION) }.unwrap_or_default();
        (fallback, false)
    }

    fn make_nid(hwnd: HWND, hicon: HICON) -> NOTIFYICONDATAW {
        let mut nid = NOTIFYICONDATAW::default();
        nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = 1;
        nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY_ICON;
        nid.hIcon = hicon;
        let tip: Vec<u16> = "sbx-command-win — Sound Blaster AE-7".encode_utf16().collect();
        let len = tip.len().min(nid.szTip.len() - 1);
        nid.szTip[..len].copy_from_slice(&tip[..len]);
        nid
    }

    fn run_tray_loop(
        tx: Sender<TrayCommand>,
        state: Arc<Mutex<TrayMenuState>>,
        bindings: Arc<Mutex<HotkeyBindings>>,
        hotkeys_requested: Arc<AtomicBool>,
        shutdown_requested: Arc<AtomicBool>,
        ready_tx: &Sender<Result<(isize, Vec<String>), String>>,
    ) -> Result<(), String> {
        let initial_dark = state.lock().map(|g| g.dark_theme).unwrap_or(true);
        apply_win32_menu_theme(initial_dark);

        let class_name = wide_z(TRAY_CLASS_NAME);
        let hinst = HINSTANCE(unsafe { GetModuleHandleW(None).map_err(|e| e.message())? }.0);

        let mut wc = WNDCLASSW::default();
        wc.lpfnWndProc = Some(tray_wnd_proc);
        wc.hInstance = hinst;
        wc.lpszClassName = PCWSTR(class_name.as_ptr());
        unsafe {
            let _ = RegisterClassW(&wc);
        }

        let title = wide_z(TRAY_WINDOW_TITLE);
        let hwnd = unsafe {
            CreateWindowExW(
                Default::default(),
                PCWSTR(class_name.as_ptr()),
                PCWSTR(title.as_ptr()),
                WS_OVERLAPPEDWINDOW,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                0,
                0,
                None,
                None,
                Some(hinst),
                None,
            )
        }
        .map_err(|e| format!("CreateWindowExW failed: {}", e.message()))?;

        let (hicon, icon_owned) = create_tray_icon();
        let ctx = Box::new(TrayContext {
            tx,
            state,
            bindings: Arc::clone(&bindings),
            hotkeys_requested: Arc::clone(&hotkeys_requested),
            shutdown_requested,
            hotkeys_registered: Cell::new(false),
            hicon,
            icon_owned,
        });
        let ctx_ptr = Box::into_raw(ctx);
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, ctx_ptr as isize);
        }

        let nid = make_nid(hwnd, hicon);
        let _ = unsafe { Shell_NotifyIconW(NIM_ADD, &nid) };

        let want_hk = hotkeys_requested.load(Ordering::Acquire);
        let snap_bind = bindings.lock().map(|g| g.clone()).unwrap_or_default();
        let warnings = apply_hotkeys(hwnd, want_hk, &snap_bind);
        unsafe {
            (*ctx_ptr).hotkeys_registered.set(want_hk);
        }
        // Cache registered wakeup message ID on the tray thread before signaling ready.
        let _ = wm_show_existing();

        let _ = ready_tx.send(Ok((hwnd.0 as isize, warnings)));

        let mut msg = MSG::default();
        loop {
            let ret = unsafe { GetMessageW(&mut msg, None, 0, 0) }.0;
            if ret <= 0 {
                break;
            }
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            let ctx = Box::from_raw(ctx_ptr);
            if ctx.icon_owned && !ctx.hicon.is_invalid() {
                let _ = DestroyIcon(ctx.hicon);
            }
        }
        Ok(())
    }

    fn show_context_menu(hwnd: HWND, tx: Sender<TrayCommand>, state: Arc<Mutex<TrayMenuState>>) {
        let snap = state.lock().map(|g| g.clone()).unwrap_or_default();
        apply_win32_menu_theme(snap.dark_theme);
        let Ok(hmenu) = (unsafe { CreatePopupMenu() }) else {
            return;
        };

        let add = |id: usize, label: &str, checked: bool, grayed: bool| {
            let mut flags = MF_STRING;
            if checked {
                flags |= MF_CHECKED;
            }
            if grayed {
                flags |= MF_GRAYED;
            }
            let w = wide_z(label);
            unsafe {
                let _ = AppendMenuW(hmenu, flags, id, PCWSTR(w.as_ptr()));
            }
        };
        let sep = || unsafe {
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
        };

        add(CMD_SHOW_HIDE, &snap.lbl_show_hide, false, false);
        sep();
        add(
            CMD_OUT_SPK,
            &snap.lbl_output_spk,
            snap.output_mode == OutputMode::Speakers,
            false,
        );
        add(
            CMD_OUT_HP,
            &snap.lbl_output_hp,
            snap.output_mode == OutputMode::Headphones,
            false,
        );
        add(CMD_DIRECT, "Direct Mode", snap.is_direct, false);
        add(CMD_SCOUT, "Scout Mode", snap.scout_enabled, snap.is_direct);
        add(CMD_MUTE, &snap.lbl_mute, snap.muted, false);

        if !snap.profile_names.is_empty() {
            sep();
            for (idx, name) in snap.profile_names.iter().take(8).enumerate() {
                add(
                    CMD_PROFILE_BASE + idx,
                    name,
                    snap.active_profile_index == Some(idx),
                    snap.is_direct,
                );
            }
        }

        sep();
        add(CMD_QUIT, &snap.lbl_quit, false, false);

        let mut pt = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(hwnd);
        }
        let chosen = unsafe {
            TrackPopupMenu(
                hmenu,
                TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
                pt.x,
                pt.y,
                None,
                hwnd,
                None,
            )
        };
        unsafe {
            let _ = DestroyMenu(hmenu);
        }

        let cmd = chosen.0 as usize;
        match cmd {
            CMD_SHOW_HIDE => { let _ = tx.send(TrayCommand::ToggleWindow); }
            CMD_OUT_SPK => { let _ = tx.send(TrayCommand::SetOutput(OutputMode::Speakers)); }
            CMD_OUT_HP => { let _ = tx.send(TrayCommand::SetOutput(OutputMode::Headphones)); }
            CMD_DIRECT => { let _ = tx.send(TrayCommand::ToggleDirectMode); }
            CMD_SCOUT => { let _ = tx.send(TrayCommand::ToggleScout); }
            CMD_MUTE => { let _ = tx.send(TrayCommand::ToggleMute); }
            CMD_QUIT => { let _ = tx.send(TrayCommand::Quit); }
            c if c >= CMD_PROFILE_BASE && c < CMD_PROFILE_BASE + 8 => {
                let _ = tx.send(TrayCommand::ApplyProfileIndex(c - CMD_PROFILE_BASE));
            }
            _ => {}
        }
    }

    unsafe extern "system" fn tray_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const TrayContext;
        if !ptr.is_null() {
            let ctx = unsafe { &*ptr };
            let show_msg = wm_show_existing();
            if show_msg != 0 && msg == show_msg {
                let _ = ctx.tx.send(TrayCommand::ShowWindow);
                return LRESULT(0);
            }
            match msg {
                WM_TRAY_ICON => {
                    let evt = (lparam.0 & 0xFFFF) as u32;
                    match evt {
                        WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
                            let _ = ctx.tx.send(TrayCommand::ToggleWindow);
                        }
                        WM_RBUTTONUP => {
                            show_context_menu(hwnd, ctx.tx.clone(), Arc::clone(&ctx.state));
                        }
                        _ => {}
                    }
                    return LRESULT(0);
                }
                WM_HOTKEY => {
                    match wparam.0 as i32 {
                        HK_DIRECT => { let _ = ctx.tx.send(TrayCommand::ToggleDirectMode); }
                        HK_OUTPUT => { let _ = ctx.tx.send(TrayCommand::ToggleOutput); }
                        HK_SCOUT => { let _ = ctx.tx.send(TrayCommand::ToggleScout); }
                        HK_MUTE => { let _ = ctx.tx.send(TrayCommand::ToggleMute); }
                        HK_PROFILE => { let _ = ctx.tx.send(TrayCommand::CycleProfile); }
                        HK_WINDOW => { let _ = ctx.tx.send(TrayCommand::ToggleWindow); }
                        _ => {}
                    }
                    return LRESULT(0);
                }
                WM_SET_THEME => {
                    apply_win32_menu_theme(wparam.0 != 0);
                    return LRESULT(0);
                }
                WM_RELOAD_HOTKEYS => {
                    let enable = ctx.hotkeys_requested.load(Ordering::Acquire);
                    let snap_bind = ctx.bindings.lock().map(|g| g.clone()).unwrap_or_default();
                    let _ = apply_hotkeys(hwnd, enable, &snap_bind);
                    ctx.hotkeys_registered.set(enable);
                    return LRESULT(0);
                }
                WM_CLOSE => {
                    if !ctx.shutdown_requested.load(Ordering::Acquire) {
                        return LRESULT(0);
                    }
                    let empty = HotkeyBindings::default();
                    let _ = apply_hotkeys(hwnd, false, &empty);
                    let nid = NOTIFYICONDATAW {
                        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                        hWnd: hwnd,
                        uID: 1,
                        ..Default::default()
                    };
                    unsafe {
                        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
                        let _ = DestroyWindow(hwnd);
                    }
                    return LRESULT(0);
                }
                WM_DESTROY => {
                    unsafe { PostQuitMessage(0) };
                    return LRESULT(0);
                }
                _ => {}
            }
        }
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }
}

#[cfg(test)]
mod tests {
    use super::parse_hotkey;

    #[test]
    fn parses_valid_and_rejects_invalid_hotkeys() {
        assert_eq!(parse_hotkey("Ctrl+Alt+D"), Some((0x0003, u32::from(b'D'))));
        assert_eq!(parse_hotkey("ctrl + shift + f10"), Some((0x0006, 0x79)));
        assert_eq!(parse_hotkey("Win+0"), Some((0x0008, u32::from(b'0'))));
        assert_eq!(parse_hotkey(""), None);
        assert_eq!(parse_hotkey("D"), None);
        assert_eq!(parse_hotkey("Ctrl+F13"), None);
    }
}
