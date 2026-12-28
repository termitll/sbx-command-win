// SPDX-License-Identifier: MIT OR Apache-2.0

//! Persistent application settings (`%AppData%\sbx-command-win\settings.json`),
//! theme preference (`System` / `Dark` / `Light`), and 13-language locale detection.

use sbx_win_core::{DirectModeState, OutputMode};
use sbx_win_profiles::{atomic_write, read_json_bounded};
use serde::{Deserialize, Deserializer, Serialize};
use std::path::PathBuf;

/// User-selected theme preference matching `sbx-command`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemePreference {
    #[default]
    #[serde(alias = "system")]
    System,
    #[serde(alias = "dark")]
    Dark,
    #[serde(alias = "light")]
    Light,
}

impl ThemePreference {
    pub const ALL: [Self; 3] = [Self::System, Self::Dark, Self::Light];
}

/// Concrete UI languages matching Creative Sound Blaster Command & `sbx-command` (13 locales).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lang {
    En,
    De,
    Es,
    Fr,
    It,
    ZhCn,
    ZhTw,
    Ja,
    Ko,
    Pl,
    Ru,
    Nl,
    PtBr,
}

impl Lang {
    pub const ALL: [Self; 13] = [
        Self::En,
        Self::De,
        Self::Es,
        Self::Fr,
        Self::It,
        Self::ZhCn,
        Self::ZhTw,
        Self::Ja,
        Self::Ko,
        Self::Pl,
        Self::Ru,
        Self::Nl,
        Self::PtBr,
    ];

    /// Native display autonym shown in the language picker.
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::De => "Deutsch",
            Self::Es => "Español",
            Self::Fr => "Français",
            Self::It => "Italiano",
            Self::ZhCn => "简体中文",
            Self::ZhTw => "繁體中文",
            Self::Ja => "日本語",
            Self::Ko => "한국어",
            Self::Pl => "Polski",
            Self::Ru => "Русский",
            Self::Nl => "Nederlands",
            Self::PtBr => "Português",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        let norm = raw
            .split(['.', '@'])
            .next()
            .unwrap_or("")
            .trim()
            .trim_matches(|c| c == '"' || c == '\'')
            .to_ascii_lowercase()
            .replace('_', "-");
        match norm.as_str() {
            "en" | "en-us" | "en-gb" => Some(Self::En),
            "de" | "de-de" | "de-at" | "de-ch" => Some(Self::De),
            "es" | "es-es" | "es-mx" | "es-419" => Some(Self::Es),
            "fr" | "fr-fr" | "fr-ca" => Some(Self::Fr),
            "it" | "it-it" => Some(Self::It),
            "zh-cn" | "zh-sg" | "zh-hans" | "zhcn" | "zh" => Some(Self::ZhCn),
            "zh-tw" | "zh-hk" | "zh-mo" | "zh-hant" | "zhtw" => Some(Self::ZhTw),
            "ja" | "ja-jp" | "jp" => Some(Self::Ja),
            "ko" | "ko-kr" | "kr" => Some(Self::Ko),
            "pl" | "pl-pl" => Some(Self::Pl),
            "ru" | "ru-ru" => Some(Self::Ru),
            "nl" | "nl-nl" | "nl-be" => Some(Self::Nl),
            "pt-br" | "ptbr" | "pt" | "pt-pt" => Some(Self::PtBr),
            _ => match norm.split('-').next().unwrap_or("") {
                "en" => Some(Self::En),
                "de" => Some(Self::De),
                "es" => Some(Self::Es),
                "fr" => Some(Self::Fr),
                "it" => Some(Self::It),
                "zh" => Some(Self::ZhCn),
                "ja" => Some(Self::Ja),
                "ko" => Some(Self::Ko),
                "pl" => Some(Self::Pl),
                "ru" => Some(Self::Ru),
                "nl" => Some(Self::Nl),
                "pt" => Some(Self::PtBr),
                _ => None,
            },
        }
    }
}

impl Default for Lang {
    fn default() -> Self {
        detect_system_lang()
    }
}

/// Persisted language preference (`System` follows the OS locale dynamically).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
pub enum LangPreference {
    #[default]
    System,
    En,
    De,
    Es,
    Fr,
    It,
    ZhCn,
    ZhTw,
    Ja,
    Ko,
    Pl,
    Ru,
    Nl,
    PtBr,
}

impl LangPreference {
    pub const fn from_lang(lang: Lang) -> Self {
        match lang {
            Lang::En => Self::En,
            Lang::De => Self::De,
            Lang::Es => Self::Es,
            Lang::Fr => Self::Fr,
            Lang::It => Self::It,
            Lang::ZhCn => Self::ZhCn,
            Lang::ZhTw => Self::ZhTw,
            Lang::Ja => Self::Ja,
            Lang::Ko => Self::Ko,
            Lang::Pl => Self::Pl,
            Lang::Ru => Self::Ru,
            Lang::Nl => Self::Nl,
            Lang::PtBr => Self::PtBr,
        }
    }

