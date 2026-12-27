//! `iced 0.14` (`tiny-skia`) full Stage 3 GUI for Sound Blaster AE-7 on Windows 11.

use std::time::{Duration, Instant};

use iced::widget::{
    Column, Space, button, canvas, column, container, progress_bar, row, rule, scrollable,
    slider, text, text_input, vertical_slider,
};
use iced::{
    Alignment, Background, Border, Color, Element, Font, Length, Size, Subscription, Task, Theme,
    border, clipboard, window,
};

use sbx_win_core::{
    Ae7Backend, Ae7State, AudioQuality, BackendKind, CardModel, DacFilter, DeviceInfo,
    DirectModeState, EQ_BAND_LABELS, EqState, HeadphoneGain, MockBackend, OutputMode,
};
use sbx_win_profiles::{CreativeEqPreset, CreativeProfile, save_profile, user_profiles_dir};

use crate::autostart;
use crate::i18n;
use crate::icons;
use crate::platform_ui::{APP_LICENSE, APP_REPO_URL, open_repo_url, pick_save_log_path, redact_sensitive};
use crate::presets::{load_available_eq_presets, load_available_profiles};
use crate::settings::{
    AppSettings, Lang, LangPreference, ThemePreference, detect_system_dark, load_settings,
    save_settings, settings_path,
};
use crate::style::{
    Palette, action_button, badge, card, card_hero, chip_button, link_button, meter_bar_style,
    nav_button, pill_button, slider_appearance, styled_toggler, warn_banner,
};
use crate::tray_hotkeys::{HOTKEY_SPECS, TrayCommand, TrayController, TrayMenuState};
use crate::ui_eq_curve::EqCurveProgram;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavTab {
    Sbx,
    Equalizer,
    Playback,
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
    SetOutput(OutputMode),
    SetGain(HeadphoneGain),
    SetFilter(DacFilter),
    AudioQualitySelected(AudioQuality),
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
    // Equalizer
    EqToggled(bool),
    EqPresetSelected(String),
    ToggleEqPicker,
    EqFilterChanged(String),
    ApplyEqPreset,
    EqPreampChanged(f32),
    EqBandChanged(usize, f32),
    ResetEqFlat,
    CommitEq,
    // Settings / Tray / Autostart / Hotkeys
    ToggleAutostart(bool),
    ToggleMinimizeToTray(bool),
    ToggleStartMinimized(bool),
    ToggleHotkeys(bool),
    // About & Diagnostics Collector
    CollectLogs,
    SaveLogsRequested,
    CopyLogs,
    OpenRepoUrl,
}

struct SbxWinApp {
    backend: Box<dyn Ae7Backend>,
    state: Ae7State,
    settings: AppSettings,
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
    profiles: Vec<CreativeProfile>,
    selected_profile_idx: Option<usize>,
    profile_picker_open: bool,
    profile_filter: String,
    new_profile_name: String,
    eq_presets: Vec<CreativeEqPreset>,
    selected_eq_preset_idx: Option<usize>,
    eq_picker_open: bool,
    eq_filter: String,
    available_qualities: Vec<AudioQuality>,
    available_devices: Vec<DeviceInfo>,
    committed_sbx: sbx_win_core::SbxSettings,
    last_local_write: Option<Instant>,
    eq_curve_cache: canvas::Cache,
}

