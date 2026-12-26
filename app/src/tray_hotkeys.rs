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

/// Snapshot kept in sync by the UI so the right-click tray menu shows live checkmarks.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone)]
pub struct TrayMenuState {
    pub lang_ru: bool,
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
            lang_ru: true,
            output_mode: OutputMode::Headphones,
            is_direct: true,
            scout_enabled: false,
            muted: false,
            profile_names: Vec::new(),
            active_profile_index: None,
        }
    }
}

/// Human-readable table of built-in global shortcuts shown in the Settings tab.
pub const HOTKEY_SPECS: [(&str, &str, &str); 6] = [
    ("Ctrl + Alt + D", "Переключить Direct Mode ↔ DSP", "Toggle Direct Mode ↔ DSP"),
    ("Ctrl + Alt + O", "Переключить Колонки ↔ Наушники", "Toggle Speakers ↔ Headphones"),
    ("Ctrl + Alt + S", "Переключить Scout Mode", "Toggle Scout Mode"),
    ("Ctrl + Alt + M", "Вкл/выкл звук (Mute)", "Toggle Mute"),
    ("Ctrl + Alt + P", "Следующий профиль SBX", "Cycle next SBX profile"),
    ("Ctrl + Alt + W", "Показать / скрыть окно", "Show / hide window"),
];

pub struct TrayController {
    rx: Receiver<TrayCommand>,
    state: Arc<Mutex<TrayMenuState>>,
    #[allow(dead_code)]
    warnings: Vec<String>,
    #[cfg(windows)]
    imp: imp::WinTrayHandle,
}

impl TrayController {
    pub fn start(hotkeys_enabled: bool, initial_state: TrayMenuState) -> Option<Self> {
        let (tx, rx) = mpsc::channel::<TrayCommand>();
        let state = Arc::new(Mutex::new(initial_state));
        #[cfg(windows)]
        {
            match imp::WinTrayHandle::spawn(tx, Arc::clone(&state), hotkeys_enabled) {
                Ok((handle, warnings)) => Some(Self {
                    rx,
                    state,
                    warnings,
                    imp: handle,
                }),
                Err(_) => None,
            }
        }
        #[cfg(not(windows))]
        {
            let _ = (tx, hotkeys_enabled, rx, state);
            None
        }
    }

    pub fn try_recv(&self) -> Option<TrayCommand> {
        self.rx.try_recv().ok()
    }

    pub fn update_state(&self, next: TrayMenuState) {
        if let Ok(mut guard) = self.state.lock() {
            *guard = next;
        }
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
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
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
    use windows_core::PCWSTR;

    use super::{TRAY_CLASS_NAME, TRAY_WINDOW_TITLE, TrayCommand, TrayMenuState, wm_show_existing};
    use sbx_win_core::OutputMode;

    const WM_TRAY_ICON: u32 = WM_APP + 1;
    const WM_RELOAD_HOTKEYS: u32 = WM_APP + 2;

    const HK_DIRECT: i32 = 1;
    const HK_OUTPUT: i32 = 2;
    const HK_SCOUT: i32 = 3;
    const HK_MUTE: i32 = 4;
    const HK_PROFILE: i32 = 5;
    const HK_WINDOW: i32 = 6;

    const HOTKEYS: [(i32, u32, &str); 6] = [
        (HK_DIRECT, 0x44, "Ctrl+Alt+D"),  // D
        (HK_OUTPUT, 0x4F, "Ctrl+Alt+O"),  // O
        (HK_SCOUT, 0x53, "Ctrl+Alt+S"),   // S
        (HK_MUTE, 0x4D, "Ctrl+Alt+M"),    // M
        (HK_PROFILE, 0x50, "Ctrl+Alt+P"), // P
        (HK_WINDOW, 0x57, "Ctrl+Alt+W"),  // W
    ];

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
                    if let Err(err) =
                        run_tray_loop(tx, state, hk_req_clone, sd_clone, &ready_tx)
                    {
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

    fn apply_hotkeys(hwnd: HWND, enable: bool) -> Vec<String> {
        let mut warnings = Vec::new();
        for (id, vk, label) in HOTKEYS {
            unsafe {
                let _ = UnregisterHotKey(Some(hwnd), id);
            }
            if enable {
                let mods = MOD_CONTROL | MOD_ALT | MOD_NOREPEAT;
                if let Err(e) = unsafe { RegisterHotKey(Some(hwnd), id, mods, vk) } {
                    warnings.push(format!("Hotkey {label} unavailable: {}", e.message()));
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
        hotkeys_requested: Arc<AtomicBool>,
        shutdown_requested: Arc<AtomicBool>,
        ready_tx: &Sender<Result<(isize, Vec<String>), String>>,
    ) -> Result<(), String> {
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
        let warnings = apply_hotkeys(hwnd, want_hk);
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
        let ru = snap.lang_ru;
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

        add(CMD_SHOW_HIDE, if ru { "Показать / скрыть" } else { "Show / Hide" }, false, false);
        sep();
        add(
            CMD_OUT_SPK,
            if ru { "Выход: Колонки" } else { "Output: Speakers" },
            snap.output_mode == OutputMode::Speakers,
            false,
        );
        add(
            CMD_OUT_HP,
            if ru { "Выход: Наушники" } else { "Output: Headphones" },
            snap.output_mode == OutputMode::Headphones,
            false,
        );
        add(
            CMD_DIRECT,
            "Direct Mode",
            snap.is_direct,
            false,
        );
        add(
            CMD_SCOUT,
            "Scout Mode",
            snap.scout_enabled,
            snap.is_direct,
        );
        add(
            CMD_MUTE,
            if ru { "Выкл. звук (Mute)" } else { "Mute" },
            snap.muted,
            false,
        );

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
        add(CMD_QUIT, if ru { "Выход" } else { "Quit" }, false, false);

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
                WM_RELOAD_HOTKEYS => {
                    let enable = ctx.hotkeys_requested.load(Ordering::Acquire);
                    let _ = apply_hotkeys(hwnd, enable);
                    ctx.hotkeys_registered.set(enable);
                    return LRESULT(0);
                }
                WM_CLOSE => {
                    if !ctx.shutdown_requested.load(Ordering::Acquire) {
                        return LRESULT(0);
                    }
                    let _ = apply_hotkeys(hwnd, false);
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