    pub const fn to_lang(self) -> Option<Lang> {
        match self {
            Self::System => None,
            Self::En => Some(Lang::En),
            Self::De => Some(Lang::De),
            Self::Es => Some(Lang::Es),
            Self::Fr => Some(Lang::Fr),
            Self::It => Some(Lang::It),
            Self::ZhCn => Some(Lang::ZhCn),
            Self::ZhTw => Some(Lang::ZhTw),
            Self::Ja => Some(Lang::Ja),
            Self::Ko => Some(Lang::Ko),
            Self::Pl => Some(Lang::Pl),
            Self::Ru => Some(Lang::Ru),
            Self::Nl => Some(Lang::Nl),
            Self::PtBr => Some(Lang::PtBr),
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        let low = raw.trim().to_ascii_lowercase();
        if low == "system" || low == "auto" {
            return Some(Self::System);
        }
        Lang::parse(raw).map(Self::from_lang)
    }

    pub fn resolve(self) -> Lang {
        self.to_lang().unwrap_or_else(detect_system_lang)
    }
}

impl<'de> Deserialize<'de> for LangPreference {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Ok(Self::parse(&raw).unwrap_or(Self::System))
    }
}

/// User-configurable global hotkey combinations (`"Ctrl+Alt+D"` etc.; empty string disables).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HotkeyBindings {
    #[serde(default = "default_hk_direct")]
    pub direct: String,
    #[serde(default = "default_hk_output")]
    pub output: String,
    #[serde(default = "default_hk_scout")]
    pub scout: String,
    #[serde(default = "default_hk_mute")]
    pub mute: String,
    #[serde(default = "default_hk_profile")]
    pub profile: String,
    #[serde(default = "default_hk_window")]
    pub window: String,
}

fn default_hk_direct() -> String { "Ctrl+Alt+D".to_string() }
fn default_hk_output() -> String { "Ctrl+Alt+O".to_string() }
fn default_hk_scout() -> String { "Ctrl+Alt+S".to_string() }
fn default_hk_mute() -> String { "Ctrl+Alt+M".to_string() }
fn default_hk_profile() -> String { "Ctrl+Alt+P".to_string() }
fn default_hk_window() -> String { "Ctrl+Alt+W".to_string() }

impl Default for HotkeyBindings {
    fn default() -> Self {
        Self {
            direct: default_hk_direct(),
            output: default_hk_output(),
            scout: default_hk_scout(),
            mute: default_hk_mute(),
            profile: default_hk_profile(),
            window: default_hk_window(),
        }
    }
}

/// Per-application auto-profile rule matched against the foreground `.exe` filename.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppProfileRule {
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub exe_name: String,
    pub profile_id: String,
    #[serde(default)]
    pub output_mode: Option<OutputMode>,
    #[serde(default)]
    pub direct_mode: Option<DirectModeState>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    #[serde(default)]
    pub theme: ThemePreference,
    /// Legacy migration field from v0.1.0 (`dark_theme: bool`).
    #[serde(default, skip_serializing)]
    dark_theme: Option<bool>,
    #[serde(default)]
    pub lang: LangPreference,
    #[serde(default = "default_true")]
    pub minimize_to_tray: bool,
    #[serde(default)]
    pub start_minimized: bool,
    #[serde(default = "default_true")]
    pub hotkeys_enabled: bool,
    #[serde(default)]
    pub hotkeys: HotkeyBindings,
    #[serde(default)]
    pub app_rules: Vec<AppProfileRule>,
    #[serde(default)]
    pub active_profile_id: Option<String>,
}

fn default_true() -> bool {
    true
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: ThemePreference::System,
            dark_theme: None,
            lang: LangPreference::System,
            minimize_to_tray: true,
            start_minimized: false,
            hotkeys_enabled: true,
            hotkeys: HotkeyBindings::default(),
            app_rules: Vec::new(),
            active_profile_id: None,
        }
    }
}

pub fn settings_path() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        return PathBuf::from(appdata).join("sbx-command-win").join("settings.json");
    }
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        return PathBuf::from(xdg).join("sbx-command-win").join("settings.json");
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home)
            .join(".config")
            .join("sbx-command-win")
            .join("settings.json");
    }
    PathBuf::from("settings.json")
}

pub fn load_settings() -> AppSettings {
    let path = settings_path();
    let Ok(raw) = read_json_bounded(&path) else {
        return AppSettings::default();
    };
    let clean = raw.trim_start_matches('\u{feff}');
    let mut s: AppSettings = serde_json::from_str(clean).unwrap_or_default();
    let has_theme_key = serde_json::from_str::<serde_json::Value>(clean)
        .ok()
        .and_then(|v| v.as_object().map(|m| m.contains_key("theme")))
        .unwrap_or(false);
    // Migrate legacy `dark_theme` only if top-level `"theme"` key is absent in the loaded JSON.
    if let Some(legacy_dark) = s.dark_theme.take()
        && !has_theme_key
    {
        s.theme = if legacy_dark {
            ThemePreference::Dark
        } else {
            ThemePreference::Light
        };
    }
    s
}

