// SPDX-License-Identifier: MIT OR Apache-2.0

//! `iced 0.14` (`tiny-skia`) full GUI for Sound Blaster AE-series (and experimental Z-series) on Windows 11.

use std::time::{Duration, Instant};

use iced::widget::{
    Column, Space, button, canvas, column, container, opaque, progress_bar, row, rule, scrollable,
    slider, stack, text, text_input, vertical_slider,
};
use iced::{
    Alignment, Background, Border, Color, Element, Font, Length, Size, Subscription, Task, Theme,
    border, clipboard, window,
};

use sbx_win_core::{
    Ae7Backend, Ae7State, AudioQuality, BackendKind, CAL_CHANNEL_LABELS, CardModel, DacFilter,
    DeviceInfo, DirectModeState, EQ_BAND_LABELS, EqState, HeadphoneGain, MIC_EQ_BAND_LABELS,
    MockBackend, OutputMode,
};
use sbx_win_profiles::{
    CreativeEqPreset, CreativeProfile, delete_user_json, is_safe_stem, load_eq_preset,
    load_profile, save_eq_preset, save_profile, user_eq_presets_dir, user_profiles_dir,
};

use crate::autostart;
use crate::foreground;
use crate::i18n;
use crate::icons;
use crate::platform_ui::{
    APP_LICENSE, APP_REPO_URL, APP_THIRD_PARTY_LICENSES_URL, open_allowlisted_url, open_repo_url,
    pick_open_json_path, pick_save_json_path, pick_save_log_path, redact_sensitive,
};
use crate::presets::{load_available_eq_presets, load_available_profiles};
use crate::settings::{
    AppProfileRule, AppSettings, HotkeyBindings, Lang, LangPreference, ThemePreference,
    detect_system_dark, load_settings, save_settings, settings_path,
};
use crate::style::{
    Palette, action_button, badge, card, card_hero, chip_button, link_button, meter_bar_style,
    nav_button, pill_button, slider_appearance, styled_toggler, warn_banner,
};
use crate::tray_hotkeys::{TrayCommand, TrayController, TrayMenuState, parse_hotkey};
use crate::ui_eq_curve::EqCurveProgram;
use crate::updater::{UpdateCheckResult, check_latest_release};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavTab {
    Playback,
    Sbx,
    Equalizer,
    Recording,
    Calibration,
    Settings,
    About,
}

#[derive(Debug, Clone)]
enum LogStatus {
    Empty,
    Ready,
    Copied,
    Saved,
    Failed(String),
}

#[derive(Debug, Clone)]
enum UpdateStatus {
    Idle,
    Checking,
    UpToDate(String),
    Available { latest: String, url: String },
    Failed(String),
}

#[derive(Debug, Clone, Copy)]
enum DeviceCtrlField {
    Led(bool),
    HpJackMute(bool),
    HpJackOptimize(bool),
    RetainHpLoad(bool),
    SpdifSource(u32),
}

#[derive(Debug, Clone, Copy)]
enum DirectMonitorField {
    LineIn1(bool),
    Mic1(bool),
    FpMic1(bool),
    FpAux1(bool),
    LineIn2(bool),
    Mic2(bool),
}

#[derive(Debug, Clone, Copy)]
enum HotkeyField {
    Direct,
    Output,
    Scout,
    Mute,
    Profile,
    Window,
}

#[derive(Debug, Clone)]
enum Message {
    SelectTab(NavTab),
    ToggleThemePicker,
    SelectTheme(ThemePreference),
    SystemThemeChanged(iced::theme::Mode),
    ToggleLangPicker,
    SelectLang(LangPreference),
    SelectDevice(String),
    Refresh,
    Tick,
    CloseRequested(window::Id),
    VolumeChanged(f32),
    ToggleMute,
    SetDirectMode(DirectModeState),
    SetSpeakerConfig(u32),
    SetOutput(OutputMode),
    SetGain(HeadphoneGain),
    SetFilter(DacFilter),
    AudioQualitySelected(AudioQuality),
    // Device Control & Encoders
    DeviceCtrlChanged(DeviceCtrlField),
    DtsEnabled(bool),
    DtsNeoPcEnabled(bool),
    DtsNeoPcMode(u32),
    DtsNeoPcLevel(f32),
    DdlEnabled(bool),
    CommitEncoders,
    // SBX & Scout
    SbxMasterToggled(bool),
    ScoutToggled(bool),
    SurroundToggled(bool),
    SurroundLevel(f32),
    CrystalizerToggled(bool),
    CrystalizerLevel(f32),
    BassToggled(bool),
    BassLevel(f32),
    BassXover(f32),
    SvmToggled(bool),
    SvmLevel(f32),
    SvmMode(u32),
    DialogPlusToggled(bool),
    DialogPlusLevel(f32),
    CommitSbx,
    ProfileSelected(String),
    ToggleProfilePicker,
    ProfileFilterChanged(String),
    ApplySelectedProfile,
    NewProfileNameChanged(String),
    SaveCustomProfile,
    DeleteSelectedProfile,
    ImportProfile,
    ExportProfile,
    // Equalizer
    EqToggled(bool),
    EqPresetSelected(String),
    ToggleEqPicker,
    EqFilterChanged(String),
    ApplyEqPreset,
    NewEqNameChanged(String),
    SaveCustomEqPreset,
    DeleteSelectedEqPreset,
    ImportEqPreset,
    ExportEqPreset,
    EqPreampChanged(f32),
    EqBandChanged(usize, f32),
    ResetEqFlat,
    CommitEq,
    // Recording / CrystalVoice
    DirectMonitorChanged(DirectMonitorField),
    CvMasterToggled(bool),
    CvNrToggled(bool),
    CvNrStrength(f32),
    CvAecToggled(bool),
    CvAecAutoDelay(bool),
    CvAecDelayMs(f32),
    CvMicSvmToggled(bool),
    CvMicSvmStrength(f32),
    CvVoiceFxToggled(bool),
    CvPitchMod(f32),
    CvFormant1(f32),
    CvFormant2(f32),
    CvFormant3(f32),
    CvEnvelopeMod(f32),
    CvMicEqToggled(bool),
    CvMicEqBand(usize, f32),
    CommitCrystalVoice,
    // Calibration / Bass Management
    BmEnabled(bool),
    BmCrossover(f32),
    BmSmallFront(bool),
    BmSmallCenter(bool),
    BmSmallRear(bool),
    BmSmallSide(bool),
    BmSubBoost(bool),
    CommitBassMgmt,
    CalCenterEq(bool),
    CalLevel(usize, f32),
    CalInvert(usize, bool),
    CalDelay(usize, f32),
    CommitSpeakerCal,
    // Settings / Tray / Autostart / Hotkeys / App Rules
    ToggleAutostart(bool),
    ToggleMinimizeToTray(bool),
    ToggleStartMinimized(bool),
    ToggleHotkeys(bool),
    HotkeyEdited(HotkeyField, String),
    ApplyHotkeys,
    NewRuleExeChanged(String),
    AddAppRule,
    ToggleAppRule(usize, bool),
    DeleteAppRule(usize),
    // About / Logs / Updater
    CollectLogs,
    SaveLogsRequested,
    CopyLogs,
    OpenRepoUrl,
    OpenLicensesUrl,
    CheckForUpdates,
    OpenUpdateUrl,
    // No-device contextual dialog
    RetryDeviceSearch,
    DismissNoDeviceDialog,
    CopyNoDeviceDiagnostics,
    ExitApp,
}

#[derive(Debug, Clone)]
struct NoDeviceDialog {
    detail: String,
    seen_endpoints: Vec<String>,
    selector: Option<String>,
    retry_count: u32,
    last_retry_failed: bool,
    copied_diag: bool,
}

fn build_no_device_diagnostics(dialog: &NoDeviceDialog) -> String {
    let mut out = format!(
        "sbx-command-win v{}\nOS: {} ({})\nStatus: No supported audio card found\nDetail: {}\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        dialog.detail,
    );
    if let Some(sel) = &dialog.selector {
        out.push_str(&format!("Selector: {sel}\n"));
    }
    out.push_str(&format!("Retries: {}\n", dialog.retry_count));
    out.push_str("Detected active render endpoints:\n");
    if dialog.seen_endpoints.is_empty() {
        out.push_str("  (none)\n");
    } else {
        for name in &dialog.seen_endpoints {
            out.push_str(&format!("  - {name}\n"));
        }
    }
    redact_sensitive(&out)
}

struct SbxWinApp {
    backend: Box<dyn Ae7Backend>,
    state: Ae7State,
    settings: AppSettings,
    #[cfg_attr(not(windows), allow(dead_code))]
    device_selector: Option<String>,
    no_device_dialog: Option<NoDeviceDialog>,
    #[cfg_attr(not(windows), allow(dead_code))]
    no_device_mode: bool,
    hotkey_draft: HotkeyBindings,
    new_rule_exe: String,
    active_rule_exe: Option<String>,
    base_profile_before_rule: Option<String>,
    tick_counter: u32,
    system_dark: Option<bool>,
    lang: Lang,
    theme_picker_open: bool,
    lang_picker_open: bool,
    tray: Option<TrayController>,
    window_hidden: bool,
    tab: NavTab,
    last_error: Option<String>,
    status_notice: Option<String>,
    probe_text: String,
    log_status: LogStatus,
    update_status: UpdateStatus,
    update_rx: Option<std::sync::mpsc::Receiver<UpdateCheckResult>>,
    profiles: Vec<CreativeProfile>,
    selected_profile_idx: Option<usize>,
    profile_picker_open: bool,
    profile_filter: String,
    new_profile_name: String,
    eq_presets: Vec<CreativeEqPreset>,
    selected_eq_preset_idx: Option<usize>,
    eq_picker_open: bool,
    eq_filter: String,
    new_eq_name: String,
    available_qualities: Vec<AudioQuality>,
    available_devices: Vec<DeviceInfo>,
    committed_sbx: sbx_win_core::SbxSettings,
    committed_device_ctrl: sbx_win_core::DeviceControlState,
    committed_encoders: sbx_win_core::EncoderState,
    committed_cv: sbx_win_core::CrystalVoiceState,
    committed_dm: sbx_win_core::DirectMonitorState,
    committed_bm: sbx_win_core::BassManagementState,
    committed_cal: sbx_win_core::SpeakerCalibratorState,
    last_local_write: Option<Instant>,
    eq_curve_cache: canvas::Cache,
}

fn build_window_settings(hide_on_boot: bool) -> window::Settings {
    let icon = window::icon::from_rgba(include_bytes!("../assets/icon32.rgba").to_vec(), 32, 32).ok();
    window::Settings {
        size: Size::new(1140.0, 760.0),
        min_size: Some(Size::new(940.0, 620.0)),
        visible: !hide_on_boot || cfg!(not(windows)),
        exit_on_close_request: false,
        icon,
        ..window::Settings::default()
    }
}

pub fn run_gui(
    force_mock: bool,
    start_minimized_arg: bool,
    device_selector: Option<String>,
    mock_model: Option<CardModel>,
) -> iced::Result {
    let settings = load_settings();
    let hide_on_boot = start_minimized_arg;
    let win = build_window_settings(hide_on_boot);

    iced::application(
        move || {
            SbxWinApp::boot(
                force_mock,
                settings.clone(),
                hide_on_boot,
                device_selector.clone(),
                mock_model,
            )
        },
        SbxWinApp::update,
        SbxWinApp::view,
    )
    .title(SbxWinApp::title)
    .theme(SbxWinApp::theme)
    .style(SbxWinApp::window_style)
    .subscription(SbxWinApp::subscription)
    .window(win)
    .exit_on_close_request(false)
    .centered()
    .run()
}

fn meter_tick_stream() -> impl iced::futures::Stream<Item = Message> {
    iced::stream::channel(8, async |mut tx| {
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_millis(60));
                if let Err(err) = tx.try_send(Message::Tick)
                    && err.is_disconnected()
                {
                    break;
                }
            }
        });
        std::future::pending::<()>().await;
    })
}

fn sanitize_stem(raw_name: &str) -> String {
    raw_name
        .trim()
        .chars()
        .take(64)
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim_matches('_')
        .to_string()
}

fn build_tray_state(
    dark_theme: bool,
    lang: Lang,
    state: &Ae7State,
    profiles: &[CreativeProfile],
    selected_profile_idx: Option<usize>,
) -> TrayMenuState {
    let t = i18n::text(lang);
    TrayMenuState {
        dark_theme,
        lbl_show_hide: t.tray_show_hide.to_string(),
        lbl_output_spk: t.tray_out_spk.to_string(),
        lbl_output_hp: t.tray_out_hp.to_string(),
        lbl_mute: t.tray_mute.to_string(),
        lbl_quit: t.tray_quit.to_string(),
        output_mode: state.output_mode,
        is_direct: state.direct_mode.is_direct(),
        scout_enabled: state.sbx.scout_enabled,
        muted: state.muted,
        profile_names: profiles.iter().map(CreativeProfile::display_name).collect(),
        active_profile_index: selected_profile_idx,
    }
}

impl SbxWinApp {
    fn boot(
        force_mock: bool,
        mut settings: AppSettings,
        hide_on_boot: bool,
        device_selector: Option<String>,
        mock_model: Option<CardModel>,
    ) -> Self {
        let mut last_error = None;
        #[cfg_attr(not(windows), allow(unused_mut))]
        let mut no_device_dialog = None;
        #[cfg_attr(not(windows), allow(unused_mut))]
        let mut no_device_mode = false;
        let sim_model = mock_model.unwrap_or(CardModel::Ae7);
        let mut backend: Box<dyn Ae7Backend> = if force_mock {
            Box::new(MockBackend::with_model(sim_model))
        } else {
            #[cfg(windows)]
            {
                match sbx_win_core::win::WinAe7Backend::open_with_selector(device_selector.as_deref()) {
                    Ok(b) => Box::new(b),
                    Err(sbx_win_core::BackendError::DeviceNotFound(detail)) => {
                        let seen_endpoints =
                            sbx_win_core::win::WinAe7Backend::list_unmatched_render_names();
                        eprintln!(
                            "[sbx-command-win] No supported card found ({detail}); showing dialog."
                        );
                        no_device_dialog = Some(NoDeviceDialog {
                            detail,
                            seen_endpoints,
                            selector: device_selector.clone(),
                            retry_count: 0,
                            last_retry_failed: false,
                            copied_diag: false,
                        });
                        no_device_mode = true;
                        Box::new(MockBackend::with_model(sim_model))
                    }
                    Err(e) => {
                        eprintln!("[sbx-command-win] Live backend unavailable ({e}); falling back to mock.");
                        last_error = Some(e.to_string());
                        Box::new(MockBackend::with_model(sim_model))
                    }
                }
            }
            #[cfg(not(windows))]
            {
                Box::new(MockBackend::with_model(sim_model))
            }
        };

        #[cfg(windows)]
        let available_devices = if force_mock {
            Vec::new()
        } else {
            sbx_win_core::win::WinAe7Backend::list_devices().unwrap_or_default()
        };
        #[cfg(not(windows))]
        let available_devices: Vec<DeviceInfo> = Vec::new();

        let state = match backend.snapshot() {
            Ok(s) => s,
            Err(e) => {
                last_error = Some(e.to_string());
                Ae7State::default()
            }
        };

        let product_hints = state.card_model.product_dirs();
        let profiles = load_available_profiles(product_hints);
        let selected_profile_idx = settings
            .active_profile_id
            .as_deref()
            .and_then(|id| profiles.iter().position(|p| p.id.eq_ignore_ascii_case(id)))
            .or(if profiles.is_empty() { None } else { Some(0) });

        let eq_presets = load_available_eq_presets(product_hints);
        let selected_eq_preset_idx = eq_presets
            .iter()
            .position(|p| p.id.eq_ignore_ascii_case("Flat"))
            .or(if eq_presets.is_empty() { None } else { Some(0) });
        let available_qualities = backend.supported_qualities();

        let lang = settings.lang.resolve();
        let dark_now = match settings.theme {
            ThemePreference::Dark => true,
            ThemePreference::Light => false,
            ThemePreference::System => detect_system_dark(),
        };
        let initial_tray_state =
            build_tray_state(dark_now, lang, &state, &profiles, selected_profile_idx);
        let hotkey_draft = settings.hotkeys.clone();
        let tray = TrayController::start(
            settings.hotkeys_enabled,
            settings.hotkeys.clone(),
            initial_tray_state,
        );
        if tray.is_none() && hide_on_boot {
            settings.start_minimized = false;
        }
        let window_hidden = tray.is_some() && hide_on_boot;

        let committed_sbx = state.sbx.clone();
        let committed_device_ctrl = state.device_ctrl.clone();
        let committed_encoders = state.encoders.clone();
        let committed_cv = state.crystal_voice.clone();
        let committed_dm = state.direct_monitor.clone();
        let committed_bm = state.bass_mgmt.clone();
        let committed_cal = state.speaker_cal.clone();
        Self {
            backend,
            state,
            settings,
            device_selector,
            no_device_dialog,
            no_device_mode,
            hotkey_draft,
            new_rule_exe: String::new(),
            active_rule_exe: None,
            base_profile_before_rule: None,
            tick_counter: 0,
            system_dark: None,
            lang,
            theme_picker_open: false,
            lang_picker_open: false,
            tray,
            window_hidden,
            tab: NavTab::Playback,
            last_error,
            status_notice: None,
            probe_text: String::new(),
            log_status: LogStatus::Empty,
            update_status: UpdateStatus::Idle,
            update_rx: None,
            profiles,
            selected_profile_idx,
            profile_picker_open: false,
            profile_filter: String::new(),
            new_profile_name: String::new(),
            eq_presets,
            selected_eq_preset_idx,
            eq_picker_open: false,
            eq_filter: String::new(),
            new_eq_name: String::new(),
            available_qualities,
            available_devices,
            committed_sbx,
            committed_device_ctrl,
            committed_encoders,
            committed_cv,
            committed_dm,
            committed_bm,
            committed_cal,
            last_local_write: None,
            eq_curve_cache: canvas::Cache::new(),
        }
    }