pub fn run_gui(
    force_mock: bool,
    start_minimized_arg: bool,
    device_selector: Option<String>,
    mock_model: Option<CardModel>,
) -> iced::Result {
    let settings = load_settings();
    // Only hide on boot when launched explicitly with `--minimized` (e.g. from HKCU autostart).
    // Manual launches from a shortcut should always open the window visibly.
    let hide_on_boot = start_minimized_arg;

    let icon = window::icon::from_rgba(include_bytes!("../assets/icon32.rgba").to_vec(), 32, 32).ok();

    let win = window::Settings {
        size: Size::new(1120.0, 740.0),
        min_size: Some(Size::new(920.0, 600.0)),
        visible: !hide_on_boot || cfg!(not(windows)),
        icon,
        ..window::Settings::default()
    };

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
    .exit_on_close_request(false)
    .window(win)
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

impl SbxWinApp {
    fn boot(
        force_mock: bool,
        mut settings: AppSettings,
        hide_on_boot: bool,
        device_selector: Option<String>,
        mock_model: Option<CardModel>,
    ) -> Self {
        let mut last_error = None;
        let sim_model = mock_model.unwrap_or(CardModel::Ae7);
        let mut backend: Box<dyn Ae7Backend> = if force_mock {
            Box::new(MockBackend::with_model(sim_model))
        } else {
            #[cfg(windows)]
            {
                match sbx_win_core::win::WinAe7Backend::open_with_selector(device_selector.as_deref()) {
                    Ok(b) => Box::new(b),
                    Err(e) => {
                        eprintln!("[sbx-command-win] Live backend unavailable ({e}); falling back to mock.");
                        last_error = Some(e.to_string());
                        Box::new(MockBackend::with_model(sim_model))
                    }
                }
            }
            #[cfg(not(windows))]
            {
                let _ = device_selector;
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
        let initial_tray_state = TrayMenuState {
            lang_ru: lang == Lang::Ru,
            output_mode: state.output_mode,
            is_direct: state.direct_mode.is_direct(),
            scout_enabled: state.sbx.scout_enabled,
            muted: state.muted,
            profile_names: profiles.iter().map(CreativeProfile::display_name).collect(),
            active_profile_index: selected_profile_idx,
        };
        let tray = TrayController::start(settings.hotkeys_enabled, initial_tray_state);
        if tray.is_none() && hide_on_boot {
            settings.start_minimized = false;
        }
        let window_hidden = tray.is_some() && hide_on_boot;

        let committed_sbx = state.sbx.clone();
        Self {
            backend,
            state,
            settings,
            system_dark: None,
            lang,
            theme_picker_open: false,
            lang_picker_open: false,
            tray,
            window_hidden,
            tab: NavTab::Sbx,
            last_error,
            status_notice: None,
            probe_text: String::new(),
            log_status: LogStatus::Empty,
            profiles,
            selected_profile_idx,
            profile_picker_open: false,
            profile_filter: String::new(),
            new_profile_name: String::new(),
            eq_presets,
            selected_eq_preset_idx,
            eq_picker_open: false,
            eq_filter: String::new(),
            available_qualities,
            available_devices,
            committed_sbx,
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

    fn tr(&self, ru: &'static str, en: &'static str) -> &'static str {
        if self.lang == Lang::Ru { ru } else { en }
    }

    fn title(&self) -> String {
        format!("sbx-command-win — {}", self.state.endpoint_name)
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
            tray.update_state(TrayMenuState {
                lang_ru: self.lang == Lang::Ru,
                output_mode: self.state.output_mode,
                is_direct: self.state.direct_mode.is_direct(),
                scout_enabled: self.state.sbx.scout_enabled,
                muted: self.state.muted,
                profile_names: self.profiles.iter().map(CreativeProfile::display_name).collect(),
                active_profile_index: self.selected_profile_idx,
            });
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

    fn commit_sbx(&mut self) {
        match self.backend.apply_sbx_delta(&self.committed_sbx, &self.state.sbx) {
            Ok(()) => {
                self.committed_sbx = self.state.sbx.clone();
                self.last_local_write = Some(Instant::now());
                self.last_error = None;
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
            self.last_error = None;
            self.eq_curve_cache.clear();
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
                self.last_local_write = Some(Instant::now());
                self.selected_profile_idx = Some(idx);
                self.settings.active_profile_id = Some(profile.id.clone());
                save_settings(&self.settings);
                self.status_notice = Some(format!(
                    "{}: {}",
                    i18n::text(self.lang).sbx_profile_active,
                    profile.display_name()
                ));
                self.last_error = None;
                self.sync_tray();
            }
            Err(e) => self.last_error = Some(e.to_string()),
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
                    self.last_local_write = Some(Instant::now());
                    self.last_error = None;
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

    fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::SelectTab(tab) => {
                self.tab = tab;
            }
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
            }
            Message::SystemThemeChanged(mode) => {
                self.system_dark = match mode {
                    iced::theme::Mode::Dark => Some(true),
                    iced::theme::Mode::Light => Some(false),
                    iced::theme::Mode::None => None,
                };
                self.eq_curve_cache.clear();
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
                            let hints = self.state.card_model.product_dirs();
                            self.profiles = load_available_profiles(hints);
                            self.selected_profile_idx = self
                                .settings
                                .active_profile_id
                                .as_deref()
                                .and_then(|pid| {
                                    self.profiles.iter().position(|p| p.id.eq_ignore_ascii_case(pid))
                                })
                                .or(if self.profiles.is_empty() { None } else { Some(0) });
                            self.eq_presets = load_available_eq_presets(hints);
                            self.selected_eq_preset_idx = self
                                .eq_presets
                                .iter()
                                .position(|p| p.id.eq_ignore_ascii_case("Flat"))
                                .or(if self.eq_presets.is_empty() { None } else { Some(0) });
                            self.profile_picker_open = false;
                            self.eq_picker_open = false;
                            self.profile_filter.clear();
                            self.eq_filter.clear();
                            self.status_notice = Some(format!(
                                "{}: {}",
                                self.tr("Выбрано устройство", "Active device"),
                                self.state.card_model.display_name()
                            ));
                            self.sync_tray();
                        }
                        Err(e) => {
                            self.last_error = Some(e.to_string());
                        }
                    }
                }
                #[cfg(not(windows))]
                {
                    let _ = id;
                }
            }
            Message::Refresh => self.refresh_snapshot_inner(true),
            Message::Tick => {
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
            // SBX & Scout
            Message::SbxMasterToggled(on) => match self.backend.set_sbx_master(on) {
                Ok(()) => {
                    self.state.sbx.master_enabled = on;
                    self.committed_sbx.master_enabled = on;
                    self.last_local_write = Some(Instant::now());
                    self.last_error = None;
                    self.sync_tray();
                }
                Err(e) => self.last_error = Some(e.to_string()),
            },
            Message::ScoutToggled(on) => match self.backend.set_scout_mode(on) {
                Ok(()) => {
                    self.state.sbx.scout_enabled = on;
                    self.committed_sbx.scout_enabled = on;
                    self.last_local_write = Some(Instant::now());
                    self.last_error = None;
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
                self.selected_profile_idx = self
                    .profiles
                    .iter()
                    .position(|p| p.display_name() == name);
                self.profile_picker_open = false;
            }
            Message::ToggleProfilePicker => {
                self.profile_picker_open = !self.profile_picker_open;
            }
            Message::ProfileFilterChanged(s) => self.profile_filter = s,
            Message::ApplySelectedProfile => {
                if let Some(idx) = self.selected_profile_idx {
                    self.apply_profile_by_idx(idx);
                }
            }
            Message::NewProfileNameChanged(s) => self.new_profile_name = s,
            Message::SaveCustomProfile => {
                let raw_name = self.new_profile_name.trim();
                let safe_id: String = raw_name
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
                    .to_string();
                let is_reserved = matches!(
                    safe_id.to_ascii_uppercase().as_str(),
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
                );
                if raw_name.is_empty() || safe_id.is_empty() {
                    self.last_error = Some(
                        self.tr(
                            "Введите корректное имя профиля (латиница, цифры, '-' или '_').",
                            "Enter a valid profile name (letters, digits, '-' or '_').",
                        )
                        .to_string(),
                    );
                } else if is_reserved {
                    self.last_error = Some(
                        self.tr(
                            "Это имя зарезервировано системой Windows.",
                            "That profile name is reserved by Windows.",
                        )
                        .to_string(),
                    );
                } else if self
                    .profiles
                    .iter()
                    .any(|p| p.id.eq_ignore_ascii_case(&safe_id) && p.name != raw_name)
                {
                    self.last_error = Some(
                        self.tr(
                            "Конфликт имени файла профиля — выберите другое имя.",
                            "Profile filename collision — choose a different name.",
                        )
                        .to_string(),
                    );
                } else {
                    let profile = CreativeProfile::from_sbx(&safe_id, raw_name, &self.state.sbx);
                    let path = user_profiles_dir().join(format!("{safe_id}.json"));
                    match save_profile(&path, &profile) {
                        Ok(()) => {
                            self.new_profile_name.clear();
                            self.profiles = load_available_profiles(self.state.card_model.product_dirs());
                            self.selected_profile_idx =
                                self.profiles.iter().position(|p| p.id == safe_id);
                            self.settings.active_profile_id = Some(safe_id);
                            save_settings(&self.settings);
                            self.status_notice = Some(format!(
                                "{}: {}",
                                self.tr("Сохранён профиль", "Saved profile"),
                                path.display()
                            ));
                            self.last_error = None;
                            self.sync_tray();
                        }
                        Err(e) => self.last_error = Some(format!("Save failed: {e}")),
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
                self.selected_eq_preset_idx = self
                    .eq_presets
                    .iter()
                    .position(|p| p.display_name() == name);
                self.eq_picker_open = false;
            }
            Message::ToggleEqPicker => {
                self.eq_picker_open = !self.eq_picker_open;
            }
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
            // Settings
            Message::ToggleAutostart(on) => {
                match autostart::set_enabled(on, self.settings.start_minimized) {
                    Ok(()) => {
                        self.last_error = None;
                    }
                    Err(e) => self.last_error = Some(e),
                }
            }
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
            Message::CollectLogs => self.run_probe(),
            Message::SaveLogsRequested => {
                if !self.probe_text.is_empty() {
                    let title = self.tr(
                        "Сохранить отчёт диагностики",
                        "Save diagnostic report",
                    );
                    match pick_save_log_path(title) {
                        Ok(Some(path)) => {
                            if let Ok(meta) = std::fs::symlink_metadata(&path)
                                && (!meta.file_type().is_file() || meta.file_type().is_symlink())
                            {
                                self.log_status = LogStatus::Failed(
                                    "Refusing to overwrite non-regular file or symlink".to_string(),
                                );
                            } else {
                                match sbx_win_profiles::atomic_write(
                                    &path,
                                    self.probe_text.as_bytes(),
                                ) {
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
        }
        Task::none()
    }

    fn run_probe(&mut self) {
        match self.backend.probe_report() {
            Ok(report) => {
                let header = format!(
                    "sbx-command-win v{}\nRepository: {APP_REPO_URL}\nLicense: {APP_LICENSE}\nOS: {} ({})\nsettings.json: {}\nuser profiles: {}\n\n",
                    env!("CARGO_PKG_VERSION"),
                    std::env::consts::OS,
                    std::env::consts::ARCH,
                    settings_path().display(),
                    user_profiles_dir().display(),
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

        // Top Header Bar (matching sbx-command; left side stays empty when no alert/notice)
        let left_slot: Element<'_, Message> = if let Some(err) = &self.last_error {
            text(err.as_str()).size(12).color(pal.warn_fg).into()
        } else if let Some(notice) = &self.status_notice {
            text(notice.as_str()).size(12).color(pal.text_muted).into()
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
                container(left_slot).width(Length::FillPortion(2)),
                column![
                    text("SBX Command").size(13.5).color(pal.text_primary),
                    text(t.app_subtitle).size(11).color(pal.text_muted),
                ]
                .align_x(Alignment::Center)
                .width(Length::FillPortion(3)),
                row![
                    Space::new().width(Length::Fill),
                    text(t.theme_label).size(11.5).color(pal.text_muted),
                    chip_button(
                        pal,
                        format!(
                            "{cur_theme_lbl}  {}",
                            if self.theme_picker_open { "▲" } else { "▼" }
                        ),
                        self.theme_picker_open,
                        true,
                        Message::ToggleThemePicker,
                    ),
                    text(t.lang_label).size(11.5).color(pal.text_muted),
                    chip_button(
                        pal,
                        format!(
                            "{cur_lang_lbl}  {}",
                            if self.lang_picker_open { "▲" } else { "▼" }
                        ),
                        self.lang_picker_open,
                        true,
                        Message::ToggleLangPicker,
                    ),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .width(Length::FillPortion(4)),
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
                r = r.push(chip_button(
                    pal,
                    lbl,
                    self.settings.theme == pref,
                    true,
                    Message::SelectTheme(pref),
                ));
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
                        container(chip_button(
                            pal,
                            lbl,
                            self.settings.lang == pref,
                            true,
                            Message::SelectLang(pref),
                        ))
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

        // Branded Sidebar Device Card (matching sbx-command)
        let (badge_txt, badge_bg, badge_fg) = match self.backend.kind() {
            BackendKind::WindowsSoundCore if self.state.card_model.is_verified() => (
                "ISoundCore",
                pal.ok_bg,
                pal.ok_fg,
            ),
            BackendKind::WindowsSoundCore => (
                "ISoundCore • Exp.",
                pal.warn_bg,
                pal.warn_fg,
            ),
            BackendKind::WindowsCoreAudioOnly => (
                self.tr("Только чтение", "Read-only"),
                pal.warn_bg,
                pal.warn_fg,
            ),
            BackendKind::Mock => (
                self.tr("Симулятор", "Simulator"),
                pal.info_bg,
                pal.info_fg,
            ),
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
        let cap_txt = format!("{mode_txt} • {api_txt}");
        let card_title = self.state.card_model.display_name().to_ascii_uppercase();
        let brand_card = container(
            column![
                row![
                    icons::icon(icons::APP_ICON_SVG, 24.0, None),
                    text(card_title)
                        .size(12)
                        .color(pal.text_primary),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                badge(badge_txt, badge_bg, badge_fg),
                text(cap_txt).size(11).color(pal.text_muted),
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
                nav_button(
                    pal,
                    icons::NAV_SBX_SVG,
                    "SBX Acoustic Engine",
                    self.tab == NavTab::Sbx,
                    Message::SelectTab(NavTab::Sbx),
                ),
                nav_button(
                    pal,
                    icons::NAV_EQ_SVG,
                    t.nav_eq,
                    self.tab == NavTab::Equalizer,
                    Message::SelectTab(NavTab::Equalizer),
                ),
                nav_button(
                    pal,
                    icons::NAV_PLAYBACK_SVG,
                    t.nav_playback,
                    self.tab == NavTab::Playback,
                    Message::SelectTab(NavTab::Playback),
                ),
                nav_button(
                    pal,
                    icons::NAV_SETTINGS_SVG,
                    t.nav_settings,
                    self.tab == NavTab::Settings,
                    Message::SelectTab(NavTab::Settings),
                ),
                nav_button(
                    pal,
                    icons::NAV_ABOUT_SVG,
                    t.nav_about,
                    self.tab == NavTab::About,
                    Message::SelectTab(NavTab::About),
                ),
                Space::new().height(Length::Fill),
                text(format!("v{}", env!("CARGO_PKG_VERSION")))
                    .size(11)
                    .color(pal.text_muted),
            ]
            .spacing(8),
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
            NavTab::Settings => self.view_settings(pal),
            NavTab::About => self.view_about(pal),
        };

        let viewport = scrollable(container(tab_page).padding([16, 18]).width(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill);

        // Persistent Bottom Control Footer (matching sbx-command)
        let caps = self.state.caps;
        let pct = (self.state.volume_scalar * 100.0).round() as u32;
        let footer = container(
            row![
                chip_button(
                    pal,
                    t.footer_speakers,
                    self.state.output_mode == OutputMode::Speakers,
                    caps.has_output_select,
                    Message::SetOutput(OutputMode::Speakers),
                ),
                chip_button(
                    pal,
                    t.footer_headphones,
                    self.state.output_mode == OutputMode::Headphones,
                    caps.has_output_select,
                    Message::SetOutput(OutputMode::Headphones),
                ),
                text(t.footer_direct_mode).size(12.5).color(if caps.has_direct_mode {
                    pal.text_primary
                } else {
                    pal.text_muted
                }),
                styled_toggler(
                    pal,
                    self.state.direct_mode.is_direct(),
                    caps.has_direct_mode,
                    20.0,
                    |on| {
                        Message::SetDirectMode(if on {
                            DirectModeState::DirectMode
                        } else {
                            DirectModeState::DspMode
                        })
                    },
                ),
                text(t.footer_master)
                    .size(12.5)
                    .color(pal.text_primary),
                styled_toggler(pal, !self.state.muted, true, 20.0, |_| Message::ToggleMute),
                slider(0.0..=1.0, self.state.volume_scalar, Message::VolumeChanged)
                    .step(0.01_f32)
                    .width(Length::Fill)
                    .style(move |_, status| slider_appearance(pal, true, status)),
                text(format!("{pct}%"))
                    .size(13)
                    .color(if self.state.muted {
                        pal.warn_fg
                    } else {
                        pal.value_fg
                    })
                    .width(Length::Fixed(46.0)),
                chip_button(pal, t.footer_sync, false, true, Message::Refresh),
            ]
            .spacing(12)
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
        root_col = root_col.push(body).push(hdivider()).push(footer);

        container(root_col)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(pal.bg)),
                ..Default::default()
            })
            .into()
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
        let caps = self.state.caps;
        let mut col = self.view_alerts(pal).spacing(10);
        for w in &self.state.warnings {
            col = col.push(warn_banner(pal, w.as_str()));
        }

        if self.available_devices.len() > 1 {
            let mut dev_row = row![].spacing(8).align_y(Alignment::Center);
            for dev in &self.available_devices {
                let dup_model = self
                    .available_devices
                    .iter()
                    .filter(|other| other.model == dev.model)
                    .count()
                    > 1;
                let base_label = if dup_model {
                    dev.friendly_name.as_str()
                } else {
                    dev.model.display_name()
                };
                let label = if dev.model.is_verified() {
                    base_label.to_string()
                } else {
                    format!("{base_label} (Exp.)")
                };
                dev_row = dev_row.push(chip_button(
                    pal,
                    label,
                    dev.id == self.state.endpoint_id,
                    true,
                    Message::SelectDevice(dev.id.clone()),
                ));
            }
            col = col.push(card(
                pal,
                column![
                    text(self.tr("Устройства Sound Blaster", "Sound Blaster Devices"))
                        .size(14)
                        .color(pal.text_primary),
                    scrollable(dev_row).direction(scrollable::Direction::Horizontal(
                        scrollable::Scrollbar::new(),
                    )),
                ]
                .spacing(8),
            ));
        }

        let cur_q = self.state.device_format;
        let mut bits_row = row![
            text(self.tr("Битность", "Bit Depth"))
                .size(12)
                .color(pal.text_muted)
                .width(105),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        for bits in AudioQuality::CANDIDATE_BITS {
            let candidate = AudioQuality::new(bits, cur_q.sample_rate_hz);
            let supported = self.available_qualities.is_empty()
                || self.available_qualities.contains(&candidate);
            let label = format!("{bits} bit");
            bits_row = bits_row.push(if supported {
                pill_button(
                    pal,
                    label,
                    cur_q.bit_depth == bits,
                    Message::AudioQualitySelected(candidate),
                )
            } else {
                badge(label, pal.chip_bg, pal.text_muted)
            });
        }

        let mut rate_row = row![
            text(self.tr("Частота", "Sample Rate"))
                .size(12)
                .color(pal.text_muted)
                .width(105),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        for rate in AudioQuality::CANDIDATE_RATES {
            let candidate = AudioQuality::new(cur_q.bit_depth, rate);
            let supported = self.available_qualities.is_empty()
                || self.available_qualities.contains(&candidate);
            let rate_lbl = match rate {
                44_100 => "44.1 kHz".to_string(),
                88_200 => "88.2 kHz".to_string(),
                hz => format!("{} kHz", hz / 1000),
            };
            rate_row = rate_row.push(if supported {
                pill_button(
                    pal,
                    rate_lbl,
                    cur_q.sample_rate_hz == rate,
                    Message::AudioQualitySelected(candidate),
                )
            } else {
                badge(rate_lbl, pal.chip_bg, pal.text_muted)
            });
        }

        col = col.push(card_hero(
            pal,
            column![
                row![
                    text(self.tr("Активный Render endpoint", "Active Render Endpoint"))
                        .size(14)
                        .color(pal.text_muted),
                    Space::new().width(Length::Fill),
                    badge(
                        if self.state.is_default_render {
                            self.tr("По умолчанию", "Default")
                        } else {
                            self.tr("Не основной", "Not default")
                        },
                        if self.state.is_default_render { pal.ok_bg } else { pal.chip_bg },
                        if self.state.is_default_render { pal.ok_fg } else { pal.text_muted },
                    ),
                ]
                .align_y(Alignment::Center),
                row![
                    text(self.state.mix_format.display_compact())
                        .size(21)
                        .color(pal.text_primary),
                    Space::new().width(Length::Fill),
                    badge(cur_q.format_label(), pal.info_bg, pal.info_fg),
                ]
                .align_y(Alignment::Center),
                text(format!("ID: {}", self.state.endpoint_id))
                    .size(11)
                    .color(pal.text_muted),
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
                    text(self.tr("Уровень сигнала (пик-метр)", "Output Level & Peak Meter"))
                        .size(15)
                        .color(pal.text_primary),
                    Space::new().width(Length::Fill),
                    text(format!("{pct}%"))
                        .size(14)
                        .color(if self.state.muted { pal.warn_fg } else { pal.value_fg }),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
                row![
                    text(self.tr("Пик", "Peak")).size(12).color(pal.text_muted),
                    progress_bar(0.0..=1.0, self.state.peak_level)
                        .length(Length::Fill)
                        .girth(10)
                        .style(meter_bar_style(pal, self.state.peak_level)),
                    text(format!("{:.0}%", self.state.peak_level * 100.0))
                        .size(12)
                        .color(pal.text_muted)
                        .width(42),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            ]
            .spacing(10),
        ));

        let mut gain_row = row![
            text(self.tr("Headphone Gain (Xamp)", "Headphone Gain (Xamp)"))
                .size(13)
                .color(pal.text_muted)
                .width(180),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        for g in HeadphoneGain::ALL {
            let label = if self.lang == Lang::Ru {
                g.label_ru()
            } else {
                g.label_en()
            };
            gain_row = gain_row.push(chip_button(
                pal,
                label,
                self.state.headphone_gain == g,
                caps.has_hp_gain,
                Message::SetGain(g),
            ));
        }

        let mut filter_row = row![
            text(self.tr("ESS SABRE DAC Filter", "ESS SABRE DAC Filter"))
                .size(13)
                .color(pal.text_muted)
                .width(180),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        for f in DacFilter::ALL {
            let label = if self.lang == Lang::Ru {
                f.label_ru()
            } else {
                f.label_en()
            };
            filter_row = filter_row.push(chip_button(
                pal,
                label,
                self.state.dac_filter == f,
                caps.has_dac_filter,
                Message::SetFilter(f),
            ));
        }

        col = col.push(card(
            pal,
            column![
                text(self.tr("Выход, усилитель и ЦАП", "Output, Amp & DAC"))
                    .size(15)
                    .color(pal.text_primary),
                row![
                    text(self.tr("Активный выход", "Active Output"))
                        .size(13)
                        .color(pal.text_muted)
                        .width(180),
                    chip_button(
                        pal,
                        i18n::text(self.lang).footer_speakers,
                        self.state.output_mode == OutputMode::Speakers,
                        caps.has_output_select,
                        Message::SetOutput(OutputMode::Speakers),
                    ),
                    chip_button(
                        pal,
                        i18n::text(self.lang).footer_headphones,
                        self.state.output_mode == OutputMode::Headphones,
                        caps.has_output_select,
                        Message::SetOutput(OutputMode::Headphones),
                    ),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                rule::horizontal(1),
                gain_row,
                filter_row,
            ]
            .spacing(10),
        ));

        col = col.push(card(
            pal,
            column![
                text(self.tr(
                    "Режим обработки (общий для всей карты)",
                    "Processing Mode (Card-wide)",
                ))
                .size(15)
                .color(pal.text_primary),
                row![
                    text(self.tr("Direct Mode", "Direct Mode"))
                        .size(13)
                        .color(pal.text_muted)
                        .width(180),
                    chip_button(
                        pal,
                        self.tr("DSP (эффекты, 96 kHz 6ch)", "DSP Mode (96 kHz 6ch)"),
                        !self.state.direct_mode.is_direct(),
                        caps.has_direct_mode,
                        Message::SetDirectMode(DirectModeState::DspMode),
                    ),
                    chip_button(
                        pal,
                        self.tr(
                            "Direct Stereo (до 384 kHz 2ch)",
                            "Direct Stereo (up to 384 kHz 2ch)",
                        ),
                        self.state.direct_mode.is_direct(),
                        caps.has_direct_mode,
                        Message::SetDirectMode(DirectModeState::DirectMode),
                    ),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                if !caps.has_direct_mode {
                    text(self.tr(
                        "Переключение Direct Mode (0x90000000) не объявлено драйвером для этой карты.",
                        "Direct Mode switching (0x90000000) is not exposed by the driver for this card.",
                    ))
                    .size(12)
                    .color(pal.text_muted)
                } else if self.state.direct_mode.effects_locked() {
                    text(self.tr(
                        "Включён Direct Mode (общий для Speakers и Headphones): SBX, эквалайзер и Scout Mode отключены драйвером.",
                        "Direct Mode is ON (global for Speakers & Headphones): SBX, EQ, and Scout Mode are bypassed by the driver.",
                    ))
                    .size(12)
                    .color(pal.warn_fg)
                } else {
                    text(self.tr(
                        "В DSP-режиме (общий для Speakers и Headphones) доступны SBX, эквалайзер и Scout Mode.",
                        "In DSP Mode (global for Speakers & Headphones), SBX, EQ, and Scout Mode are active.",
                    ))
                    .size(12)
                    .color(pal.text_muted)
                },
            ]
            .spacing(10),
        ));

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
            text(spec.label)
                .size(13)
                .color(if locked { pal.text_muted } else { pal.text_primary })
                .width(140),
            ctrl,
            text(pct)
                .size(13)
                .color(if locked { pal.text_muted } else { pal.value_fg })
                .width(46),
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .into()
    }

    fn view_sbx(&self, pal: Palette) -> Element<'_, Message> {
        let caps = self.state.caps;
        let locked = self.state.direct_mode.effects_locked();
        let mut col = self.view_alerts(pal).spacing(10);

        if locked {
            col = col.push(warn_banner(
                pal,
                self.tr(
                    "Direct Mode включён — SBX и Scout Mode заблокированы. Переключитесь в DSP Mode на нижней панели.",
                    "Direct Mode is ON — SBX and Scout Mode are locked. Switch to DSP Mode using the bottom bar.",
                ),
            ));
        }
        if !caps.has_any_sbx() && !caps.has_scout {
            col = col.push(warn_banner(
                pal,
                self.tr(
                    "Драйвер не сообщил о поддержке SBX/Scout через ISoundCore для этого устройства.",
                    "ISoundCore did not report SBX or Scout Mode support for this device.",
                ),
            ));
        }

        // Profiles card (inline clipped drawer avoids iced_tiny_skia pick_list scroll artifacts)
        let profile_names: Vec<String> = self
            .profiles
            .iter()
            .map(CreativeProfile::display_name)
            .collect();
        let t = i18n::text(self.lang);
        let sel_profile = self
            .selected_profile_idx
            .and_then(|i| profile_names.get(i))
            .cloned()
            .unwrap_or_else(|| t.select.to_string());

        let mut profile_card = column![
            row![
                text(t.sbx_profiles)
                    .size(15)
                    .color(pal.text_primary),
                Space::new().width(Length::Fill),
                badge(
                    format!("{}: {}", t.available, profile_names.len()),
                    pal.info_bg,
                    pal.info_fg,
                ),
            ]
            .align_y(Alignment::Center),
            row![
                pill_button(
                    pal,
                    format!(
                        "{sel_profile}  {}",
                        if self.profile_picker_open { "▲" } else { "▼" }
                    ),
                    self.profile_picker_open,
                    Message::ToggleProfilePicker,
                ),
                action_button(
                    pal,
                    t.apply,
                    true,
                    !locked && caps.has_any_sbx() && self.selected_profile_idx.is_some(),
                    Message::ApplySelectedProfile,
                ),
                Space::new().width(12),
                text_input(t.sbx_profile_placeholder, &self.new_profile_name)
                    .on_input(Message::NewProfileNameChanged)
                    .width(Length::Fill),
                action_button(
                    pal,
                    t.sbx_save_profile,
                    false,
                    true,
                    Message::SaveCustomProfile,
                ),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(10);

        if self.profile_picker_open {
            profile_card = profile_card.push(selector_drawer(
                pal,
                self.tr("Поиск профиля...", "Filter profiles..."),
                &self.profile_filter,
                &profile_names,
                self.selected_profile_idx,
                Message::ProfileFilterChanged,
                Message::ProfileSelected,
            ));
        }

        col = col.push(card_hero(pal, profile_card));

        // Master + Scout Mode card
        col = col.push(card(
            pal,
            row![
                row![
                    styled_toggler(
                        pal,
                        self.state.sbx.master_enabled,
                        !locked && caps.has_sbx_master,
                        20.0,
                        Message::SbxMasterToggled,
                    ),
                    text(self.tr("SBX Master (THX)", "SBX Master (THX)"))
                        .size(14)
                        .color(if caps.has_sbx_master { pal.text_primary } else { pal.text_muted }),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
                Space::new().width(Length::Fill),
                row![
                    styled_toggler(
                        pal,
                        self.state.sbx.scout_enabled,
                        !locked && caps.has_scout,
                        20.0,
                        Message::ScoutToggled,
                    ),
                    text("Scout Mode")
                        .size(14)
                        .color(if caps.has_scout { pal.text_primary } else { pal.text_muted }),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            ]
            .align_y(Alignment::Center),
        ));

        // Acoustic Engine parameters
        let s = &self.state.sbx;
        let bass_locked = locked || !caps.has_bass;
        let xover_ctrl: Element<'_, Message> = if bass_locked {
            progress_bar(10.0..=1000.0, s.bass_xover_hz)
                .length(180)
                .girth(8)
                .into()
        } else {
            slider(10.0..=1000.0, s.bass_xover_hz, Message::BassXover)
                .step(1.0_f32)
                .on_release(Message::CommitSbx)
                .width(180)
                .style(move |_, status| slider_appearance(pal, true, status))
                .into()
        };

        let svm_modes = row![
            text(self.tr("Режим Smart Vol", "Smart Vol Mode"))
                .size(12)
                .color(pal.text_muted),
            pill_button(
                pal,
                self.tr("Обычный", "Normal"),
                s.svm_mode == 0,
                Message::SvmMode(0),
            ),
            pill_button(
                pal,
                self.tr("Громкий", "Loud"),
                s.svm_mode == 1,
                Message::SvmMode(1),
            ),
            pill_button(
                pal,
                self.tr("Ночной", "Night"),
                s.svm_mode == 2,
                Message::SvmMode(2),
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        col = col.push(card(
            pal,
            column![
                text("SBX Acoustic Engine").size(15).color(pal.text_primary),
                self.effect_row(
                    pal,
                    EffectRowSpec {
                        label: "Surround",
                        enabled: s.surround_enabled,
                        value: s.surround_level,
                        on_toggle: Message::SurroundToggled,
                        on_slide: Message::SurroundLevel,
                    },
                    locked || !caps.has_surround,
                ),
                self.effect_row(
                    pal,
                    EffectRowSpec {
                        label: "Crystalizer",
                        enabled: s.crystalizer_enabled,
                        value: s.crystalizer_level,
                        on_toggle: Message::CrystalizerToggled,
                        on_slide: Message::CrystalizerLevel,
                    },
                    locked || !caps.has_crystalizer,
                ),
                self.effect_row(
                    pal,
                    EffectRowSpec {
                        label: "Bass (X-Bass)",
                        enabled: s.bass_enabled,
                        value: s.bass_level,
                        on_toggle: Message::BassToggled,
                        on_slide: Message::BassLevel,
                    },
                    bass_locked,
                ),
                row![
                    Space::new().width(188),
                    text(self.tr("Частота среза (XOver)", "Crossover (XOver)"))
                        .size(12)
                        .color(pal.text_muted),
                    xover_ctrl,
                    text(format!("{:.0} Hz", s.bass_xover_hz))
                        .size(12)
                        .color(pal.text_muted)
                        .width(64),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
                self.effect_row(
                    pal,
                    EffectRowSpec {
                        label: "Smart Volume",
                        enabled: s.svm_enabled,
                        value: s.svm_level,
                        on_toggle: Message::SvmToggled,
                        on_slide: Message::SvmLevel,
                    },
                    locked || !caps.has_svm,
                ),
                if !locked && caps.has_svm {
                    container(svm_modes).padding([0, 0]).into()
                } else {
                    Element::from(Space::new().height(0))
                },
                self.effect_row(
                    pal,
                    EffectRowSpec {
                        label: "Dialog+",
                        enabled: s.dialog_plus_enabled,
                        value: s.dialog_plus_level,
                        on_toggle: Message::DialogPlusToggled,
                        on_slide: Message::DialogPlusLevel,
                    },
                    locked || !caps.has_dialog_plus,
                ),
            ]
            .spacing(10),
        ));

        col.into()
    }

    fn view_equalizer(&self, pal: Palette) -> Element<'_, Message> {
        let locked = self.state.direct_mode.effects_locked() || !self.state.caps.has_eq;
        let mut col = self.view_alerts(pal).spacing(10);

        if self.state.direct_mode.effects_locked() {
            col = col.push(warn_banner(
                pal,
                self.tr(
                    "Direct Mode включён — 10-полосный эквалайзер заблокирован. Переключитесь в DSP Mode.",
                    "Direct Mode is ON — the 10-band EQ is locked. Switch to DSP Mode.",
                ),
            ));
        } else if !self.state.caps.has_eq {
            col = col.push(warn_banner(
                pal,
                self.tr(
                    "Драйвер не сообщил о поддержке 10-полосного эквалайзера через ISoundCore для этого устройства.",
                    "ISoundCore did not report 10-band EQ support for this device.",
                ),
            ));
        }

        let preset_names: Vec<String> = self
            .eq_presets
            .iter()
            .map(CreativeEqPreset::display_name)
            .collect();
        let t = i18n::text(self.lang);
        let sel_preset = self
            .selected_eq_preset_idx
            .and_then(|i| preset_names.get(i))
            .cloned()
            .unwrap_or_else(|| t.select.to_string());

        let mut eq_top = column![
            row![
                styled_toggler(
                    pal,
                    self.state.eq.enabled,
                    !locked,
                    20.0,
                    Message::EqToggled,
                ),
                text(t.eq_title)
                    .size(15)
                    .color(pal.text_primary),
                Space::new().width(Length::Fill),
                pill_button(
                    pal,
                    format!(
                        "{sel_preset}  {}",
                        if self.eq_picker_open { "▲" } else { "▼" }
                    ),
                    self.eq_picker_open,
                    Message::ToggleEqPicker,
                ),
                action_button(
                    pal,
                    t.apply,
                    true,
                    !locked && self.selected_eq_preset_idx.is_some(),
                    Message::ApplyEqPreset,
                ),
                action_button(
                    pal,
                    "Flat",
                    false,
                    !locked,
                    Message::ResetEqFlat,
                ),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(10);

        if self.eq_picker_open {
            eq_top = eq_top.push(selector_drawer(
                pal,
                self.tr("Поиск EQ-пресета...", "Filter EQ presets..."),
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
                            Element::from(
                                progress_bar(-12.0..=12.0, self.state.eq.preamp_db)
                                    .length(Length::Fill)
                                    .girth(8),
                            )
                        } else {
                            Element::from(
                                slider(-12.0..=12.0, self.state.eq.preamp_db, Message::EqPreampChanged)
                                    .step(1.0_f32)
                                    .on_release(Message::CommitEq)
                                    .style(move |_, status| slider_appearance(pal, true, status)),
                            )
                        },
                        text(format!("{:+.0} dB", self.state.eq.preamp_db))
                            .size(13)
                            .color(pal.value_fg)
                            .width(58),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                ),
        ));

        let mut bands_row = row![].spacing(10).align_y(Alignment::Center);
        for (idx, label) in EQ_BAND_LABELS.iter().enumerate() {
            let db = self.state.eq.bands_db[idx];
            let sl: Element<'_, Message> = if locked {
                container(
                    text(format!("{db:+.0}"))
                        .size(12)
                        .color(pal.text_muted),
                )
                .height(145)
                .center_y(145)
                .into()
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
                    text(format!("{db:+.0} dB"))
                        .size(11)
                        .color(if locked { pal.text_muted } else { pal.value_fg }),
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

    fn view_settings(&self, pal: Palette) -> Element<'_, Message> {
        let mut col = self.view_alerts(pal).spacing(10);
        let autostart_on = autostart::is_enabled();

        let tray_badge = if self.tray.is_some() {
            badge(
                self.tr("Трей активен", "Tray active"),
                pal.ok_bg,
                pal.ok_fg,
            )
        } else {
            badge(
                self.tr("Трей недоступен (только Windows)", "Tray unavailable (Windows only)"),
                pal.chip_bg,
                pal.text_muted,
            )
        };

        col = col.push(card_hero(
            pal,
            column![
                row![
                    text(self.tr("Системный трей и автозапуск", "System Tray & Autostart"))
                        .size(15)
                        .color(pal.text_primary),
                    Space::new().width(Length::Fill),
                    tray_badge,
                ]
                .align_y(Alignment::Center),
                row![
                    styled_toggler(pal, autostart_on, true, 18.0, Message::ToggleAutostart),
                    text(self.tr(
                        "Запускать вместе с Windows (HKCU\\...\\Run, без прав администратора)",
                        "Start with Windows (HKCU\\...\\Run, no admin required)",
                    ))
                    .size(13)
                    .color(pal.text_primary),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
                row![
                    styled_toggler(
                        pal,
                        self.settings.minimize_to_tray,
                        true,
                        18.0,
                        Message::ToggleMinimizeToTray,
                    ),
                    text(self.tr(
                        "Сворачивать в трей при закрытии окна",
                        "Minimize to tray when closing the window",
                    ))
                    .size(13)
                    .color(pal.text_primary),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
                row![
                    styled_toggler(
                        pal,
                        self.settings.start_minimized,
                        true,
                        18.0,
                        Message::ToggleStartMinimized,
                    ),
                    text(self.tr(
                        "Запускать свёрнутым в трей (--minimized)",
                        "Start minimized to tray (--minimized)",
                    ))
                    .size(13)
                    .color(pal.text_primary),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
                row![
                    styled_toggler(
                        pal,
                        self.settings.hotkeys_enabled,
                        true,
                        18.0,
                        Message::ToggleHotkeys,
                    ),
                    text(self.tr(
                        "Включить глобальные горячие клавиши",
                        "Enable global hotkeys",
                    ))
                    .size(13)
                    .color(pal.text_primary),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            ]
            .spacing(10),
        ));

        let mut hk_col = column![
            text(self.tr("Горячие клавиши", "Global Hotkeys"))
                .size(15)
                .color(pal.text_primary),
        ]
        .spacing(8);
        for (combo, ru_desc, en_desc) in HOTKEY_SPECS {
            hk_col = hk_col.push(
                row![
                    badge(combo, pal.chip_bg, pal.text_primary),
                    text(self.tr(ru_desc, en_desc))
                        .size(13)
                        .color(pal.text_muted),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            );
        }
        if let Some(tray) = &self.tray {
            for w in tray.warnings() {
                hk_col = hk_col.push(warn_banner(pal, w.as_str()));
            }
        }
        col = col.push(card(pal, hk_col));

        col = col.push(card(
            pal,
            column![
                text(self.tr("Пути конфигурации", "Configuration Paths"))
                    .size(14)
                    .color(pal.text_primary),
                text(format!("settings.json: {}", settings_path().display()))
                    .size(12)
                    .color(pal.text_muted),
                text(format!("user profiles: {}", user_profiles_dir().display()))
                    .size(12)
                    .color(pal.text_muted),
            ]
            .spacing(6),
        ));

        col.into()
    }

    fn view_about(&self, pal: Palette) -> Element<'_, Message> {
        let t = i18n::text(self.lang);
        let info_row = |label: &'static str, value: Element<'static, Message>| {
            row![
                text(label)
                    .size(13)
                    .color(pal.text_primary)
                    .width(Length::Fixed(185.0)),
                value,
            ]
            .spacing(12)
            .align_y(Alignment::Center)
        };

        let about_card = card_hero(
            pal,
            column![
                text(t.about_title).size(16).color(pal.text_primary),
                text(t.about_desc).size(12.5).color(pal.text_muted),
                Space::new().height(2),
                info_row(
                    t.about_version,
                    badge(
                        format!("v{}", env!("CARGO_PKG_VERSION")),
                        pal.info_bg,
                        pal.info_fg,
                    ),
                ),
                info_row(
                    t.about_frontend,
                    text("iced 0.14 / tiny-skia (sbx-command-win)")
                        .size(12.5)
                        .color(pal.text_muted)
                        .into(),
                ),
                info_row(
                    t.about_license,
                    text(APP_LICENSE)
                        .size(12.5)
                        .color(pal.text_muted)
                        .into(),
                ),
                info_row(
                    t.about_repo,
                    link_button(pal, APP_REPO_URL, Message::OpenRepoUrl),
                ),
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
                    text(self.probe_text.as_str())
                        .font(Font::MONOSPACE)
                        .size(12)
                        .color(pal.text_primary),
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
                    action_button(
                        pal,
                        t.logs_save_btn,
                        false,
                        has_logs,
                        Message::SaveLogsRequested,
                    ),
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
            let btn_label = name.clone();
            let msg_val = name.clone();
            r = r.push(
                button(text(btn_label).size(12.5))
                    .width(Length::FillPortion(1))
                    .padding([7, 10])
                    .on_press(on_select(msg_val))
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