pub fn save_settings(settings: &AppSettings) {
    let path = settings_path();
    if let Ok(json) = serde_json::to_string_pretty(settings) {
        let _ = atomic_write(&path, json.as_bytes());
    }
}

/// Detect the active OS language (`HKCU\Control Panel\International\LocaleName` on Windows,
/// POSIX locale variables on Unix), defaulting to [`Lang::En`].
pub fn detect_system_lang() -> Lang {
    #[cfg(windows)]
    {
        if let Some(loc) = read_hkcu_string(r"Control Panel\International", "LocaleName")
            && let Some(lang) = Lang::parse(&loc)
        {
            return lang;
        }
    }
    for var in ["LC_ALL", "LC_MESSAGES", "LANGUAGE", "LANG"] {
        if let Ok(val) = std::env::var(var) {
            for part in val.split(':') {
                let low = part.trim().to_ascii_lowercase();
                if low.is_empty() || low == "c" || low == "c.utf-8" || low == "c.utf8" || low == "posix" {
                    continue;
                }
                if let Some(lang) = Lang::parse(part) {
                    return lang;
                }
            }
        }
    }
    Lang::En
}

/// Detect whether the OS prefers dark mode (`AppsUseLightTheme == 0` on Windows 11).
pub fn detect_system_dark() -> bool {
    #[cfg(windows)]
    {
        if let Some(light_flag) = read_hkcu_dword(
            r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            "AppsUseLightTheme",
        ) {
            return light_flag == 0;
        }
    }
    #[cfg(not(windows))]
    {
        if let Ok(env_theme) = std::env::var("GTK_THEME") {
            let low = env_theme.to_ascii_lowercase();
            if low.contains("light") {
                return false;
            }
            if low.contains("dark") {
                return true;
            }
        }
    }
    true
}

#[cfg(windows)]
fn read_hkcu_dword(subkey: &str, value: &str) -> Option<u32> {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, REG_DWORD, REG_VALUE_TYPE, RegCloseKey,
        RegOpenKeyExW, RegQueryValueExW,
    };
    use windows_core::PCWSTR;

    let sk: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let val: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
    let mut hkey = HKEY::default();
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(sk.as_ptr()), None, KEY_QUERY_VALUE, &mut hkey) }
        != ERROR_SUCCESS
    {
        return None;
    }
    let mut ty = REG_VALUE_TYPE::default();
    let mut data = 0u32;
    let mut size = core::mem::size_of::<u32>() as u32;
    let err = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(val.as_ptr()),
            None,
            Some(&mut ty),
            Some(&mut data as *mut u32 as *mut u8),
            Some(&mut size),
        )
    };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if err == ERROR_SUCCESS && ty == REG_DWORD && size == 4 {
        Some(data)
    } else {
        None
    }
}

#[cfg(windows)]
fn read_hkcu_string(subkey: &str, value: &str) -> Option<String> {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, REG_SZ, REG_VALUE_TYPE, RegCloseKey,
        RegOpenKeyExW, RegQueryValueExW,
    };
    use windows_core::PCWSTR;

    let sk: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let val: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
    let mut hkey = HKEY::default();
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(sk.as_ptr()), None, KEY_QUERY_VALUE, &mut hkey) }
        != ERROR_SUCCESS
    {
        return None;
    }
    let mut ty = REG_VALUE_TYPE::default();
    let mut buf = [0u16; 128];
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
        return None;
    }
    let words = (size as usize) / 2;
    let slice = &buf[..words.min(buf.len())];
    let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
    Some(String::from_utf16_lossy(&slice[..end]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supports_all_13_sbx_command_languages() {
        assert_eq!(Lang::ALL.len(), 13);
        assert_eq!(Lang::parse("ru-RU"), Some(Lang::Ru));
        assert_eq!(Lang::parse("zh-TW"), Some(Lang::ZhTw));
        assert_eq!(Lang::parse("zh-CN"), Some(Lang::ZhCn));
        assert_eq!(Lang::parse("pt-BR"), Some(Lang::PtBr));
        assert_eq!(LangPreference::parse("system"), Some(LangPreference::System));
        assert_eq!(LangPreference::parse("ru"), Some(LangPreference::Ru));
    }

    #[test]
    fn migrates_legacy_settings_json() {
        let raw = r#"{"dark_theme":false,"lang":"ru","minimize_to_tray":true}"#;
        let mut s: AppSettings = serde_json::from_str(raw).unwrap();
        if let Some(d) = s.dark_theme.take()
            && !raw.contains("\"theme\"")
        {
            s.theme = if d {
                ThemePreference::Dark
            } else {
                ThemePreference::Light
            };
        }
        assert_eq!(s.theme, ThemePreference::Light);
        assert_eq!(s.lang, LangPreference::Ru);
    }
}