    fn is_dark(&self) -> bool {
        match self.settings.theme {
            ThemePreference::Dark => true,
            ThemePreference::Light => false,
            ThemePreference::System => self.system_dark.unwrap_or_else(detect_system_dark),
        }
    }

    fn title(&self) -> String {
        if self.no_device_dialog.is_some() {
            format!("sbx-command-win — {}", i18n::text(self.lang).no_dev_title)
        } else {
            format!("sbx-command-win — {}", self.state.endpoint_name)
        }
    }

    fn theme(&self) -> Theme {
        if self.is_dark() {
            Theme::Dark
        } else {
            Theme::Light
        }
    }

    fn window_style(&self, _theme: &Theme) -> iced::theme::Style {
        let pal = Palette::for_mode(self.is_dark());
        iced::theme::Style {
            background_color: pal.bg,
            text_color: pal.text_primary,
        }
    }

    fn subscription(&self) -> Subscription<Message> {
        Subscription::batch(vec![
            Subscription::run(meter_tick_stream),
            window::close_requests().map(Message::CloseRequested),
            iced::system::theme_changes().map(Message::SystemThemeChanged),
        ])
    }

    fn sync_tray(&self) {
        if let Some(tray) = &self.tray {
            tray.update_state(build_tray_state(
                self.is_dark(),
                self.lang,
                &self.state,
                &self.profiles,
                self.selected_profile_idx,
            ));
        }
    }

    fn refresh_snapshot(&mut self) {
        self.refresh_snapshot_inner(false);
    }

    fn refresh_snapshot_inner(&mut self, force_qualities: bool) {
        match self.backend.snapshot() {
            Ok(s) => {
                let format_changed = self.state.direct_mode != s.direct_mode
                    || self.state.mix_format.channels != s.mix_format.channels
                    || self.state.mix_format.channel_mask != s.mix_format.channel_mask;
                self.state = s;
                self.committed_sbx = self.state.sbx.clone();
                self.committed_device_ctrl = self.state.device_ctrl.clone();
                self.committed_encoders = self.state.encoders.clone();
                self.committed_cv = self.state.crystal_voice.clone();
                self.committed_dm = self.state.direct_monitor.clone();
                self.committed_bm = self.state.bass_mgmt.clone();
                self.committed_cal = self.state.speaker_cal.clone();
                if force_qualities || format_changed || self.available_qualities.is_empty() {
                    self.available_qualities = self.backend.supported_qualities();
                }
                self.last_error = None;
                self.eq_curve_cache.clear();
                self.sync_tray();
            }
            Err(e) => self.last_error = Some(e.to_string()),
        }
    }

    fn mark_local_write(&mut self) {
        self.last_local_write = Some(Instant::now());
        self.last_error = None;
    }

    fn commit_sbx(&mut self) {
        match self.backend.apply_sbx_delta(&self.committed_sbx, &self.state.sbx) {
            Ok(()) => {
                self.committed_sbx = self.state.sbx.clone();
                self.mark_local_write();
                self.sync_tray();
            }
            Err(e) => {
                self.state.sbx = self.committed_sbx.clone();
                self.last_error = Some(e.to_string());
            }
        }
    }

    fn commit_eq(&mut self) {
        if let Err(e) = self.backend.apply_eq(&self.state.eq) {
            self.last_error = Some(e.to_string());
        } else {
            self.mark_local_write();
            self.eq_curve_cache.clear();
        }
    }

    fn commit_device_ctrl(&mut self) {
        match self
            .backend
            .apply_device_ctrl(&self.committed_device_ctrl, &self.state.device_ctrl)
        {
            Ok(()) => {
                self.committed_device_ctrl = self.state.device_ctrl.clone();
                self.mark_local_write();
            }
            Err(e) => {
                self.state.device_ctrl = self.committed_device_ctrl.clone();
                self.last_error = Some(e.to_string());
            }
        }
    }

    fn commit_encoders(&mut self) {
        match self
            .backend
            .apply_encoders(&self.committed_encoders, &self.state.encoders)
        {
            Ok(()) => {
                self.committed_encoders = self.state.encoders.clone();
                self.mark_local_write();
            }
            Err(e) => {
                self.state.encoders = self.committed_encoders.clone();
                self.last_error = Some(e.to_string());
            }
        }
    }

    fn commit_direct_monitor(&mut self) {
        if let Err(e) = self.backend.apply_direct_monitor(&self.state.direct_monitor) {
            self.state.direct_monitor = self.committed_dm.clone();
            self.last_error = Some(e.to_string());
        } else {
            self.committed_dm = self.state.direct_monitor.clone();
            self.mark_local_write();
        }
    }

    fn commit_crystal_voice(&mut self) {
        match self
            .backend
            .apply_crystal_voice(&self.committed_cv, &self.state.crystal_voice)
        {
            Ok(()) => {
                self.committed_cv = self.state.crystal_voice.clone();
                self.mark_local_write();
            }
            Err(e) => {
                self.state.crystal_voice = self.committed_cv.clone();
                self.last_error = Some(e.to_string());
            }
        }
    }

    fn commit_bass_mgmt(&mut self) {
        if let Err(e) = self.backend.apply_bass_mgmt(&self.state.bass_mgmt) {
            self.state.bass_mgmt = self.committed_bm.clone();
            self.last_error = Some(e.to_string());
        } else {
            self.committed_bm = self.state.bass_mgmt.clone();
            self.mark_local_write();
        }
    }

    fn commit_speaker_cal(&mut self) {
        if let Err(e) = self.backend.apply_speaker_cal(&self.state.speaker_cal) {
            self.state.speaker_cal = self.committed_cal.clone();
            self.last_error = Some(e.to_string());
        } else {
            self.committed_cal = self.state.speaker_cal.clone();
            self.mark_local_write();
        }
    }

    fn apply_profile_by_idx(&mut self, idx: usize) {
        let Some(profile) = self.profiles.get(idx).cloned() else {
            return;
        };
        let Some(sbx) = profile.to_sbx_settings(self.state.output_mode) else {
            return;
        };
        match self.backend.apply_sbx(&sbx) {
            Ok(()) => {
                self.state.sbx = sbx.clone();
                self.committed_sbx = sbx;
                self.mark_local_write();
                self.selected_profile_idx = Some(idx);
                self.settings.active_profile_id = Some(profile.id.clone());
                save_settings(&self.settings);
                self.status_notice = Some(format!(
                    "{}: {}",
                    i18n::text(self.lang).sbx_profile_active,
                    profile.display_name()
                ));
                self.sync_tray();
            }
            Err(e) => self.last_error = Some(e.to_string()),
        }
    }

    fn poll_app_rules(&mut self) {
        if !self.settings.app_rules.iter().any(|r| r.enabled) {
            return;
        }
        let Some(exe) = foreground::active_foreground_exe() else {
            return;
        };
        let matched = self
            .settings
            .app_rules
            .iter()
            .find(|r| r.enabled && r.exe_name.eq_ignore_ascii_case(&exe))
            .cloned();

        if let Some(rule) = matched {
            if self.active_rule_exe.as_deref() == Some(rule.exe_name.as_str()) {
                return;
            }
            if self.active_rule_exe.is_none() {
                self.base_profile_before_rule = self.settings.active_profile_id.clone();
            }
            self.active_rule_exe = Some(rule.exe_name.clone());
            if let Some(out) = rule.output_mode
                && self.state.caps.has_output_select
            {
                let _ = self.backend.set_output_mode(out);
            }
            if let Some(dm) = rule.direct_mode
                && self.state.caps.has_direct_mode
            {
                let _ = self.backend.set_direct_mode(dm);
            }
            self.refresh_snapshot();
            if let Some(idx) = self
                .profiles
                .iter()
                .position(|p| p.id.eq_ignore_ascii_case(&rule.profile_id))
                && !self.state.direct_mode.effects_locked()
            {
                self.apply_profile_by_idx(idx);
            }
        } else if self.active_rule_exe.take().is_some()
            && let Some(prev_id) = self.base_profile_before_rule.take()
            && let Some(idx) = self
                .profiles
                .iter()
                .position(|p| p.id.eq_ignore_ascii_case(&prev_id))
            && !self.state.direct_mode.effects_locked()
        {
            self.apply_profile_by_idx(idx);
        }
    }

    fn set_window_visible(&mut self, show: bool) -> Task<Message> {
        self.window_hidden = !show;
        window::oldest().and_then(move |id| {
            if show {
                Task::batch(vec![
                    window::set_mode(id, window::Mode::Windowed),
                    window::gain_focus(id),
                ])
            } else {
                window::set_mode(id, window::Mode::Hidden)
            }
        })
    }

    fn handle_tray_command(&mut self, cmd: TrayCommand) -> Task<Message> {
        match cmd {
            TrayCommand::ToggleWindow => self.set_window_visible(self.window_hidden),
            TrayCommand::ShowWindow => self.set_window_visible(true),
            TrayCommand::SetOutput(out) => {
                if let Err(e) = self.backend.set_output_mode(out) {
                    self.last_error = Some(e.to_string());
                } else {
                    self.refresh_snapshot();
                }
                Task::none()
            }
            TrayCommand::ToggleOutput => {
                let next = match self.state.output_mode {
                    OutputMode::Speakers => OutputMode::Headphones,
                    OutputMode::Headphones => OutputMode::Speakers,
                };
                if let Err(e) = self.backend.set_output_mode(next) {
                    self.last_error = Some(e.to_string());
                } else {
                    self.refresh_snapshot();
                }
                Task::none()
            }
            TrayCommand::ToggleDirectMode => {
                let next = if self.state.direct_mode.is_direct() {
                    DirectModeState::DspMode
                } else {
                    DirectModeState::DirectMode
                };
                if let Err(e) = self.backend.set_direct_mode(next) {
                    self.last_error = Some(e.to_string());
                } else {
                    self.refresh_snapshot();
                }
                Task::none()
            }
            TrayCommand::ToggleScout => {
                let next = !self.state.sbx.scout_enabled;
                if let Err(e) = self.backend.set_scout_mode(next) {
                    self.last_error = Some(e.to_string());
                } else {
                    self.state.sbx.scout_enabled = next;
                    self.committed_sbx.scout_enabled = next;
                    self.mark_local_write();
                    self.sync_tray();
                }
                Task::none()
            }
            TrayCommand::ToggleMute => {
                let next = !self.state.muted;
                if let Err(e) = self.backend.set_mute(next) {
                    self.last_error = Some(e.to_string());
                } else {
                    self.state.muted = next;
                    self.sync_tray();
                }
                Task::none()
            }
            TrayCommand::CycleProfile => {
                if !self.profiles.is_empty() {
                    let next = self
                        .selected_profile_idx
                        .map(|i| (i + 1) % self.profiles.len())
                        .unwrap_or(0);
                    self.apply_profile_by_idx(next);
                }
                Task::none()
            }
            TrayCommand::ApplyProfileIndex(idx) => {
                self.apply_profile_by_idx(idx);
                Task::none()
            }
            TrayCommand::Quit => {
                self.tray.take();
                iced::exit()
            }
        }
    }

    #[cfg(windows)]
    fn reload_presets_for_active_model(&mut self) {
        let hints = self.state.card_model.product_dirs();
        self.profiles = load_available_profiles(hints);
        self.selected_profile_idx = self
            .settings
            .active_profile_id
            .as_deref()
            .and_then(|pid| self.profiles.iter().position(|p| p.id.eq_ignore_ascii_case(pid)))
            .or(if self.profiles.is_empty() { None } else { Some(0) });
        self.eq_presets = load_available_eq_presets(hints);
        self.selected_eq_preset_idx = self
            .eq_presets
            .iter()
            .position(|p| p.id.eq_ignore_ascii_case("Flat"))
            .or(if self.eq_presets.is_empty() { None } else { Some(0) });
    }

    #[cfg(windows)]
    fn try_attach_live_backend(&mut self) -> Result<(), sbx_win_core::BackendError> {
        let new_backend =
            sbx_win_core::win::WinAe7Backend::open_with_selector(self.device_selector.as_deref())?;
        self.backend = Box::new(new_backend);
        self.available_devices = sbx_win_core::win::WinAe7Backend::list_devices().unwrap_or_default();
        self.refresh_snapshot_inner(true);
        self.reload_presets_for_active_model();
        self.profile_picker_open = false;
        self.eq_picker_open = false;
        self.profile_filter.clear();
        self.eq_filter.clear();
        self.no_device_dialog = None;
        self.no_device_mode = false;
        self.last_error = None;
        self.sync_tray();
        Ok(())
    }

    fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::SelectTab(tab) => self.tab = tab,
            Message::ToggleThemePicker => {
                self.theme_picker_open = !self.theme_picker_open;
                if self.theme_picker_open {
                    self.lang_picker_open = false;
                }
            }
            Message::SelectTheme(pref) => {
                self.settings.theme = pref;
                self.theme_picker_open = false;
                save_settings(&self.settings);
                self.eq_curve_cache.clear();
                self.sync_tray();
            }
            Message::SystemThemeChanged(mode) => {
                self.system_dark = match mode {
                    iced::theme::Mode::Dark => Some(true),
                    iced::theme::Mode::Light => Some(false),
                    iced::theme::Mode::None => None,
                };
                self.eq_curve_cache.clear();
                self.sync_tray();
            }
            Message::ToggleLangPicker => {
                self.lang_picker_open = !self.lang_picker_open;
                if self.lang_picker_open {
                    self.theme_picker_open = false;
                }
            }
            Message::SelectLang(pref) => {
                self.settings.lang = pref;
                self.lang = pref.resolve();
                self.lang_picker_open = false;
                save_settings(&self.settings);
                self.sync_tray();
            }
            Message::SelectDevice(id) => {
                if id == self.state.endpoint_id {
                    return Task::none();
                }
                #[cfg(windows)]
                {
                    if self.backend.kind() == BackendKind::Mock {
                        return Task::none();
                    }
                    match sbx_win_core::win::WinAe7Backend::open_with_selector(Some(&id)) {
                        Ok(new_backend) => {
                            self.backend = Box::new(new_backend);
                            self.refresh_snapshot_inner(true);
                            self.reload_presets_for_active_model();
                            self.profile_picker_open = false;
                            self.eq_picker_open = false;
                            self.profile_filter.clear();
                            self.eq_filter.clear();
                            self.status_notice = Some(self.state.card_model.display_name().to_string());
                            self.sync_tray();
                        }
                        Err(e) => self.last_error = Some(e.to_string()),
                    }
                }
                #[cfg(not(windows))]
                {
                    let _ = id;
                }
            }
            Message::Refresh => {
                #[cfg(windows)]
                if self.no_device_mode && self.try_attach_live_backend().is_ok() {
                    return Task::none();
                }
                self.refresh_snapshot_inner(true);
            }
            Message::Tick => {
                self.tick_counter = self.tick_counter.wrapping_add(1);
                let mut tasks = Vec::new();
                while let Some(cmd) = self.tray.as_ref().and_then(|t| t.try_recv()) {
                    tasks.push(self.handle_tray_command(cmd));
                }
                if self.tray.as_ref().is_some_and(|t| !t.is_alive()) {
                    self.tray.take();
                    if self.window_hidden {
                        tasks.push(self.set_window_visible(true));
                    }
                }
                let debounce_ok = self
                    .last_local_write
                    .map(|t| t.elapsed() >= Duration::from_millis(250))
                    .unwrap_or(true);
                if debounce_ok && self.backend.take_dirty_flag() {
                    self.refresh_snapshot();
                }
                if self.tick_counter % 25 == 0 {
                    self.poll_app_rules();
                }
                if let Some(rx) = &self.update_rx {
                    match rx.try_recv() {
                        Ok(res) => {
                            self.update_status = match res {
                                UpdateCheckResult::UpToDate(tag) => UpdateStatus::UpToDate(tag),
                                UpdateCheckResult::UpdateAvailable { latest, url } => {
                                    UpdateStatus::Available { latest, url }
                                }
                                UpdateCheckResult::Failed(err) => UpdateStatus::Failed(err),
                            };
                            self.update_rx = None;
                        }
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            self.update_status =
                                UpdateStatus::Failed("Update check stopped unexpectedly".to_string());
                            self.update_rx = None;
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => {}
                    }
                }
                if !self.window_hidden
                    && let Ok(peak) = self.backend.peak_level()
                {
                    self.state.peak_level = peak.clamp(0.0, 1.0);
                }
                return Task::batch(tasks);
            }
            Message::CloseRequested(id) => {
                if self.settings.minimize_to_tray && self.tray.is_some() {
                    self.window_hidden = true;
                    return window::set_mode(id, window::Mode::Hidden);
                }
                self.tray.take();
                return iced::exit();
            }
            Message::VolumeChanged(v) => {
                let clamped = v.clamp(0.0, 1.0);
                if let Err(e) = self.backend.set_volume(clamped) {
                    self.last_error = Some(e.to_string());
                } else {
                    self.state.volume_scalar = clamped;
                    self.last_error = None;
                }
            }
            Message::ToggleMute => {
                let next = !self.state.muted;
                if let Err(e) = self.backend.set_mute(next) {
                    self.last_error = Some(e.to_string());
                } else {
                    self.state.muted = next;
                    self.last_error = None;
                    self.sync_tray();
                }
            }
            Message::SetDirectMode(mode) => {
                if let Err(e) = self.backend.set_direct_mode(mode) {
                    self.last_error = Some(e.to_string());
                } else {
                    self.refresh_snapshot();
                }
            }
            Message::SetSpeakerConfig(mask) => {
                if let Err(e) = self.backend.set_speaker_config(mask) {
                    self.last_error = Some(e.to_string());
                } else {
                    self.refresh_snapshot();
                }
            }
            Message::SetOutput(out) => {
                if let Err(e) = self.backend.set_output_mode(out) {
                    self.last_error = Some(e.to_string());
                } else {
                    self.refresh_snapshot();
                }
            }
            Message::SetGain(gain) => {
                if let Err(e) = self.backend.set_headphone_gain(gain) {
                    self.last_error = Some(e.to_string());
                } else {
                    self.refresh_snapshot();
                }
            }
            Message::SetFilter(filter) => {
                if let Err(e) = self.backend.set_dac_filter(filter) {
                    self.last_error = Some(e.to_string());
                } else {
                    self.refresh_snapshot();
                }
            }
            Message::AudioQualitySelected(q) => {
                if let Err(e) = self.backend.set_audio_quality(q) {
                    self.last_error = Some(e.to_string());
                } else {
                    self.refresh_snapshot();
                }
            }
            // Device Control & Encoders
            Message::DeviceCtrlChanged(field) => {
                match field {
                    DeviceCtrlField::Led(v) => self.state.device_ctrl.led_enabled = v,
                    DeviceCtrlField::HpJackMute(v) => self.state.device_ctrl.hp_jack_mute_speaker = v,
                    DeviceCtrlField::HpJackOptimize(v) => self.state.device_ctrl.hp_jack_optimize_hp = v,
                    DeviceCtrlField::RetainHpLoad(v) => self.state.device_ctrl.retain_hp_load = v,
                    DeviceCtrlField::SpdifSource(v) => self.state.device_ctrl.spdif_out_source = v,
                }
                self.commit_device_ctrl();
            }
            Message::DtsEnabled(v) => {
                self.state.encoders.dts_enabled = v;
                self.commit_encoders();
            }
            Message::DtsNeoPcEnabled(v) => {
                self.state.encoders.dts_neo_pc_enabled = v;
                self.commit_encoders();
            }
            Message::DtsNeoPcMode(m) => {
                self.state.encoders.dts_neo_pc_mode = m.min(1);
                self.commit_encoders();
            }
            Message::DtsNeoPcLevel(db) => {
                self.state.encoders.dts_neo_pc_level_db = db.round().clamp(-63.0, 0.0);
            }
            Message::DdlEnabled(v) => {
                self.state.encoders.ddl_enabled = v;
                self.commit_encoders();
            }
            Message::CommitEncoders => self.commit_encoders(),
            // SBX & Scout
            Message::SbxMasterToggled(on) => match self.backend.set_sbx_master(on) {
                Ok(()) => {
                    self.state.sbx.master_enabled = on;
                    self.committed_sbx.master_enabled = on;
                    self.mark_local_write();
                    self.sync_tray();
                }
                Err(e) => self.last_error = Some(e.to_string()),
            },
            Message::ScoutToggled(on) => match self.backend.set_scout_mode(on) {
                Ok(()) => {
                    self.state.sbx.scout_enabled = on;
                    self.committed_sbx.scout_enabled = on;
                    self.mark_local_write();
                    self.sync_tray();
                }
                Err(e) => self.last_error = Some(e.to_string()),
            },
            Message::SurroundToggled(on) => {
                self.state.sbx.surround_enabled = on;
                self.commit_sbx();
            }
            Message::SurroundLevel(v) => self.state.sbx.surround_level = v.clamp(0.0, 1.0),
            Message::CrystalizerToggled(on) => {
                self.state.sbx.crystalizer_enabled = on;
                self.commit_sbx();
            }
            Message::CrystalizerLevel(v) => self.state.sbx.crystalizer_level = v.clamp(0.0, 1.0),
            Message::BassToggled(on) => {
                self.state.sbx.bass_enabled = on;
                self.commit_sbx();
            }
            Message::BassLevel(v) => self.state.sbx.bass_level = v.clamp(0.0, 1.0),
            Message::BassXover(hz) => self.state.sbx.bass_xover_hz = hz.clamp(10.0, 1000.0),
            Message::SvmToggled(on) => {
                self.state.sbx.svm_enabled = on;
                self.commit_sbx();
            }
            Message::SvmLevel(v) => self.state.sbx.svm_level = v.clamp(0.0, 1.0),
            Message::SvmMode(mode) => {
                self.state.sbx.svm_mode = mode.min(2);
                self.commit_sbx();
            }
            Message::DialogPlusToggled(on) => {
                self.state.sbx.dialog_plus_enabled = on;
                self.commit_sbx();
            }
            Message::DialogPlusLevel(v) => self.state.sbx.dialog_plus_level = v.clamp(0.0, 1.0),
            Message::CommitSbx => self.commit_sbx(),
            Message::ProfileSelected(name) => {
                self.selected_profile_idx =
                    self.profiles.iter().position(|p| p.display_name() == name);
                self.profile_picker_open = false;
            }
            Message::ToggleProfilePicker => self.profile_picker_open = !self.profile_picker_open,
            Message::ProfileFilterChanged(s) => self.profile_filter = s,
            Message::ApplySelectedProfile => {
                if let Some(idx) = self.selected_profile_idx {
                    self.apply_profile_by_idx(idx);
                }
            }
            Message::NewProfileNameChanged(s) => self.new_profile_name = s,
            Message::SaveCustomProfile => {
                let raw_name = self.new_profile_name.trim();
                let safe_id = sanitize_stem(raw_name);
                if raw_name.is_empty() || !is_safe_stem(&safe_id) {
                    self.last_error = Some("Enter a valid profile name (A-Z, 0-9, '-' or '_').".to_string());
                } else if self
                    .profiles
                    .iter()
                    .any(|p| p.id.eq_ignore_ascii_case(&safe_id) && p.name != raw_name)
                {
                    self.last_error = Some("Profile filename collision — choose another name.".to_string());
                } else {
                    let profile = CreativeProfile::from_sbx(&safe_id, raw_name, &self.state.sbx);
                    let path = user_profiles_dir().join(format!("{safe_id}.json"));
                    match save_profile(&path, &profile) {
                        Ok(()) => {
                            self.new_profile_name.clear();
                            self.profiles = load_available_profiles(self.state.card_model.product_dirs());
                            self.selected_profile_idx = self.profiles.iter().position(|p| p.id == safe_id);
                            self.settings.active_profile_id = Some(safe_id);
                            save_settings(&self.settings);
                            self.status_notice = Some(path.display().to_string());
                            self.last_error = None;
                            self.sync_tray();
                        }
                        Err(e) => self.last_error = Some(format!("Save failed: {e}")),
                    }
                }
            }
            Message::DeleteSelectedProfile => {
                if let Some(idx) = self.selected_profile_idx
                    && let Some(p) = self.profiles.get(idx)
                {
                    let id = p.id.clone();
                    match delete_user_json(&user_profiles_dir(), &id) {
                        Ok(()) => {
                            self.profiles = load_available_profiles(self.state.card_model.product_dirs());
                            self.selected_profile_idx = (!self.profiles.is_empty()).then_some(0);
                            self.status_notice = Some(format!("Deleted: {id}"));
                            self.last_error = None;
                            self.sync_tray();
                        }
                        Err(e) => self.last_error = Some(format!("Delete failed: {e}")),
                    }
                }
            }
            Message::ImportProfile => {
                if let Ok(Some(path)) = pick_open_json_path("Import SBX Profile") {
                    match load_profile(&path) {
                        Ok(profile) => {
                            let safe_id = sanitize_stem(&profile.id);
                            if !is_safe_stem(&safe_id) {
                                self.last_error = Some("Invalid profile ID in imported file.".to_string());
                            } else if self
                                .profiles
                                .iter()
                                .any(|p| p.id.eq_ignore_ascii_case(&safe_id))
                            {
                                self.last_error = Some(format!(
                                    "Profile '{safe_id}' already exists — delete or rename it before importing."
                                ));
                            } else {
                                let dest = user_profiles_dir().join(format!("{safe_id}.json"));
                                let mut imported = profile;
                                imported.id = safe_id.clone();
                                match save_profile(&dest, &imported) {
                                    Ok(()) => {
                                        self.profiles = load_available_profiles(self.state.card_model.product_dirs());
                                        self.selected_profile_idx =
                                            self.profiles.iter().position(|p| p.id == safe_id);
                                        self.status_notice = Some(dest.display().to_string());
                                        self.last_error = None;
                                        self.sync_tray();
                                    }
                                    Err(e) => self.last_error = Some(format!("Import save failed: {e}")),
                                }
                            }
                        }
                        Err(e) => self.last_error = Some(format!("Import failed: {e}")),
                    }
                }
            }
            Message::ExportProfile => {
                if let Some(idx) = self.selected_profile_idx
                    && let Some(p) = self.profiles.get(idx)
                {
                    let def_name = format!("{}.json", sanitize_stem(&p.id));
                    if let Ok(Some(path)) = pick_save_json_path("Export SBX Profile", &def_name) {
                        match save_profile(&path, p) {
                            Ok(()) => {
                                self.status_notice = Some(path.display().to_string());
                                self.last_error = None;
                            }
                            Err(e) => self.last_error = Some(format!("Export failed: {e}")),
                        }
                    }
                }
            }
            // Equalizer
            Message::EqToggled(on) => {
                self.state.eq.enabled = on;
                self.eq_curve_cache.clear();
                self.commit_eq();
            }
            Message::EqPresetSelected(name) => {
                self.selected_eq_preset_idx =
                    self.eq_presets.iter().position(|p| p.display_name() == name);
                self.eq_picker_open = false;
            }
            Message::ToggleEqPicker => self.eq_picker_open = !self.eq_picker_open,
            Message::EqFilterChanged(s) => self.eq_filter = s,
            Message::ApplyEqPreset => {
                if let Some(idx) = self.selected_eq_preset_idx
                    && let Some(preset) = self.eq_presets.get(idx)
                    && let Some(eq) = preset.to_eq_state(self.state.output_mode)
                {
                    let mut next = eq;
                    next.enabled = self.state.eq.enabled;
                    self.state.eq = next;
                    self.eq_curve_cache.clear();
                    self.commit_eq();
                }
            }
            Message::NewEqNameChanged(s) => self.new_eq_name = s,
            Message::SaveCustomEqPreset => {
                let raw_name = self.new_eq_name.trim();
                let safe_id = sanitize_stem(raw_name);
                if raw_name.is_empty() || !is_safe_stem(&safe_id) {
                    self.last_error = Some("Enter a valid EQ preset name (A-Z, 0-9, '-' or '_').".to_string());
                } else if self
                    .eq_presets
                    .iter()
                    .any(|p| p.id.eq_ignore_ascii_case(&safe_id) && p.name != raw_name)
                {
                    self.last_error = Some("EQ preset filename collision — choose another name.".to_string());
                } else {
                    let preset = CreativeEqPreset::from_eq_state(&safe_id, raw_name, &self.state.eq);
                    let path = user_eq_presets_dir().join(format!("{safe_id}.json"));
                    match save_eq_preset(&path, &preset) {
                        Ok(()) => {
                            self.new_eq_name.clear();
                            self.eq_presets =
                                load_available_eq_presets(self.state.card_model.product_dirs());
                            self.selected_eq_preset_idx =
                                self.eq_presets.iter().position(|p| p.id == safe_id);
                            self.status_notice = Some(path.display().to_string());
                            self.last_error = None;
                        }
                        Err(e) => self.last_error = Some(format!("Save failed: {e}")),
                    }
                }
            }
            Message::DeleteSelectedEqPreset => {
                if let Some(idx) = self.selected_eq_preset_idx
                    && let Some(p) = self.eq_presets.get(idx)
                {
                    let id = p.id.clone();
                    match delete_user_json(&user_eq_presets_dir(), &id) {
                        Ok(()) => {
                            self.eq_presets =
                                load_available_eq_presets(self.state.card_model.product_dirs());
                            self.selected_eq_preset_idx =
                                (!self.eq_presets.is_empty()).then_some(0);
                            self.status_notice = Some(format!("Deleted EQ: {id}"));
                            self.last_error = None;
                        }
                        Err(e) => self.last_error = Some(format!("Delete failed: {e}")),
                    }
                }
            }
            Message::ImportEqPreset => {
                if let Ok(Some(path)) = pick_open_json_path("Import EQ Preset") {
                    match load_eq_preset(&path) {
                        Ok(preset) => {
                            let safe_id = sanitize_stem(&preset.id);
                            if !is_safe_stem(&safe_id) {
                                self.last_error = Some("Invalid preset ID in imported file.".to_string());
                            } else if self
                                .eq_presets
                                .iter()
                                .any(|p| p.id.eq_ignore_ascii_case(&safe_id))
                            {
                                self.last_error = Some(format!(
                                    "EQ preset '{safe_id}' already exists — delete or rename it before importing."
                                ));
                            } else {
                                let dest = user_eq_presets_dir().join(format!("{safe_id}.json"));
                                let mut imported = preset;
                                imported.id = safe_id.clone();
                                match save_eq_preset(&dest, &imported) {
                                    Ok(()) => {
                                        self.eq_presets = load_available_eq_presets(
                                            self.state.card_model.product_dirs(),
                                        );
                                        self.selected_eq_preset_idx =
                                            self.eq_presets.iter().position(|p| p.id == safe_id);
                                        self.status_notice = Some(dest.display().to_string());
                                        self.last_error = None;
                                    }
                                    Err(e) => self.last_error = Some(format!("Import save failed: {e}")),
                                }
                            }
                        }
                        Err(e) => self.last_error = Some(format!("Import failed: {e}")),
                    }
                }
            }
            Message::ExportEqPreset => {
                if let Some(idx) = self.selected_eq_preset_idx
                    && let Some(p) = self.eq_presets.get(idx)
                {
                    let def_name = format!("{}.json", sanitize_stem(&p.id));
                    if let Ok(Some(path)) = pick_save_json_path("Export EQ Preset", &def_name) {
                        match save_eq_preset(&path, p) {
                            Ok(()) => {
                                self.status_notice = Some(path.display().to_string());
                                self.last_error = None;
                            }
                            Err(e) => self.last_error = Some(format!("Export failed: {e}")),
                        }
                    }
                }
            }
            Message::EqPreampChanged(db) => {
                self.state.eq.preamp_db = db.round().clamp(-12.0, 12.0);
                self.eq_curve_cache.clear();
            }
            Message::EqBandChanged(idx, db) => {
                if idx < 10 {
                    self.state.eq.bands_db[idx] = db.round().clamp(-24.0, 24.0);
                    self.eq_curve_cache.clear();
                }
            }
            Message::ResetEqFlat => {
                self.state.eq = EqState {
                    enabled: self.state.eq.enabled,
                    preset_name: "Flat".to_string(),
                    preamp_db: 0.0,
                    bands_db: [0.0; 10],
                };
                self.eq_curve_cache.clear();
                self.commit_eq();
            }
            Message::CommitEq => self.commit_eq(),
            // Recording / CrystalVoice
            Message::DirectMonitorChanged(field) => {
                match field {
                    DirectMonitorField::LineIn1(v) => self.state.direct_monitor.line_in1 = v,
                    DirectMonitorField::Mic1(v) => self.state.direct_monitor.mic1 = v,
                    DirectMonitorField::FpMic1(v) => self.state.direct_monitor.fp_mic1 = v,
                    DirectMonitorField::FpAux1(v) => self.state.direct_monitor.fp_aux1 = v,
                    DirectMonitorField::LineIn2(v) => self.state.direct_monitor.line_in2 = v,
                    DirectMonitorField::Mic2(v) => self.state.direct_monitor.mic2 = v,
                }
                self.commit_direct_monitor();
            }
            Message::CvMasterToggled(v) => {
                self.state.crystal_voice.master_enabled = v;
                self.commit_crystal_voice();
            }
            Message::CvNrToggled(v) => {
                self.state.crystal_voice.nr_enabled = v;
                self.commit_crystal_voice();
            }
            Message::CvNrStrength(v) => self.state.crystal_voice.nr_strength = v.clamp(0.0, 1.0),
            Message::CvAecToggled(v) => {
                self.state.crystal_voice.aec_enabled = v;
                self.commit_crystal_voice();
            }
            Message::CvAecAutoDelay(v) => {
                self.state.crystal_voice.aec_auto_delay = v;
                self.commit_crystal_voice();
            }
            Message::CvAecDelayMs(v) => self.state.crystal_voice.aec_delay_ms = v.clamp(0.0, 11.66),
            Message::CvMicSvmToggled(v) => {
                self.state.crystal_voice.mic_svm_enabled = v;
                self.commit_crystal_voice();
            }
            Message::CvMicSvmStrength(v) => {
                self.state.crystal_voice.mic_svm_strength = v.clamp(0.0, 1.0);
            }
            Message::CvVoiceFxToggled(v) => {
                self.state.crystal_voice.voice_fx_enabled = v;
                self.commit_crystal_voice();
            }
            Message::CvPitchMod(v) => self.state.crystal_voice.pitch_mod = v.clamp(0.25, 4.0),
            Message::CvFormant1(v) => self.state.crystal_voice.formant1_hz = v.clamp(200.0, 800.0),
            Message::CvFormant2(v) => self.state.crystal_voice.formant2_hz = v.clamp(800.0, 1800.0),
            Message::CvFormant3(v) => self.state.crystal_voice.formant3_hz = v.clamp(1600.0, 2750.0),
            Message::CvEnvelopeMod(v) => self.state.crystal_voice.envelope_mod = v.clamp(0.4, 2.0),
            Message::CvMicEqToggled(v) => {
                self.state.crystal_voice.mic_eq_enabled = v;
                self.commit_crystal_voice();
            }
            Message::CvMicEqBand(i, v) => {
                if i < 8 {
                    self.state.crystal_voice.mic_eq_bands_db[i] = v.round().clamp(-12.0, 12.0);
                }
            }
            Message::CommitCrystalVoice => self.commit_crystal_voice(),
            // Calibration / Bass Management
            Message::BmEnabled(v) => {
                self.state.bass_mgmt.enabled = v;
                self.commit_bass_mgmt();
            }
            Message::BmCrossover(hz) => self.state.bass_mgmt.crossover_hz = hz.clamp(10.0, 1000.0),
            Message::BmSmallFront(v) => {
                self.state.bass_mgmt.small_front = v;
                self.commit_bass_mgmt();
            }
            Message::BmSmallCenter(v) => {
                self.state.bass_mgmt.small_center = v;
                self.commit_bass_mgmt();
            }
            Message::BmSmallRear(v) => {
                self.state.bass_mgmt.small_rear = v;
                self.commit_bass_mgmt();
            }
            Message::BmSmallSide(v) => {
                self.state.bass_mgmt.small_side = v;
                self.commit_bass_mgmt();
            }
            Message::BmSubBoost(v) => {
                self.state.bass_mgmt.subwoofer_boost = v;
                self.commit_bass_mgmt();
            }
            Message::CommitBassMgmt => self.commit_bass_mgmt(),
            Message::CalCenterEq(v) => {
                self.state.speaker_cal.center_eq_enabled = v;
                self.commit_speaker_cal();
            }
            Message::CalLevel(i, db) => {
                if i < 8 {
                    self.state.speaker_cal.channels[i].level_db = db.round().clamp(-20.0, 20.0);
                }
            }
            Message::CalInvert(i, inv) => {
                if i < 8 {
                    self.state.speaker_cal.channels[i].invert = inv;
                    self.commit_speaker_cal();
                }
            }
            Message::CalDelay(i, ms) => {
                if i < 8 {
                    self.state.speaker_cal.channels[i].delay_ms = ms.round().clamp(0.0, 15.0);
                }
            }
            Message::CommitSpeakerCal => self.commit_speaker_cal(),
            // Settings
            Message::ToggleAutostart(on) => match autostart::set_enabled(on, self.settings.start_minimized) {
                Ok(()) => self.last_error = None,
                Err(e) => self.last_error = Some(e),
            },
            Message::ToggleMinimizeToTray(on) => {
                self.settings.minimize_to_tray = on;
                save_settings(&self.settings);
            }
            Message::ToggleStartMinimized(on) => {
                self.settings.start_minimized = on;
                save_settings(&self.settings);
                if autostart::is_enabled() {
                    let _ = autostart::set_enabled(true, on);
                }
            }
            Message::ToggleHotkeys(on) => {
                self.settings.hotkeys_enabled = on;
                save_settings(&self.settings);
                if let Some(tray) = &self.tray {
                    tray.set_hotkeys_enabled(on);
                }
            }
            Message::HotkeyEdited(field, val) => match field {
                HotkeyField::Direct => self.hotkey_draft.direct = val,
                HotkeyField::Output => self.hotkey_draft.output = val,
                HotkeyField::Scout => self.hotkey_draft.scout = val,
                HotkeyField::Mute => self.hotkey_draft.mute = val,
                HotkeyField::Profile => self.hotkey_draft.profile = val,
                HotkeyField::Window => self.hotkey_draft.window = val,
            },
            Message::ApplyHotkeys => {
                let specs = [
                    &self.hotkey_draft.direct,
                    &self.hotkey_draft.output,
                    &self.hotkey_draft.scout,
                    &self.hotkey_draft.mute,
                    &self.hotkey_draft.profile,
                    &self.hotkey_draft.window,
                ];
                if let Some(bad) = specs
                    .iter()
                    .find(|s| !s.trim().is_empty() && parse_hotkey(s).is_none())
                {
                    self.last_error = Some(format!("Invalid hotkey: {bad}"));
                } else {
                    self.settings.hotkeys = self.hotkey_draft.clone();
                    save_settings(&self.settings);
                    if let Some(tray) = &self.tray {
                        tray.update_hotkeys(
                            self.settings.hotkeys_enabled,
                            self.settings.hotkeys.clone(),
                        );
                    }
                    self.status_notice = Some(i18n::text(self.lang).set_hk_apply.to_string());
                    self.last_error = None;
                }
            }
            Message::NewRuleExeChanged(s) => self.new_rule_exe = s,
            Message::AddAppRule => {
                let exe = self.new_rule_exe.trim().to_ascii_lowercase();
                let profile_id = self
                    .selected_profile_idx
                    .and_then(|i| self.profiles.get(i))
                    .map(|p| p.id.clone());
                if exe.is_empty()
                    || !exe.ends_with(".exe")
                    || exe.contains('/')
                    || exe.contains('\\')
                {
                    self.last_error = Some("Enter an executable filename ending in .exe (e.g. cs2.exe).".to_string());
                } else if let Some(pid) = profile_id {
                    self.settings.app_rules.retain(|r| !r.exe_name.eq_ignore_ascii_case(&exe));
                    self.settings.app_rules.push(AppProfileRule {
                        enabled: true,
                        exe_name: exe,
                        profile_id: pid,
                        output_mode: None,
                        direct_mode: None,
                    });
                    self.new_rule_exe.clear();
                    save_settings(&self.settings);
                    self.last_error = None;
                }
            }
            Message::ToggleAppRule(idx, on) => {
                if let Some(rule) = self.settings.app_rules.get_mut(idx) {
                    rule.enabled = on;
                    save_settings(&self.settings);
                }
            }
            Message::DeleteAppRule(idx) => {
                if idx < self.settings.app_rules.len() {
                    self.settings.app_rules.remove(idx);
                    save_settings(&self.settings);
                }
            }
            Message::CollectLogs => self.run_probe(),
            Message::SaveLogsRequested => {
                if !self.probe_text.is_empty() {
                    let title = i18n::text(self.lang).logs_save_btn;
                    match pick_save_log_path(title) {
                        Ok(Some(path)) => {
                            if let Ok(meta) = std::fs::symlink_metadata(&path)
                                && (!meta.file_type().is_file() || meta.file_type().is_symlink())
                            {
                                self.log_status = LogStatus::Failed(
                                    "Refusing to overwrite non-regular file or symlink".to_string(),
                                );
                            } else {
                                match sbx_win_profiles::atomic_write(&path, self.probe_text.as_bytes()) {
                                    Ok(()) => self.log_status = LogStatus::Saved,
                                    Err(e) => self.log_status = LogStatus::Failed(e.to_string()),
                                }
                            }
                        }
                        Ok(None) => {}
                        Err(e) => self.log_status = LogStatus::Failed(e),
                    }
                }
            }
            Message::CopyLogs => {
                if !self.probe_text.is_empty() {
                    self.log_status = LogStatus::Copied;
                    return clipboard::write(self.probe_text.clone());
                }
            }
            Message::OpenRepoUrl => {
                if let Err(e) = open_repo_url() {
                    self.log_status = LogStatus::Failed(e);
                }
            }
            Message::OpenLicensesUrl => {
                if let Err(e) = open_allowlisted_url(APP_THIRD_PARTY_LICENSES_URL) {
                    self.log_status = LogStatus::Failed(e);
                }
            }
            Message::CheckForUpdates => {
                if self.update_rx.is_none() {
                    let (tx, rx) = std::sync::mpsc::channel();
                    self.update_rx = Some(rx);
                    self.update_status = UpdateStatus::Checking;
                    let cur = env!("CARGO_PKG_VERSION");
                    std::thread::spawn(move || {
                        let _ = tx.send(check_latest_release(cur));
                    });
                }
            }
            Message::OpenUpdateUrl => {
                if let UpdateStatus::Available { url, .. } = &self.update_status
                    && let Err(e) = open_allowlisted_url(url)
                {
                    self.last_error = Some(e);
                }
            }
            Message::RetryDeviceSearch => {
                #[cfg(windows)]
                {
                    match self.try_attach_live_backend() {
                        Ok(()) => {}
                        Err(sbx_win_core::BackendError::DeviceNotFound(detail)) => {
                            let seen =
                                sbx_win_core::win::WinAe7Backend::list_unmatched_render_names();
                            if let Some(dialog) = &mut self.no_device_dialog {
                                dialog.detail = detail;
                                dialog.seen_endpoints = seen;
                                dialog.retry_count = dialog.retry_count.saturating_add(1);
                                dialog.last_retry_failed = true;
                                dialog.copied_diag = false;
                            }
                        }
                        Err(e) => {
                            if let Some(dialog) = &mut self.no_device_dialog {
                                dialog.detail = e.to_string();
                                dialog.retry_count = dialog.retry_count.saturating_add(1);
                                dialog.last_retry_failed = true;
                                dialog.copied_diag = false;
                            }
                        }
                    }
                }
                #[cfg(not(windows))]
                {
                    if let Some(dialog) = &mut self.no_device_dialog {
                        dialog.retry_count = dialog.retry_count.saturating_add(1);
                        dialog.last_retry_failed = true;
                        dialog.copied_diag = false;
                    }
                }
            }
            Message::DismissNoDeviceDialog => {
                self.no_device_dialog = None;
                self.last_error = None;
            }
            Message::CopyNoDeviceDiagnostics => {
                if let Some(dialog) = &mut self.no_device_dialog {
                    let report = build_no_device_diagnostics(dialog);
                    dialog.copied_diag = true;
                    return clipboard::write(report);
                }
            }
            Message::ExitApp => {
                self.tray.take();
                return iced::exit();
            }
        }
        Task::none()
    }

    fn run_probe(&mut self) {
        match self.backend.probe_report() {
            Ok(report) => {
                let header = format!(
                    "sbx-command-win v{}\nRepository: {APP_REPO_URL}\nLicense: {APP_LICENSE}\nOS: {} ({})\nsettings.json: {}\nuser profiles: {}\nuser eq presets: {}\n\n",
                    env!("CARGO_PKG_VERSION"),
                    std::env::consts::OS,
                    std::env::consts::ARCH,
                    settings_path().display(),
                    user_profiles_dir().display(),
                    user_eq_presets_dir().display(),
                );
                let combined = format!("{header}{}", report.text);
                self.probe_text = redact_sensitive(&combined);
                self.log_status = LogStatus::Ready;
                self.last_error = None;
            }
            Err(e) => {
                self.probe_text = redact_sensitive(&format!("Probe failed: {e}"));
                self.log_status = LogStatus::Failed(e.to_string());
                self.last_error = Some(e.to_string());
            }
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let pal = Palette::for_mode(self.is_dark());
        let t = i18n::text(self.lang);

        let left_slot: Element<'_, Message> = if self.no_device_dialog.is_some() {
            Space::new().width(Length::Fill).into()
        } else if let Some(err) = &self.last_error {
            text(err.as_str())
                .size(12)
                .color(pal.warn_fg)
                .wrapping(text::Wrapping::None)
                .into()
        } else if let Some(notice) = &self.status_notice {
            text(notice.as_str())
                .size(12)
                .color(pal.text_muted)
                .wrapping(text::Wrapping::None)
                .into()
        } else {
            Space::new().width(Length::Fill).into()
        };

        let cur_theme_lbl = match self.settings.theme {
            ThemePreference::System => t.theme_system,
            ThemePreference::Dark => t.theme_dark,
            ThemePreference::Light => t.theme_light,
        };
        let cur_lang_lbl = match self.settings.lang.to_lang() {
            None => t.lang_system,
            Some(l) => l.display_name(),
        };

        let header = container(
            row![
                container(left_slot).width(Length::FillPortion(1)).clip(true),
                column![
                    text("SBX Command").size(13.5).color(pal.text_primary),
                    text(t.app_subtitle).size(11).color(pal.text_muted),
                ]
                .align_x(Alignment::Center)
                .width(Length::Shrink),
                row![
                    Space::new().width(Length::Fill),
                    text(t.theme_label).size(11.5).color(pal.text_muted),
                    chip_button(
                        pal,
                        format!("{cur_theme_lbl}  {}", if self.theme_picker_open { "▲" } else { "▼" }),
                        self.theme_picker_open,
                        true,
                        Message::ToggleThemePicker,
                    ),
                    text(t.lang_label).size(11.5).color(pal.text_muted),
                    chip_button(
                        pal,
                        format!("{cur_lang_lbl}  {}", if self.lang_picker_open { "▲" } else { "▼" }),
                        self.lang_picker_open,
                        true,
                        Message::ToggleLangPicker,
                    ),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .width(Length::FillPortion(1)),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([8, 16])
        .style(move |_| container::Style {
            background: Some(Background::Color(pal.header_bg)),
            ..Default::default()
        });

        let picker_drawer: Option<Element<'_, Message>> = if self.theme_picker_open {
            let mut r = row![Space::new().width(Length::Fill)].spacing(8);
            for pref in ThemePreference::ALL {
                let lbl = match pref {
                    ThemePreference::System => t.theme_system,
                    ThemePreference::Dark => t.theme_dark,
                    ThemePreference::Light => t.theme_light,
                };
                r = r.push(chip_button(pal, lbl, self.settings.theme == pref, true, Message::SelectTheme(pref)));
            }
            Some(
                container(r)
                    .width(Length::Fill)
                    .padding([8, 16])
                    .clip(true)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(pal.card_bg)),
                        ..Default::default()
                    })
                    .into(),
            )
        } else if self.lang_picker_open {
            let mut opts: Vec<(LangPreference, &str)> = Vec::with_capacity(14);
            opts.push((LangPreference::System, t.lang_system));
            for l in Lang::ALL {
                opts.push((LangPreference::from_lang(l), l.display_name()));
            }
            let mut grid = column![].spacing(6);
            for chunk in opts.chunks(5) {
                let mut r = row![].spacing(6);
                for &(pref, lbl) in chunk {
                    r = r.push(
                        container(chip_button(pal, lbl, self.settings.lang == pref, true, Message::SelectLang(pref)))
                            .width(Length::FillPortion(1)),
                    );
                }
                for _ in chunk.len()..5 {
                    r = r.push(Space::new().width(Length::FillPortion(1)));
                }
                grid = grid.push(r);
            }
            Some(
                container(grid)
                    .width(Length::Fill)
                    .padding([10, 16])
                    .clip(true)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(pal.card_bg)),
                        ..Default::default()
                    })
                    .into(),
            )
        } else {
            None
        };

        let (badge_txt, badge_bg, badge_fg, card_title, sub_meta) =
            if self.no_device_dialog.is_some() {
                (
                    t.no_dev_badge,
                    pal.warn_bg,
                    pal.warn_fg,
                    "SOUND BLASTER".to_string(),
                    t.no_dev_subtitle.to_string(),
                )
            } else {
                let (bt, bb, bf) = match self.backend.kind() {
                    BackendKind::WindowsSoundCore if self.state.card_model.is_verified() => {
                        ("ISoundCore", pal.ok_bg, pal.ok_fg)
                    }
                    BackendKind::WindowsSoundCore => ("ISoundCore • Exp.", pal.warn_bg, pal.warn_fg),
                    BackendKind::WindowsCoreAudioOnly => (t.readonly_badge, pal.warn_bg, pal.warn_fg),
                    BackendKind::Mock => (t.simulator_badge, pal.info_bg, pal.info_fg),
                };
                let mode_txt = if self.state.direct_mode.is_direct() {
                    "Direct Stereo • 2ch"
                } else {
                    "DSP"
                };
                let api_txt = if self.state.sound_core_attached {
                    "CtxHdC64"
                } else {
                    "Core Audio"
                };
                (
                    bt,
                    bb,
                    bf,
                    self.state.card_model.display_name().to_ascii_uppercase(),
                    format!("{mode_txt} • {api_txt}"),
                )
            };
        let brand_card = container(
            column![
                row![
                    icons::icon(icons::APP_ICON_SVG, 24.0, None),
                    text(card_title).size(12).color(pal.text_primary),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                badge(badge_txt, badge_bg, badge_fg),
                text(sub_meta).size(11).color(pal.text_muted),
            ]
            .spacing(6),
        )
        .width(Length::Fill)
        .padding(12)
        .style(move |_| container::Style {
            background: Some(Background::Color(pal.brand_bg)),
            border: Border {
                color: pal.border,
                width: 1.0,
                radius: border::radius(12.0),
            },
            ..Default::default()
        });

        let sidebar = container(
            column![
                brand_card,
                nav_button(pal, icons::NAV_PLAYBACK_SVG, t.nav_playback, self.tab == NavTab::Playback, Message::SelectTab(NavTab::Playback)),
                nav_button(pal, icons::NAV_SBX_SVG, "SBX Acoustic Engine", self.tab == NavTab::Sbx, Message::SelectTab(NavTab::Sbx)),
                nav_button(pal, icons::NAV_EQ_SVG, t.nav_eq, self.tab == NavTab::Equalizer, Message::SelectTab(NavTab::Equalizer)),
                nav_button(pal, icons::NAV_REC_SVG, t.nav_recording, self.tab == NavTab::Recording, Message::SelectTab(NavTab::Recording)),
                nav_button(pal, icons::NAV_CAL_SVG, t.nav_calibration, self.tab == NavTab::Calibration, Message::SelectTab(NavTab::Calibration)),
                nav_button(pal, icons::NAV_SETTINGS_SVG, t.nav_settings, self.tab == NavTab::Settings, Message::SelectTab(NavTab::Settings)),
                nav_button(pal, icons::NAV_ABOUT_SVG, t.nav_about, self.tab == NavTab::About, Message::SelectTab(NavTab::About)),
                Space::new().height(Length::Fill),
                text(format!("v{}", env!("CARGO_PKG_VERSION"))).size(11).color(pal.text_muted),
            ]
            .spacing(6),
        )
        .width(Length::Fixed(242.0))
        .height(Length::Fill)
        .padding([12, 10])
        .style(move |_| container::Style {
            background: Some(Background::Color(pal.sidebar_bg)),
            ..Default::default()
        });

        let tab_page = match self.tab {
            NavTab::Sbx => self.view_sbx(pal),
            NavTab::Equalizer => self.view_equalizer(pal),
            NavTab::Playback => self.view_playback(pal),
            NavTab::Recording => self.view_recording(pal),
            NavTab::Calibration => self.view_calibration(pal),
            NavTab::Settings => self.view_settings(pal),
            NavTab::About => self.view_about(pal),
        };

        let viewport = scrollable(container(tab_page).padding([16, 18]).width(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill);

        let caps = self.state.caps;
        let pct = (self.state.volume_scalar * 100.0).round() as u32;
        let sound_icon = if self.state.muted {
            icons::icon(icons::SOUND_OFF_SVG, 16.0, Some(pal.warn_fg))
        } else {
            icons::icon(icons::SOUND_ON_SVG, 16.0, Some(pal.text_primary))
        };
        let footer = container(
            row![
                chip_button(pal, t.footer_speakers, self.state.output_mode == OutputMode::Speakers, caps.has_output_select, Message::SetOutput(OutputMode::Speakers)),
                chip_button(pal, t.footer_headphones, self.state.output_mode == OutputMode::Headphones, caps.has_output_select, Message::SetOutput(OutputMode::Headphones)),
                text(t.footer_direct_mode).size(12.5).color(if caps.has_direct_mode { pal.text_primary } else { pal.text_muted }),
                styled_toggler(pal, self.state.direct_mode.is_direct(), caps.has_direct_mode, 20.0, |on| {
                    Message::SetDirectMode(if on { DirectModeState::DirectMode } else { DirectModeState::DspMode })
                }),
                sound_icon,
                text(t.footer_sound).size(12.5).color(if self.state.muted { pal.warn_fg } else { pal.text_primary }),
                styled_toggler(pal, !self.state.muted, true, 20.0, |_| Message::ToggleMute),
                slider(0.0..=1.0, self.state.volume_scalar, Message::VolumeChanged)
                    .step(0.01_f32)
                    .width(Length::Fill)
                    .style(move |_, status| slider_appearance(pal, true, status)),
                text(format!("{pct}%"))
                    .size(13)
                    .color(if self.state.muted { pal.warn_fg } else { pal.value_fg })
                    .width(Length::Fixed(46.0)),
                chip_button(pal, t.footer_sync, false, true, Message::Refresh),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([10, 16])
        .style(move |_| container::Style {
            background: Some(Background::Color(pal.footer_bg)),
            ..Default::default()
        });

        let body = row![
            sidebar,
            rule::vertical(1.0).style(move |_| rule::Style {
                color: pal.border,
                radius: border::Radius::default(),
                fill_mode: rule::FillMode::Full,
                snap: true,
            }),
            viewport,
        ]
        .height(Length::Fill)
        .width(Length::Fill);

        let hdivider = move || {
            rule::horizontal(1.0).style(move |_| rule::Style {
                color: pal.border,
                radius: border::Radius::default(),
                fill_mode: rule::FillMode::Full,
                snap: true,
            })
        };

        let mut root_col = column![header, hdivider()];
        if let Some(drawer) = picker_drawer {
            root_col = root_col.push(drawer).push(hdivider());
        }
        let main_area: Element<'_, Message> = {
            let under: Element<'_, Message> = column![body, hdivider(), footer]
                .width(Length::Fill)
                .height(Length::Fill)
                .into();
            if let Some(dialog) = &self.no_device_dialog {
                let overlay = self.view_no_device_modal(pal, dialog);
                stack![under, overlay]
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into()
            } else {
                under
            }
        };
        root_col = root_col.push(main_area);

        container(root_col)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(pal.bg)),
                ..Default::default()
            })
            .into()
    }

    fn view_no_device_modal<'a>(
        &'a self,
        pal: Palette,
        dialog: &'a NoDeviceDialog,
    ) -> Element<'a, Message> {
        let t = i18n::text(self.lang);
        let backdrop_color = if pal.dark {
            Color { r: 0.02, g: 0.03, b: 0.05, a: 0.78 }
        } else {
            Color { r: 0.09, g: 0.13, b: 0.20, a: 0.45 }
        };

        let detected_list: Element<'_, Message> = if dialog.seen_endpoints.is_empty() {
            text(t.no_dev_detected_none).size(12).color(pal.text_muted).into()
        } else {
            let mut items = column![].spacing(4);
            for name in &dialog.seen_endpoints {
                items = items.push(text(format!("• {name}")).size(12).color(pal.text_primary));
            }
            container(scrollable(items).width(Length::Fill))
                .max_height(132.0)
                .width(Length::Fill)
                .into()
        };

        let mut content = column![
            row![
                icons::icon(icons::APP_ICON_SVG, 30.0, None),
                column![
                    text(t.no_dev_title).size(16.5).color(pal.text_primary),
                    text(t.no_dev_subtitle).size(12).color(pal.text_muted),
                ]
                .spacing(2)
                .width(Length::Fill),
                badge(t.no_dev_badge, pal.warn_bg, pal.warn_fg),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            rule::horizontal(1.0).style(move |_| rule::Style {
                color: pal.border,
                radius: border::Radius::default(),
                fill_mode: rule::FillMode::Full,
                snap: true,
            }),
            text(t.no_dev_desc).size(12.5).color(pal.text_primary),
            container(
                column![
                    text(t.no_dev_supported_label).size(11.5).color(pal.text_muted),
                    text("AE-7 (verified), AE-5 Plus / AE-5 / AE-3 / AE-9 / AE-9PE (exp.), Z / Z SE / Zx / ZxR / Recon3D (exp.)")
                        .size(12)
                        .color(pal.text_primary),
                ]
                .spacing(4),
            )
            .padding([10, 12])
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(pal.bg)),
                border: Border {
                    color: pal.border,
                    width: 1.0,
                    radius: border::radius(8.0),
                },
                ..Default::default()
            }),
            container(
                column![
                    text(t.no_dev_detected_label).size(11.5).color(pal.text_muted),
                    detected_list,
                ]
                .spacing(6),
            )
            .padding([10, 12])
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(pal.bg)),
                border: Border {
                    color: pal.border,
                    width: 1.0,
                    radius: border::radius(8.0),
                },
                ..Default::default()
            }),
        ]
        .spacing(12);

        if let Some(sel) = &dialog.selector {
            content = content.push(
                text(format!("{}: {sel}", t.no_dev_selector_label))
                    .size(11.5)
                    .color(pal.text_muted),
            );
        }

        if dialog.last_retry_failed {
            content = content.push(warn_banner(
                pal,
                format!("{} (#{})", t.no_dev_retry_failed, dialog.retry_count),
            ));
        }
        if dialog.copied_diag {
            content = content.push(badge(t.logs_status_copied, pal.ok_bg, pal.ok_fg));
        }

        content = content.push(
            row![
                action_button(pal, t.no_dev_retry, true, true, Message::RetryDeviceSearch),
                action_button(pal, t.no_dev_demo, false, true, Message::DismissNoDeviceDialog),
                action_button(
                    pal,
                    t.no_dev_copy_diag,
                    false,
                    true,
                    Message::CopyNoDeviceDiagnostics,
                ),
                Space::new().width(Length::Fill),
                action_button(pal, t.no_dev_exit, false, true, Message::ExitApp),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );

        let modal = container(card_hero(pal, content))
            .max_width(640.0)
            .width(Length::Fill);

        opaque(
            container(modal)
                .center(Length::Fill)
                .padding(24)
                .style(move |_| container::Style {
                    background: Some(Background::Color(backdrop_color)),
                    ..Default::default()
                }),
        )
    }

    fn view_alerts<'a>(&'a self, pal: Palette) -> Column<'a, Message> {
        let mut col = column![].spacing(8);
        if let Some(err) = &self.last_error {
            col = col.push(warn_banner(pal, err.as_str()));
        }
        if let Some(notice) = &self.status_notice {
            col = col.push(badge(notice.as_str(), pal.ok_bg, pal.ok_fg));
        }
        col
    }

    fn view_playback(&self, pal: Palette) -> Element<'_, Message> {
        let t = i18n::text(self.lang);
        let caps = self.state.caps;
        let mut col = self.view_alerts(pal).spacing(10);
        for w in &self.state.warnings {
            col = col.push(warn_banner(pal, w.as_str()));
        }

        if self.available_devices.len() > 1 {
            let mut dev_row = row![].spacing(8).align_y(Alignment::Center);
            for dev in &self.available_devices {
                let dup_model = self.available_devices.iter().filter(|o| o.model == dev.model).count() > 1;
                let base_label = if dup_model { dev.friendly_name.as_str() } else { dev.model.display_name() };
                let label = if dev.model.is_verified() { base_label.to_string() } else { format!("{base_label} (Exp.)") };
                dev_row = dev_row.push(chip_button(pal, label, dev.id == self.state.endpoint_id, true, Message::SelectDevice(dev.id.clone())));
            }
            col = col.push(card(
                pal,
                column![
                    text(t.pb_devices).size(14).color(pal.text_primary),
                    scrollable(dev_row).direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new())),
                ]
                .spacing(8),
            ));
        }

        let cur_q = self.state.device_format;
        let mut bits_row = row![text(t.pb_bit_depth).size(12).color(pal.text_muted).width(105)].spacing(6).align_y(Alignment::Center);
        for bits in AudioQuality::CANDIDATE_BITS {
            let candidate = AudioQuality::new(bits, cur_q.sample_rate_hz);
            let supported = self.available_qualities.is_empty() || self.available_qualities.contains(&candidate);
            let label = format!("{bits} bit");
            bits_row = bits_row.push(if supported {
                pill_button(pal, label, cur_q.bit_depth == bits, Message::AudioQualitySelected(candidate))
            } else {
                badge(label, pal.chip_bg, pal.text_muted)
            });
        }

        let mut rate_row = row![text(t.pb_sample_rate).size(12).color(pal.text_muted).width(105)].spacing(6).align_y(Alignment::Center);
        for rate in AudioQuality::CANDIDATE_RATES {
            let candidate = AudioQuality::new(cur_q.bit_depth, rate);
            let supported = self.available_qualities.is_empty() || self.available_qualities.contains(&candidate);
            let rate_lbl = match rate {
                44_100 => "44.1 kHz".to_string(),
                88_200 => "88.2 kHz".to_string(),
                hz => format!("{} kHz", hz / 1000),
            };
            rate_row = rate_row.push(if supported {
                pill_button(pal, rate_lbl, cur_q.sample_rate_hz == rate, Message::AudioQualitySelected(candidate))
            } else {
                badge(rate_lbl, pal.chip_bg, pal.text_muted)
            });
        }

        col = col.push(card_hero(
            pal,
            column![
                row![
                    text(t.pb_active_endpoint).size(14).color(pal.text_muted),
                    Space::new().width(Length::Fill),
                    badge(
                        if self.state.is_default_render { t.default_badge } else { t.not_default_badge },
                        if self.state.is_default_render { pal.ok_bg } else { pal.chip_bg },
                        if self.state.is_default_render { pal.ok_fg } else { pal.text_muted },
                    ),
                ]
                .align_y(Alignment::Center),
                row![
                    text(self.state.mix_format.display_compact()).size(21).color(pal.text_primary),
                    Space::new().width(Length::Fill),
                    badge(cur_q.format_label(), pal.info_bg, pal.info_fg),
                ]
                .align_y(Alignment::Center),
                text(format!("ID: {}", self.state.endpoint_id)).size(11).color(pal.text_muted),
                rule::horizontal(1),
                bits_row,
                rate_row,
            ]
            .spacing(7),
        ));

        let pct = (self.state.volume_scalar * 100.0).round() as u32;
        col = col.push(card(
            pal,
            column![
                row![
                    text(t.pb_level_peak).size(15).color(pal.text_primary),
                    Space::new().width(Length::Fill),
                    text(format!("{pct}%")).size(14).color(if self.state.muted { pal.warn_fg } else { pal.value_fg }),
                ]
                .align_y(Alignment::Center),
                row![
                    text(t.pb_peak).size(12).color(pal.text_muted),
                    progress_bar(0.0..=1.0, self.state.peak_level)
                        .length(Length::Fill)
                        .girth(10)
                        .style(meter_bar_style(pal, self.state.peak_level)),
                    text(format!("{:.0}%", self.state.peak_level * 100.0)).size(12).color(pal.text_muted).width(42),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            ]
            .spacing(10),
        ));

        let mut gain_row = row![text(t.pb_hp_gain).size(13).color(pal.text_muted).width(180)].spacing(8).align_y(Alignment::Center);
        for g in HeadphoneGain::ALL {
            let label = if self.lang == Lang::Ru { g.label_ru() } else { g.label_en() };
            gain_row = gain_row.push(chip_button(pal, label, self.state.headphone_gain == g, caps.has_hp_gain, Message::SetGain(g)));
        }

        let mut filter_row = row![text(t.pb_dac_filter).size(13).color(pal.text_muted).width(180)].spacing(8).align_y(Alignment::Center);
        for f in DacFilter::ALL {
            let label = if self.lang == Lang::Ru { f.label_ru() } else { f.label_en() };
            filter_row = filter_row.push(chip_button(pal, label, self.state.dac_filter == f, caps.has_dac_filter, Message::SetFilter(f)));
        }

        col = col.push(card(
            pal,
            column![
                text(t.pb_output_amp_dac).size(15).color(pal.text_primary),
                row![
                    text(t.pb_active_output).size(13).color(pal.text_muted).width(180),
                    chip_button(pal, t.footer_speakers, self.state.output_mode == OutputMode::Speakers, caps.has_output_select, Message::SetOutput(OutputMode::Speakers)),
                    chip_button(pal, t.footer_headphones, self.state.output_mode == OutputMode::Headphones, caps.has_output_select, Message::SetOutput(OutputMode::Headphones)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                rule::horizontal(1),
                gain_row,
                filter_row,
            ]
            .spacing(10),
        ));

        let mut proc_col = column![
            text(t.pb_proc_mode).size(15).color(pal.text_primary),
            row![
                text(t.footer_direct_mode).size(13).color(pal.text_muted).width(180),
                chip_button(pal, t.pb_dsp_mode, !self.state.direct_mode.is_direct(), caps.has_direct_mode, Message::SetDirectMode(DirectModeState::DspMode)),
                chip_button(pal, t.pb_direct_stereo, self.state.direct_mode.is_direct(), caps.has_direct_mode, Message::SetDirectMode(DirectModeState::DirectMode)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            if !caps.has_direct_mode {
                text(t.pb_direct_unsupported).size(12).color(pal.text_muted)
            } else if self.state.direct_mode.effects_locked() {
                text(t.pb_direct_on_note).size(12).color(pal.warn_fg)
            } else {
                text(t.pb_dsp_on_note).size(12).color(pal.text_muted)
            },
        ]
        .spacing(10);

        if caps.has_speaker_config && !self.state.speaker_configs.is_empty() {
            let mut spk_row = row![].spacing(6).align_y(Alignment::Center);
            for opt in &self.state.speaker_configs {
                spk_row = spk_row.push(chip_button(
                    pal,
                    opt.label.clone(),
                    self.state.speaker_config_mask == opt.mask,
                    true,
                    Message::SetSpeakerConfig(opt.mask),
                ));
            }
            proc_col = proc_col
                .push(rule::horizontal(1))
                .push(text(t.pb_speaker_cfg).size(13).color(pal.text_muted))
                .push(scrollable(spk_row).direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new())));
        }
        col = col.push(card(pal, proc_col));

        if caps.has_any_device_ctrl() {
            let dc = &self.state.device_ctrl;
            let mut dc_col = column![text(t.pb_device_ctrl).size(15).color(pal.text_primary)].spacing(9);
            if caps.has_led_control {
                dc_col = dc_col.push(toggle_line(pal, t.pb_led, dc.led_enabled, true, |v| Message::DeviceCtrlChanged(DeviceCtrlField::Led(v))));
            }
            if caps.has_hp_jack_mute {
                dc_col = dc_col.push(toggle_line(pal, t.pb_hp_mute_spk, dc.hp_jack_mute_speaker, true, |v| Message::DeviceCtrlChanged(DeviceCtrlField::HpJackMute(v))));
            }
            if caps.has_hp_jack_optimize {
                dc_col = dc_col.push(toggle_line(pal, t.pb_hp_optimize, dc.hp_jack_optimize_hp, true, |v| Message::DeviceCtrlChanged(DeviceCtrlField::HpJackOptimize(v))));
            }
            if caps.has_retain_hp_load {
                dc_col = dc_col.push(toggle_line(pal, t.pb_retain_hp, dc.retain_hp_load, true, |v| Message::DeviceCtrlChanged(DeviceCtrlField::RetainHpLoad(v))));
            }
            if caps.has_spdif_out_source {
                dc_col = dc_col.push(
                    row![
                        text(t.pb_spdif_src).size(13).color(pal.text_muted).width(180),
                        chip_button(pal, "PCM / Stereo", dc.spdif_out_source == 0, true, Message::DeviceCtrlChanged(DeviceCtrlField::SpdifSource(0))),
                        chip_button(pal, "Encoded / Alt", dc.spdif_out_source == 1, true, Message::DeviceCtrlChanged(DeviceCtrlField::SpdifSource(1))),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                );
            }
            if caps.has_jack_status {
                dc_col = dc_col.push(
                    row![
                        text(t.pb_jack_status).size(12.5).color(pal.text_muted).width(180),
                        badge(format!("0x{:06X}", dc.jack_status), pal.chip_bg, pal.text_primary),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                );
            }
            col = col.push(card(pal, dc_col));
        }

        if caps.has_dts_encoder || caps.has_ddl_encoder {
            let enc = &self.state.encoders;
            let mut enc_col = column![text(t.pb_encoders).size(15).color(pal.text_primary)].spacing(9);
            if caps.has_dts_encoder {
                enc_col = enc_col.push(toggle_line(pal, t.pb_dts_enable, enc.dts_enabled, true, Message::DtsEnabled));
                enc_col = enc_col.push(toggle_line(pal, t.pb_neo_pc, enc.dts_neo_pc_enabled, enc.dts_enabled, Message::DtsNeoPcEnabled));
                enc_col = enc_col.push(
                    row![
                        text("Neo:PC").size(12.5).color(pal.text_muted).width(100),
                        chip_button(pal, "Music", enc.dts_neo_pc_mode == 0, enc.dts_enabled, Message::DtsNeoPcMode(0)),
                        chip_button(pal, "Cinema", enc.dts_neo_pc_mode == 1, enc.dts_enabled, Message::DtsNeoPcMode(1)),
                        slider(-63.0..=0.0, enc.dts_neo_pc_level_db, Message::DtsNeoPcLevel)
                            .step(1.0_f32)
                            .on_release(Message::CommitEncoders)
                            .width(Length::Fill)
                            .style(move |_, status| slider_appearance(pal, enc.dts_enabled, status)),
                        text(format!("{:.0} dB", enc.dts_neo_pc_level_db)).size(12).color(pal.value_fg).width(54),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                );
            }
            if caps.has_ddl_encoder {
                enc_col = enc_col.push(toggle_line(pal, t.pb_ddl_enable, enc.ddl_enabled, true, Message::DdlEnabled));
            }
            col = col.push(card(pal, enc_col));
        }

        col.into()
    }

    fn effect_row<'a>(&self, pal: Palette, spec: EffectRowSpec<'a>, locked: bool) -> Element<'a, Message> {
        let pct = format!("{}%", (spec.value * 100.0).round() as u32);
        let toggle_el = styled_toggler(pal, spec.enabled, !locked, 18.0, spec.on_toggle);
        let ctrl: Element<'a, Message> = if locked {
            progress_bar(0.0..=1.0, spec.value).length(Length::Fill).girth(8).into()
        } else {
            slider(0.0..=1.0, spec.value, spec.on_slide)
                .step(0.01_f32)
                .on_release(Message::CommitSbx)
                .style(move |_, status| slider_appearance(pal, true, status))
                .into()
        };
        row![
            toggle_el,
            text(spec.label).size(13).color(if locked { pal.text_muted } else { pal.text_primary }).width(140),
            ctrl,
            text(pct).size(13).color(if locked { pal.text_muted } else { pal.value_fg }).width(46),
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .into()
    }

    fn view_sbx(&self, pal: Palette) -> Element<'_, Message> {
        let t = i18n::text(self.lang);
        let caps = self.state.caps;
        let locked = self.state.direct_mode.effects_locked();
        let mut col = self.view_alerts(pal).spacing(10);

        if locked {
            col = col.push(warn_banner(pal, t.sbx_locked_banner));
        }
        if !caps.has_any_sbx() && !caps.has_scout {
            col = col.push(warn_banner(pal, t.sbx_unsupported_banner));
        }

        let profile_names: Vec<String> = self.profiles.iter().map(CreativeProfile::display_name).collect();
        let sel_profile = self
            .selected_profile_idx
            .and_then(|i| profile_names.get(i))
            .cloned()
            .unwrap_or_else(|| t.select.to_string());
        let selected_is_user = self
            .selected_profile_idx
            .and_then(|i| self.profiles.get(i))
            .is_some_and(|p| user_profiles_dir().join(format!("{}.json", p.id)).is_file());

        let mut profile_card = column![
            row![
                text(t.sbx_profiles).size(15).color(pal.text_primary),
                Space::new().width(Length::Fill),
                badge(format!("{}: {}", t.available, profile_names.len()), pal.info_bg, pal.info_fg),
            ]
            .align_y(Alignment::Center),
            row![
                pill_button(pal, format!("{sel_profile}  {}", if self.profile_picker_open { "▲" } else { "▼" }), self.profile_picker_open, Message::ToggleProfilePicker),
                action_button(pal, t.apply, true, !locked && caps.has_any_sbx() && self.selected_profile_idx.is_some(), Message::ApplySelectedProfile),
                action_button(pal, t.import_btn, false, true, Message::ImportProfile),
                action_button(pal, t.export_btn, false, self.selected_profile_idx.is_some(), Message::ExportProfile),
                action_button(pal, t.delete, false, selected_is_user, Message::DeleteSelectedProfile),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            row![
                text_input(t.sbx_profile_placeholder, &self.new_profile_name)
                    .on_input(Message::NewProfileNameChanged)
                    .width(Length::Fill),
                action_button(pal, t.sbx_save_profile, false, true, Message::SaveCustomProfile),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(10);

        if self.profile_picker_open {
            profile_card = profile_card.push(selector_drawer(
                pal,
                t.sbx_filter_placeholder,
                &self.profile_filter,
                &profile_names,
                self.selected_profile_idx,
                Message::ProfileFilterChanged,
                Message::ProfileSelected,
            ));
        }
        col = col.push(card_hero(pal, profile_card));

        col = col.push(card(
            pal,
            row![
                row![
                    styled_toggler(pal, self.state.sbx.master_enabled, !locked && caps.has_sbx_master, 20.0, Message::SbxMasterToggled),
                    text("SBX Master (THX)").size(14).color(if caps.has_sbx_master { pal.text_primary } else { pal.text_muted }),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
                Space::new().width(Length::Fill),
                row![
                    styled_toggler(pal, self.state.sbx.scout_enabled, !locked && caps.has_scout, 20.0, Message::ScoutToggled),
                    text("Scout Mode").size(14).color(if caps.has_scout { pal.text_primary } else { pal.text_muted }),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            ]
            .align_y(Alignment::Center),
        ));

        let s = &self.state.sbx;
        let bass_locked = locked || !caps.has_bass;
        let xover_ctrl: Element<'_, Message> = if bass_locked {
            progress_bar(10.0..=1000.0, s.bass_xover_hz).length(180).girth(8).into()
        } else {
            slider(10.0..=1000.0, s.bass_xover_hz, Message::BassXover)
                .step(1.0_f32)
                .on_release(Message::CommitSbx)
                .width(180)
                .style(move |_, status| slider_appearance(pal, true, status))
                .into()
        };

        let svm_modes = row![
            text(t.sbx_svm_mode).size(12).color(pal.text_muted),
            pill_button(pal, t.sbx_svm_normal, s.svm_mode == 0, Message::SvmMode(0)),
            pill_button(pal, t.sbx_svm_loud, s.svm_mode == 1, Message::SvmMode(1)),
            pill_button(pal, t.sbx_svm_night, s.svm_mode == 2, Message::SvmMode(2)),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        col = col.push(card(
            pal,
            column![
                text("SBX Acoustic Engine").size(15).color(pal.text_primary),
                self.effect_row(pal, EffectRowSpec { label: "Surround", enabled: s.surround_enabled, value: s.surround_level, on_toggle: Message::SurroundToggled, on_slide: Message::SurroundLevel }, locked || !caps.has_surround),
                self.effect_row(pal, EffectRowSpec { label: "Crystalizer", enabled: s.crystalizer_enabled, value: s.crystalizer_level, on_toggle: Message::CrystalizerToggled, on_slide: Message::CrystalizerLevel }, locked || !caps.has_crystalizer),
                self.effect_row(pal, EffectRowSpec { label: "Bass (X-Bass)", enabled: s.bass_enabled, value: s.bass_level, on_toggle: Message::BassToggled, on_slide: Message::BassLevel }, bass_locked),
                row![
                    Space::new().width(188),
                    text(t.sbx_xover).size(12).color(pal.text_muted),
                    xover_ctrl,
                    text(format!("{:.0} Hz", s.bass_xover_hz)).size(12).color(pal.text_muted).width(64),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
                self.effect_row(pal, EffectRowSpec { label: "Smart Volume", enabled: s.svm_enabled, value: s.svm_level, on_toggle: Message::SvmToggled, on_slide: Message::SvmLevel }, locked || !caps.has_svm),
                if !locked && caps.has_svm { container(svm_modes).into() } else { Element::from(Space::new().height(0)) },
                self.effect_row(pal, EffectRowSpec { label: "Dialog+", enabled: s.dialog_plus_enabled, value: s.dialog_plus_level, on_toggle: Message::DialogPlusToggled, on_slide: Message::DialogPlusLevel }, locked || !caps.has_dialog_plus),
            ]
            .spacing(10),
        ));

        col.into()
    }

    fn view_equalizer(&self, pal: Palette) -> Element<'_, Message> {
        let t = i18n::text(self.lang);
        let locked = self.state.direct_mode.effects_locked() || !self.state.caps.has_eq;
        let mut col = self.view_alerts(pal).spacing(10);

        if self.state.direct_mode.effects_locked() {
            col = col.push(warn_banner(pal, t.eq_locked_banner));
        } else if !self.state.caps.has_eq {
            col = col.push(warn_banner(pal, t.eq_unsupported_banner));
        }

        let preset_names: Vec<String> = self.eq_presets.iter().map(CreativeEqPreset::display_name).collect();
        let sel_preset = self
            .selected_eq_preset_idx
            .and_then(|i| preset_names.get(i))
            .cloned()
            .unwrap_or_else(|| t.select.to_string());
        let selected_is_user = self
            .selected_eq_preset_idx
            .and_then(|i| self.eq_presets.get(i))
            .is_some_and(|p| user_eq_presets_dir().join(format!("{}.json", p.id)).is_file());

        let mut eq_top = column![
            row![
                styled_toggler(pal, self.state.eq.enabled, !locked, 20.0, Message::EqToggled),
                text(t.eq_title).size(15).color(pal.text_primary),
                Space::new().width(Length::Fill),
                pill_button(pal, format!("{sel_preset}  {}", if self.eq_picker_open { "▲" } else { "▼" }), self.eq_picker_open, Message::ToggleEqPicker),
                action_button(pal, t.apply, true, !locked && self.selected_eq_preset_idx.is_some(), Message::ApplyEqPreset),
                action_button(pal, "Flat", false, !locked, Message::ResetEqFlat),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            row![
                text_input(t.eq_preset_placeholder, &self.new_eq_name).on_input(Message::NewEqNameChanged).width(Length::Fill),
                action_button(pal, t.save, false, true, Message::SaveCustomEqPreset),
                action_button(pal, t.import_btn, false, true, Message::ImportEqPreset),
                action_button(pal, t.export_btn, false, self.selected_eq_preset_idx.is_some(), Message::ExportEqPreset),
                action_button(pal, t.delete, false, selected_is_user, Message::DeleteSelectedEqPreset),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(10);

        if self.eq_picker_open {
            eq_top = eq_top.push(selector_drawer(
                pal,
                t.eq_filter_placeholder,
                &self.eq_filter,
                &preset_names,
                self.selected_eq_preset_idx,
                Message::EqFilterChanged,
                Message::EqPresetSelected,
            ));
        }

        col = col.push(card_hero(
            pal,
            eq_top
                .push(
                    EqCurveProgram {
                        bands_db: self.state.eq.bands_db,
                        preamp_db: self.state.eq.preamp_db,
                        active: self.state.eq.enabled && !locked,
                        dark: self.is_dark(),
                        cache: &self.eq_curve_cache,
                        _marker: std::marker::PhantomData,
                    }
                    .view(),
                )
                .push(
                    row![
                        text(t.eq_preamp).size(13).color(pal.text_muted).width(100),
                        if locked {
                            Element::from(progress_bar(-12.0..=12.0, self.state.eq.preamp_db).length(Length::Fill).girth(8))
                        } else {
                            Element::from(
                                slider(-12.0..=12.0, self.state.eq.preamp_db, Message::EqPreampChanged)
                                    .step(1.0_f32)
                                    .on_release(Message::CommitEq)
                                    .style(move |_, status| slider_appearance(pal, true, status)),
                            )
                        },
                        text(format!("{:+.0} dB", self.state.eq.preamp_db)).size(13).color(pal.value_fg).width(58),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                ),
        ));

        let mut bands_row = row![].spacing(10).align_y(Alignment::Center);
        for (idx, label) in EQ_BAND_LABELS.iter().enumerate() {
            let db = self.state.eq.bands_db[idx];
            let sl: Element<'_, Message> = if locked {
                container(text(format!("{db:+.0}")).size(12).color(pal.text_muted)).height(145).center_y(145).into()
            } else {
                vertical_slider(-24.0..=24.0, db, move |v| Message::EqBandChanged(idx, v))
                    .step(1.0_f32)
                    .on_release(Message::CommitEq)
                    .height(145)
                    .style(move |_, status| slider_appearance(pal, true, status))
                    .into()
            };
            bands_row = bands_row.push(
                column![
                    text(format!("{db:+.0} dB")).size(11).color(if locked { pal.text_muted } else { pal.value_fg }),
                    sl,
                    text(*label).size(11).color(pal.text_muted),
                ]
                .width(Length::Fill)
                .spacing(6)
                .align_x(Alignment::Center),
            );
        }

        col = col.push(card(pal, bands_row));
        col.into()
    }

    fn view_recording(&self, pal: Palette) -> Element<'_, Message> {
        let t = i18n::text(self.lang);
        let caps = self.state.caps;
        let mut col = self.view_alerts(pal).spacing(10);

        if !caps.has_any_recording() {
            col = col.push(warn_banner(pal, t.rec_unsupported_banner));
        }

        let cv = &self.state.crystal_voice;
        col = col.push(card_hero(
            pal,
            column![
                toggle_line(pal, t.rec_cv_master, cv.master_enabled, caps.has_vip_master, Message::CvMasterToggled),
                rule::horizontal(1),
                row![
                    styled_toggler(pal, cv.nr_enabled, caps.has_vip_nr, 18.0, Message::CvNrToggled),
                    text(t.rec_nr).size(13).color(pal.text_primary).width(170),
                    slider(0.0..=1.0, cv.nr_strength, Message::CvNrStrength)
                        .step(0.01_f32)
                        .on_release(Message::CommitCrystalVoice)
                        .style(move |_, status| slider_appearance(pal, caps.has_vip_nr, status)),
                    text(format!("{:.0}%", cv.nr_strength * 100.0)).size(12.5).color(pal.value_fg).width(46),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
                row![
                    styled_toggler(pal, cv.mic_svm_enabled, caps.has_vip_mic_svm, 18.0, Message::CvMicSvmToggled),
                    text(t.rec_mic_svm).size(13).color(pal.text_primary).width(170),
                    slider(0.0..=1.0, cv.mic_svm_strength, Message::CvMicSvmStrength)
                        .step(0.01_f32)
                        .on_release(Message::CommitCrystalVoice)
                        .style(move |_, status| slider_appearance(pal, caps.has_vip_mic_svm, status)),
                    text(format!("{:.0}%", cv.mic_svm_strength * 100.0)).size(12.5).color(pal.value_fg).width(46),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
                row![
                    styled_toggler(pal, cv.aec_enabled, caps.has_vip_aec, 18.0, Message::CvAecToggled),
                    text(t.rec_aec).size(13).color(pal.text_primary).width(170),
                    chip_button(pal, t.rec_aec_auto, cv.aec_auto_delay, caps.has_vip_aec, Message::CvAecAutoDelay(!cv.aec_auto_delay)),
                    text(t.rec_aec_delay).size(11.5).color(pal.text_muted),
                    slider(0.0..=11.66, cv.aec_delay_ms, Message::CvAecDelayMs)
                        .step(0.1_f32)
                        .on_release(Message::CommitCrystalVoice)
                        .style(move |_, status| slider_appearance(pal, caps.has_vip_aec, status)),
                    text(format!("{:.1} ms", cv.aec_delay_ms)).size(12).color(pal.value_fg).width(58),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            ]
            .spacing(10),
        ));

        if caps.has_direct_monitor {
            let dm = &self.state.direct_monitor;
            col = col.push(card(
                pal,
                column![
                    text(t.rec_direct_monitor).size(15).color(pal.text_primary),
                    row![
                        toggle_line(pal, "Line In 1", dm.line_in1, true, |v| Message::DirectMonitorChanged(DirectMonitorField::LineIn1(v))),
                        toggle_line(pal, "Mic 1", dm.mic1, true, |v| Message::DirectMonitorChanged(DirectMonitorField::Mic1(v))),
                        toggle_line(pal, "FP Mic 1", dm.fp_mic1, true, |v| Message::DirectMonitorChanged(DirectMonitorField::FpMic1(v))),
                    ]
                    .spacing(16),
                    row![
                        toggle_line(pal, "FP Aux 1", dm.fp_aux1, true, |v| Message::DirectMonitorChanged(DirectMonitorField::FpAux1(v))),
                        toggle_line(pal, "Line In 2", dm.line_in2, true, |v| Message::DirectMonitorChanged(DirectMonitorField::LineIn2(v))),
                        toggle_line(pal, "Mic 2", dm.mic2, true, |v| Message::DirectMonitorChanged(DirectMonitorField::Mic2(v))),
                    ]
                    .spacing(16),
                ]
                .spacing(8),
            ));
        }

        if caps.has_vip_voice_fx {
            let en = cv.voice_fx_enabled;
            col = col.push(card(
                pal,
                column![
                    toggle_line(pal, t.rec_voice_fx, en, true, Message::CvVoiceFxToggled),
                    cv_slider(pal, CvSliderSpec { label: "Pitch Mod", value: cv.pitch_mod, range: 0.25..=4.0, step: 0.05, enabled: en, readout: format!("{:.2}×", cv.pitch_mod), on_slide: Message::CvPitchMod }),
                    cv_slider(pal, CvSliderSpec { label: "Envelope Mod", value: cv.envelope_mod, range: 0.4..=2.0, step: 0.05, enabled: en, readout: format!("{:.2}×", cv.envelope_mod), on_slide: Message::CvEnvelopeMod }),
                    cv_slider(pal, CvSliderSpec { label: "Formant 1", value: cv.formant1_hz, range: 200.0..=800.0, step: 10.0, enabled: en, readout: format!("{:.0} Hz", cv.formant1_hz), on_slide: Message::CvFormant1 }),
                    cv_slider(pal, CvSliderSpec { label: "Formant 2", value: cv.formant2_hz, range: 800.0..=1800.0, step: 10.0, enabled: en, readout: format!("{:.0} Hz", cv.formant2_hz), on_slide: Message::CvFormant2 }),
                    cv_slider(pal, CvSliderSpec { label: "Formant 3", value: cv.formant3_hz, range: 1600.0..=2750.0, step: 10.0, enabled: en, readout: format!("{:.0} Hz", cv.formant3_hz), on_slide: Message::CvFormant3 }),
                ]
                .spacing(8),
            ));
        }

        if caps.has_vip_mic_eq {
            let mut bands = row![].spacing(10).align_y(Alignment::Center);
            for (i, label) in MIC_EQ_BAND_LABELS.iter().enumerate() {
                let db = cv.mic_eq_bands_db[i];
                bands = bands.push(
                    column![
                        text(format!("{db:+.0}")).size(11).color(pal.value_fg),
                        vertical_slider(-12.0..=12.0, db, move |v| Message::CvMicEqBand(i, v))
                            .step(0.5_f32)
                            .on_release(Message::CommitCrystalVoice)
                            .height(110)
                            .style(move |_, status| slider_appearance(pal, cv.mic_eq_enabled, status)),
                        text(*label).size(10.5).color(pal.text_muted),
                    ]
                    .width(Length::Fill)
                    .spacing(4)
                    .align_x(Alignment::Center),
                );
            }
            col = col.push(card(
                pal,
                column![
                    toggle_line(pal, t.rec_mic_eq, cv.mic_eq_enabled, true, Message::CvMicEqToggled),
                    bands,
                ]
                .spacing(10),
            ));
        }

        col.into()
    }

    fn view_calibration(&self, pal: Palette) -> Element<'_, Message> {
        let t = i18n::text(self.lang);
        let caps = self.state.caps;
        let locked = self.state.direct_mode.effects_locked();
        let mut col = self.view_alerts(pal).spacing(10);

        let is_speakers = self.state.output_mode == OutputMode::Speakers;
        if locked {
            col = col.push(warn_banner(pal, t.cal_bass_locked));
        } else if !is_speakers {
            col = col.push(warn_banner(pal, t.cal_bass_speakers_only));
        }

        let bm = &self.state.bass_mgmt;
        let bm_en = caps.has_bass_mgmt && !locked && is_speakers;
        let xover_ctrl: Element<'_, Message> = if bm_en {
            slider(10.0..=1000.0, bm.crossover_hz, Message::BmCrossover)
                .step(1.0_f32)
                .on_release(Message::CommitBassMgmt)
                .style(move |_, status| slider_appearance(pal, true, status))
                .into()
        } else {
            progress_bar(10.0..=1000.0, bm.crossover_hz)
                .length(Length::Fill)
                .girth(8)
                .into()
        };
        col = col.push(card_hero(
            pal,
            column![
                toggle_line(pal, t.cal_bass_title, bm.enabled, bm_en, Message::BmEnabled),
                row![
                    text(t.cal_crossover).size(13).color(pal.text_muted).width(150),
                    xover_ctrl,
                    text(format!("{:.0} Hz", bm.crossover_hz)).size(12.5).color(if bm_en { pal.value_fg } else { pal.text_muted }).width(64),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
                row![
                    chip_button(pal, t.cal_small_front, bm.small_front, bm_en, Message::BmSmallFront(!bm.small_front)),
                    chip_button(pal, t.cal_small_center, bm.small_center, bm_en, Message::BmSmallCenter(!bm.small_center)),
                    chip_button(pal, t.cal_small_rear, bm.small_rear, bm_en, Message::BmSmallRear(!bm.small_rear)),
                    chip_button(pal, t.cal_small_side, bm.small_side, bm_en, Message::BmSmallSide(!bm.small_side)),
                    chip_button(pal, t.cal_sub_boost, bm.subwoofer_boost, bm_en, Message::BmSubBoost(!bm.subwoofer_boost)),
                ]
                .spacing(8),
            ]
            .spacing(10),
        ));

        let cal = &self.state.speaker_cal;
        let mut cal_col = column![
            row![
                text(t.cal_spk_title).size(15).color(pal.text_primary),
                Space::new().width(Length::Fill),
                toggle_line(pal, t.cal_center_eq, cal.center_eq_enabled, caps.has_speaker_cal, Message::CalCenterEq),
            ]
            .align_y(Alignment::Center),
            rule::horizontal(1),
        ]
        .spacing(8);

        for (i, ch_lbl) in CAL_CHANNEL_LABELS.iter().enumerate() {
            let ch = cal.channels[i];
            cal_col = cal_col.push(
                row![
                    text(*ch_lbl).size(13).color(pal.text_primary).width(38),
                    text(t.cal_level).size(11.5).color(pal.text_muted),
                    slider(-20.0..=20.0, ch.level_db, move |v| Message::CalLevel(i, v))
                        .step(1.0_f32)
                        .on_release(Message::CommitSpeakerCal)
                        .width(Length::FillPortion(2))
                        .style(move |_, status| slider_appearance(pal, caps.has_speaker_cal, status)),
                    text(format!("{:+.0} dB", ch.level_db)).size(12).color(pal.value_fg).width(50),
                    text(t.cal_delay).size(11.5).color(pal.text_muted),
                    slider(0.0..=15.0, ch.delay_ms, move |v| Message::CalDelay(i, v))
                        .step(1.0_f32)
                        .on_release(Message::CommitSpeakerCal)
                        .width(Length::FillPortion(2))
                        .style(move |_, status| slider_appearance(pal, caps.has_speaker_cal, status)),
                    text(format!("{:.0} ms", ch.delay_ms)).size(12).color(pal.value_fg).width(46),
                    chip_button(pal, t.cal_invert, ch.invert, caps.has_speaker_cal, Message::CalInvert(i, !ch.invert)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
        }
        col = col.push(card(pal, cal_col));
        col.into()
    }

    fn view_settings(&self, pal: Palette) -> Element<'_, Message> {
        let t = i18n::text(self.lang);
        let mut col = self.view_alerts(pal).spacing(10);
        let autostart_on = autostart::is_enabled();

        let tray_badge = if self.tray.is_some() {
            badge(t.set_tray_active, pal.ok_bg, pal.ok_fg)
        } else {
            badge(t.set_tray_unavail, pal.chip_bg, pal.text_muted)
        };

        col = col.push(card_hero(
            pal,
            column![
                row![
                    text(t.set_tray_title).size(15).color(pal.text_primary),
                    Space::new().width(Length::Fill),
                    tray_badge,
                ]
                .align_y(Alignment::Center),
                toggle_line(pal, t.set_autostart, autostart_on, true, Message::ToggleAutostart),
                toggle_line(pal, t.set_min_to_tray, self.settings.minimize_to_tray, true, Message::ToggleMinimizeToTray),
                toggle_line(pal, t.set_start_min, self.settings.start_minimized, true, Message::ToggleStartMinimized),
                toggle_line(pal, t.set_hotkeys_enable, self.settings.hotkeys_enabled, true, Message::ToggleHotkeys),
            ]
            .spacing(10),
        ));

        let hk = &self.hotkey_draft;
        let hk_row = |label: &'static str, value: &str, field: HotkeyField| {
            row![
                text(label).size(13).color(pal.text_muted).width(180),
                text_input("Ctrl+Alt+...", value)
                    .on_input(move |s| Message::HotkeyEdited(field, s))
                    .width(Length::Fixed(200.0)),
            ]
            .spacing(10)
            .align_y(Alignment::Center)
        };
        let mut hk_col = column![
            row![
                text(t.set_hotkeys_title).size(15).color(pal.text_primary),
                Space::new().width(Length::Fill),
                action_button(pal, t.set_hk_apply, true, true, Message::ApplyHotkeys),
            ]
            .align_y(Alignment::Center),
            hk_row(t.set_hk_direct, &hk.direct, HotkeyField::Direct),
            hk_row(t.set_hk_output, &hk.output, HotkeyField::Output),
            hk_row(t.set_hk_scout, &hk.scout, HotkeyField::Scout),
            hk_row(t.set_hk_mute, &hk.mute, HotkeyField::Mute),
            hk_row(t.set_hk_profile, &hk.profile, HotkeyField::Profile),
            hk_row(t.set_hk_window, &hk.window, HotkeyField::Window),
        ]
        .spacing(8);
        if let Some(tray) = &self.tray {
            for w in tray.warnings() {
                hk_col = hk_col.push(warn_banner(pal, w.as_str()));
            }
        }
        col = col.push(card(pal, hk_col));

        let sel_profile_name = self
            .selected_profile_idx
            .and_then(|i| self.profiles.get(i))
            .map(CreativeProfile::display_name)
            .unwrap_or_else(|| t.select.to_string());
        let mut rules_col = column![
            text(t.set_rules_title).size(15).color(pal.text_primary),
            row![
                text_input(t.set_rules_exe_hint, &self.new_rule_exe)
                    .on_input(Message::NewRuleExeChanged)
                    .width(Length::Fill),
                badge(sel_profile_name, pal.info_bg, pal.info_fg),
                action_button(pal, t.set_rules_add, true, self.selected_profile_idx.is_some(), Message::AddAppRule),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(8);

        if self.settings.app_rules.is_empty() {
            rules_col = rules_col.push(text(t.set_rules_empty).size(12).color(pal.text_muted));
        } else {
            for (idx, r) in self.settings.app_rules.iter().enumerate() {
                rules_col = rules_col.push(
                    row![
                        styled_toggler(pal, r.enabled, true, 16.0, move |v| Message::ToggleAppRule(idx, v)),
                        text(r.exe_name.as_str()).size(13).color(pal.text_primary).width(Length::Fill),
                        badge(r.profile_id.clone(), pal.chip_bg, pal.text_primary),
                        action_button(pal, t.delete, false, true, Message::DeleteAppRule(idx)),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                );
            }
        }
        col = col.push(card(pal, rules_col));

        col = col.push(card(
            pal,
            column![
                text(t.set_paths_title).size(14).color(pal.text_primary),
                text(format!("settings.json: {}", settings_path().display())).size(12).color(pal.text_muted),
                text(format!("user profiles: {}", user_profiles_dir().display())).size(12).color(pal.text_muted),
                text(format!("user eq presets: {}", user_eq_presets_dir().display())).size(12).color(pal.text_muted),
            ]
            .spacing(6),
        ));

        col.into()
    }

    fn view_about(&self, pal: Palette) -> Element<'_, Message> {
        let t = i18n::text(self.lang);
        let info_row = |label: &'static str, value: Element<'static, Message>| {
            row![
                text(label).size(13).color(pal.text_primary).width(Length::Fixed(185.0)),
                value,
            ]
            .spacing(12)
            .align_y(Alignment::Center)
        };

        let update_row: Element<'_, Message> = match &self.update_status {
            UpdateStatus::Idle => action_button(pal, t.about_check_updates, false, true, Message::CheckForUpdates),
            UpdateStatus::Checking => action_button(pal, "...", false, false, Message::CheckForUpdates),
            UpdateStatus::UpToDate(tag) => row![
                badge(format!("{}: {tag}", t.about_up_to_date), pal.ok_bg, pal.ok_fg),
                action_button(pal, t.about_check_updates, false, true, Message::CheckForUpdates),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .into(),
            UpdateStatus::Available { latest, .. } => row![
                badge(format!("{}: {latest}", t.about_update_avail), pal.info_bg, pal.info_fg),
                link_button(pal, "GitHub Release", Message::OpenUpdateUrl),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .into(),
            UpdateStatus::Failed(err) => row![
                text(err.as_str()).size(12).color(pal.warn_fg),
                action_button(pal, t.about_check_updates, false, true, Message::CheckForUpdates),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .into(),
        };

        let about_card = card_hero(
            pal,
            column![
                text(t.about_title).size(16).color(pal.text_primary),
                text(t.about_desc).size(12.5).color(pal.text_muted),
                Space::new().height(2),
                info_row(t.about_version, badge(format!("v{}", env!("CARGO_PKG_VERSION")), pal.info_bg, pal.info_fg)),
                info_row(t.about_frontend, text("iced 0.14 / tiny-skia (sbx-command-win)").size(12.5).color(pal.text_muted).into()),
                info_row(
                    t.about_license,
                    row![
                        text(APP_LICENSE).size(12.5).color(pal.text_muted),
                        link_button(pal, t.about_licenses_btn, Message::OpenLicensesUrl),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center)
                    .into(),
                ),
                info_row(t.about_repo, link_button(pal, APP_REPO_URL, Message::OpenRepoUrl)),
                update_row,
                rule::horizontal(1.0).style(move |_| rule::Style {
                    color: pal.border,
                    radius: border::Radius::default(),
                    fill_mode: rule::FillMode::Full,
                    snap: true,
                }),
                text(t.about_disclaimer).size(11.5).color(pal.text_muted),
            ]
            .spacing(10),
        );

        let status_text = match &self.log_status {
            LogStatus::Empty => t.logs_status_empty.to_string(),
            LogStatus::Ready => t.logs_status_ready.to_string(),
            LogStatus::Copied => t.logs_status_copied.to_string(),
            LogStatus::Saved => t.logs_status_saved.to_string(),
            LogStatus::Failed(err) => format!("{}: {err}", t.error_prefix),
        };

        let has_logs = !self.probe_text.is_empty();
        let log_body = container(
            scrollable(
                container(
                    text(self.probe_text.as_str()).font(Font::MONOSPACE).size(12).color(pal.text_primary),
                )
                .padding(12)
                .width(Length::Fill),
            ),
        )
        .width(Length::Fill)
        .height(Length::Fixed(310.0))
        .clip(true)
        .style(move |_| container::Style {
            background: Some(Background::Color(pal.bg)),
            border: Border {
                color: pal.border,
                width: 1.0,
                radius: border::radius(8.0),
            },
            ..Default::default()
        });

        let logs_card = card(
            pal,
            column![
                text(t.logs_title).size(14.5).color(pal.text_primary),
                text(t.logs_desc).size(12).color(pal.text_muted),
                row![
                    action_button(pal, t.logs_collect_btn, true, true, Message::CollectLogs),
                    action_button(pal, t.logs_save_btn, false, has_logs, Message::SaveLogsRequested),
                    action_button(pal, t.logs_copy_btn, false, has_logs, Message::CopyLogs),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                text(status_text).size(12).color(pal.text_muted),
                log_body,
            ]
            .spacing(10),
        );

        column![about_card, logs_card].spacing(14).into()
    }
}

fn toggle_line<'a>(
    pal: Palette,
    label: &'a str,
    value: bool,
    enabled: bool,
    on_toggle: impl Fn(bool) -> Message + 'a,
) -> Element<'a, Message> {
    row![
        styled_toggler(pal, value, enabled, 18.0, on_toggle),
        text(label).size(13).color(if enabled { pal.text_primary } else { pal.text_muted }),
    ]
    .spacing(10)
    .align_y(Alignment::Center)
    .into()
}

struct CvSliderSpec {
    label: &'static str,
    value: f32,
    range: std::ops::RangeInclusive<f32>,
    step: f32,
    enabled: bool,
    readout: String,
    on_slide: fn(f32) -> Message,
}

fn cv_slider<'a>(pal: Palette, spec: CvSliderSpec) -> Element<'a, Message> {
    row![
        text(spec.label).size(12.5).color(pal.text_muted).width(120),
        slider(spec.range, spec.value, spec.on_slide)
            .step(spec.step)
            .on_release(Message::CommitCrystalVoice)
            .style(move |_, status| slider_appearance(pal, spec.enabled, status)),
        text(spec.readout)
            .size(12)
            .color(if spec.enabled { pal.value_fg } else { pal.text_muted })
            .width(64),
    ]
    .spacing(10)
    .align_y(Alignment::Center)
    .into()
}

struct EffectRowSpec<'a> {
    label: &'a str,
    enabled: bool,
    value: f32,
    on_toggle: fn(bool) -> Message,
    on_slide: fn(f32) -> Message,
}

/// Inline clipped selector drawer (2-column scrollable grid + search filter).
/// Avoids `iced::widget::pick_list` overlay scrolling glitches under `tiny-skia`.
fn selector_drawer<'a>(
    pal: Palette,
    placeholder: &'static str,
    filter: &'a str,
    items: &[String],
    selected_idx: Option<usize>,
    on_filter: fn(String) -> Message,
    on_select: fn(String) -> Message,
) -> Element<'a, Message> {
    let needle = filter.trim().to_ascii_lowercase();
    let matched: Vec<(usize, String)> = items
        .iter()
        .enumerate()
        .filter(|(_, name)| needle.is_empty() || name.to_ascii_lowercase().contains(&needle))
        .map(|(idx, name)| (idx, name.clone()))
        .collect();

    let mut grid = column![].spacing(6).width(Length::Fill);
    for pair in matched.chunks(2) {
        let mut r = row![].spacing(6).width(Length::Fill);
        for (idx, name) in pair {
            let active = selected_idx == Some(*idx);
            r = r.push(
                button(text(name.clone()).size(12.5))
                    .width(Length::FillPortion(1))
                    .padding([7, 10])
                    .on_press(on_select(name.clone()))
                    .style(move |_, status| {
                        let bg = if active {
                            pal.accent
                        } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                            pal.chip_hover
                        } else {
                            pal.chip_bg
                        };
                        button::Style {
                            background: Some(Background::Color(bg)),
                            text_color: if active { Color::WHITE } else { pal.text_primary },
                            border: Border {
                                color: if active { pal.accent } else { pal.border },
                                width: 1.0,
                                radius: border::radius(6.0),
                            },
                            ..Default::default()
                        }
                    }),
            );
        }
        if pair.len() == 1 {
            r = r.push(Space::new().width(Length::FillPortion(1)));
        }
        grid = grid.push(r);
    }

    container(
        column![
            text_input(placeholder, filter).on_input(on_filter).size(12.5).padding([6, 10]),
            container(scrollable(container(grid).padding([2, 10])))
                .height(Length::Fixed(210.0))
                .width(Length::Fill)
                .clip(true),
        ]
        .spacing(8),
    )
    .padding(10)
    .width(Length::Fill)
    .clip(true)
    .style(move |_| container::Style {
        background: Some(Background::Color(pal.bg)),
        border: Border {
            color: pal.border,
            width: 1.0,
            radius: border::radius(8.0),
        },
        ..Default::default()
    })
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_settings_keep_exit_on_close_disabled() {
        let win = build_window_settings(false);
        assert!(!win.exit_on_close_request);
        assert!(win.visible);
    }

    #[test]
    fn no_device_diagnostics_lists_endpoints_and_selector() {
        let dialog = NoDeviceDialog {
            detail: "No active supported Sound Blaster Render endpoint found.".to_string(),
            seen_endpoints: vec![
                "Speakers (fifine Ampli3)".to_string(),
                "Realtek Digital Output".to_string(),
            ],
            selector: Some("ae7".to_string()),
            retry_count: 2,
            last_retry_failed: true,
            copied_diag: false,
        };
        let report = build_no_device_diagnostics(&dialog);
        assert!(report.contains("No supported audio card found"));
        assert!(report.contains("Selector: ae7"));
        assert!(report.contains("Retries: 2"));
        assert!(report.contains("Speakers (fifine Ampli3)"));
        assert!(report.contains("Realtek Digital Output"));

        let empty = NoDeviceDialog {
            detail: "none".to_string(),
            seen_endpoints: Vec::new(),
            selector: None,
            retry_count: 0,
            last_retry_failed: false,
            copied_diag: false,
        };
        assert!(build_no_device_diagnostics(&empty).contains("(none)"));
    }

    #[test]
    fn all_13_locales_have_no_device_dialog_strings() {
        for lang in Lang::ALL {
            let t = i18n::text(lang);
            for s in [
                t.no_dev_badge,
                t.no_dev_title,
                t.no_dev_subtitle,
                t.no_dev_desc,
                t.no_dev_supported_label,
                t.no_dev_detected_label,
                t.no_dev_detected_none,
                t.no_dev_selector_label,
                t.no_dev_retry,
                t.no_dev_retry_failed,
                t.no_dev_demo,
                t.no_dev_copy_diag,
                t.no_dev_exit,
                t.about_licenses_btn,
                t.about_disclaimer,
            ] {
                assert!(!s.trim().is_empty(), "empty no_dev string for {lang:?}");
            }
        }
    }
}
