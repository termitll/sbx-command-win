// SPDX-License-Identifier: MIT OR Apache-2.0

//! Serde schema matching Creative Sound Blaster Command `AE7\Profiles\*.json`
//! and `AE7\Presets\EQ\*.json`.

use serde::{Deserialize, Deserializer, Serialize};

use sbx_win_core::model::{EQ_BAND_FREQS_HZ, EqState, OutputMode, SbxSettings};

fn deserialize_nullable_string<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let opt = Option::<String>::deserialize(deserializer)?;
    Ok(opt.unwrap_or_default())
}

fn finite_clamp(v: f32, lo: f32, hi: f32, default: f32) -> f32 {
    if v.is_finite() { v.clamp(lo, hi) } else { default }
}

/// Turns Creative JSON IDs such as `AdventureAndAction` or `BaseProfile` into readable labels
/// while keeping acronyms (`FPS`, `MOBA`, `RPG`) intact.
pub fn prettify_id(id: &str) -> String {
    let chars: Vec<char> = id.chars().collect();
    let mut out = String::with_capacity(id.len() + 6);
    for i in 0..chars.len() {
        let c = chars[i];
        if c == '_' || c == '-' {
            if !out.ends_with(' ') && !out.is_empty() {
                out.push(' ');
            }
            continue;
        }
        if i > 0 && c.is_ascii_uppercase() {
            let prev = chars[i - 1];
            let next_lower = chars.get(i + 1).is_some_and(|n| n.is_ascii_lowercase());
            if (prev.is_ascii_lowercase()
                || prev.is_ascii_digit()
                || (prev.is_ascii_uppercase() && next_lower))
                && !out.ends_with(' ')
            {
                out.push(' ');
            }
        }
        out.push(c);
    }
    out.trim().to_string()
}

/// `AE7\Profiles\*.json` root structure.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CreativeProfile {
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default)]
    pub r#type: u32,
    pub id: String,
    #[serde(default, deserialize_with = "deserialize_nullable_string")]
    pub name: String,
    #[serde(default, deserialize_with = "deserialize_nullable_string")]
    pub description_short: String,
    #[serde(default, deserialize_with = "deserialize_nullable_string")]
    pub description_long: String,
    #[serde(default = "default_product")]
    pub product: String,
    #[serde(default)]
    pub order: i32,
    #[serde(default)]
    pub speaker_method: u32,
    #[serde(default)]
    pub settings: Vec<CreativeProfileSetting>,
}

fn default_version() -> String {
    "1.0.0.0".to_string()
}

fn default_product() -> String {
    "AE7".to_string()
}

/// Per-output block (`Type: 0 = Speakers`, `Type: 1 = Headphones`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CreativeProfileSetting {
    pub r#type: u32,
    #[serde(default)]
    pub surround: ToggleLevelMode,
    #[serde(default)]
    pub crystalizer: ToggleLevel,
    #[serde(default)]
    pub bass: BassBlock,
    #[serde(rename = "SVM", default)]
    pub svm: SvmBlock,
    #[serde(default)]
    pub dialog_plus: ToggleLevelMode,
    #[serde(default)]
    pub scout: ScoutBlock,
    #[serde(rename = "SBXMaster", default)]
    pub sbx_master: SbxMasterBlock,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "PascalCase")]
pub struct ToggleLevel {
    pub enable: bool,
    pub level: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "PascalCase")]
pub struct ToggleLevelMode {
    pub enable: bool,
    pub level: f32,
    #[serde(default)]
    pub mode: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct BassBlock {
    pub enable: bool,
    pub level: f32,
    #[serde(rename = "XOver", default = "default_xover")]
    pub x_over: f32,
    #[serde(default)]
    pub sub_woofer_gain: bool,
}

impl Default for BassBlock {
    fn default() -> Self {
        Self {
            enable: false,
            level: 0.1,
            x_over: default_xover(),
            sub_woofer_gain: false,
        }
    }
}

fn default_xover() -> f32 {
    80.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "PascalCase")]
pub struct SvmBlock {
    pub enable: bool,
    pub level: f32,
    #[serde(default)]
    pub mode: u32,
    #[serde(default)]
    pub plus_mode: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "PascalCase")]
pub struct ScoutBlock {
    pub enable: bool,
    #[serde(default)]
    pub surround_enable: bool,
    #[serde(default)]
    pub crystalizer_enable: bool,
    #[serde(rename = "XBassEnable", default)]
    pub x_bass_enable: bool,
    #[serde(rename = "SVMEnable", default)]
    pub svm_enable: bool,
    #[serde(default)]
    pub dialog_plus_enable: bool,
    #[serde(rename = "GraphicsEQEnable", default)]
    pub graphics_eq_enable: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "PascalCase")]
pub struct SbxMasterBlock {
    pub enable: bool,
    #[serde(default)]
    pub surround_enable: bool,
    #[serde(default)]
    pub crystalizer_enable: bool,
    #[serde(rename = "XBassEnable", default)]
    pub x_bass_enable: bool,
    #[serde(rename = "SVMEnable", default)]
    pub svm_enable: bool,
    #[serde(default)]
    pub dialog_plus_enable: bool,
}

impl CreativeProfile {
    /// Human-readable profile name (Creative stock JSON files often set `"Name": ""` or `null`).
    pub fn display_name(&self) -> String {
        let trimmed = self.name.trim();
        if !trimmed.is_empty() {
            trimmed.to_string()
        } else {
            prettify_id(&self.id)
        }
    }

    /// Extract SBX settings for the given output (`Speakers` = Type 0, `Headphones` = Type 1).
    pub fn to_sbx_settings(&self, output: OutputMode) -> Option<SbxSettings> {
        let target_type = match output {
            OutputMode::Speakers => 0,
            OutputMode::Headphones => 1,
        };
        let s = self
            .settings
            .iter()
            .find(|item| item.r#type == target_type)
            .or_else(|| self.settings.first())?;
        Some(SbxSettings {
            master_enabled: s.sbx_master.enable,
            surround_enabled: s.surround.enable,
            surround_level: finite_clamp(s.surround.level, 0.0, 1.0, 0.0),
            crystalizer_enabled: s.crystalizer.enable,
            crystalizer_level: finite_clamp(s.crystalizer.level, 0.0, 1.0, 0.0),
            bass_enabled: s.bass.enable,
            bass_level: finite_clamp(s.bass.level, 0.0, 1.0, 0.0),
            bass_xover_hz: finite_clamp(s.bass.x_over, 10.0, 1000.0, 80.0),
            svm_enabled: s.svm.enable,
            svm_level: finite_clamp(s.svm.level, 0.0, 1.0, 0.0),
            svm_mode: s.svm.mode.min(2),
            dialog_plus_enabled: s.dialog_plus.enable,
            dialog_plus_level: finite_clamp(s.dialog_plus.level, 0.0, 1.0, 0.0),
            scout_enabled: s.scout.enable,
        })
    }

    /// Build a new AE-7 compatible profile from a single `SbxSettings` snapshot (applied to both outputs).
    pub fn from_sbx(id: impl Into<String>, name: impl Into<String>, sbx: &SbxSettings) -> Self {
        let make_block = |ty: u32| CreativeProfileSetting {
            r#type: ty,
            surround: ToggleLevelMode {
                enable: sbx.surround_enabled,
                level: sbx.surround_level,
                mode: 0,
            },
            crystalizer: ToggleLevel {
                enable: sbx.crystalizer_enabled,
                level: sbx.crystalizer_level,
            },
            bass: BassBlock {
                enable: sbx.bass_enabled,
                level: sbx.bass_level,
                x_over: sbx.bass_xover_hz,
                sub_woofer_gain: false,
            },
            svm: SvmBlock {
                enable: sbx.svm_enabled,
                level: sbx.svm_level,
                mode: sbx.svm_mode,
                plus_mode: 0,
            },
            dialog_plus: ToggleLevelMode {
                enable: sbx.dialog_plus_enabled,
                level: sbx.dialog_plus_level,
                mode: 0,
            },
            scout: ScoutBlock {
                enable: sbx.scout_enabled,
                ..Default::default()
            },
            sbx_master: SbxMasterBlock {
                enable: sbx.master_enabled,
                surround_enable: sbx.surround_enabled,
                crystalizer_enable: sbx.crystalizer_enabled,
                x_bass_enable: sbx.bass_enabled,
                svm_enable: sbx.svm_enabled,
                dialog_plus_enable: sbx.dialog_plus_enabled,
            },
        };
        Self {
            version: default_version(),
            r#type: 0,
            id: id.into(),
            name: name.into(),
            description_short: String::new(),
            description_long: String::new(),
            product: default_product(),
            order: 0,
            speaker_method: 0,
            settings: vec![make_block(0), make_block(1)],
        }
    }
}

/// `AE7\Presets\EQ\*.json` root structure.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CreativeEqPreset {
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default = "default_product")]
    pub product: String,
    pub id: String,
    #[serde(default, deserialize_with = "deserialize_nullable_string")]
    pub name: String,
    #[serde(default)]
    pub r#type: u32,
    #[serde(default)]
    pub order: i32,
    #[serde(default)]
    pub settings: Vec<CreativeEqSetting>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CreativeEqSetting {
    pub r#type: String,
    #[serde(default = "default_unit")]
    pub unit: String,
    #[serde(default)]
    pub pre_amp: f32,
    #[serde(default)]
    pub bands: Vec<EqBandJson>,
}

fn default_unit() -> String {
    "dB".to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct EqBandJson {
    pub frequency: u32,
    pub value: f32,
}

impl CreativeEqPreset {
    pub fn display_name(&self) -> String {
        let trimmed = self.name.trim();
        if !trimmed.is_empty() {
            trimmed.to_string()
        } else {
            prettify_id(&self.id)
        }
    }

    pub fn to_eq_state(&self, output: OutputMode) -> Option<EqState> {
        let wanted = match output {
            OutputMode::Speakers => "Speaker",
            OutputMode::Headphones => "Headphone",
        };
        let s = self
            .settings
            .iter()
            .find(|item| item.r#type.eq_ignore_ascii_case(wanted))
            .or_else(|| self.settings.first())?;
        let mut bands_db = [0.0f32; 10];
        for (idx, freq) in EQ_BAND_FREQS_HZ.iter().enumerate() {
            if let Some(found) = s.bands.iter().find(|b| b.frequency == *freq) {
                bands_db[idx] = finite_clamp(found.value, -24.0, 24.0, 0.0);
            }
        }
        Some(EqState {
            enabled: true,
            preset_name: self.display_name(),
            preamp_db: finite_clamp(s.pre_amp, -12.0, 12.0, 0.0),
            bands_db,
        })
    }

    /// Build a Creative-compatible EQ preset JSON from an `EqState` snapshot.
    pub fn from_eq_state(id: impl Into<String>, name: impl Into<String>, eq: &EqState) -> Self {
        let bands: Vec<EqBandJson> = EQ_BAND_FREQS_HZ
            .iter()
            .zip(eq.bands_db.iter())
            .map(|(&frequency, &value)| EqBandJson {
                frequency,
                value: finite_clamp(value, -24.0, 24.0, 0.0),
            })
            .collect();
        let pre_amp = finite_clamp(eq.preamp_db, -12.0, 12.0, 0.0);
        Self {
            version: default_version(),
            product: default_product(),
            id: id.into(),
            name: name.into(),
            r#type: 0,
            order: 0,
            settings: vec![
                CreativeEqSetting {
                    r#type: "Speaker".to_string(),
                    unit: default_unit(),
                    pre_amp,
                    bands: bands.clone(),
                },
                CreativeEqSetting {
                    r#type: "Headphone".to_string(),
                    unit: default_unit(),
                    pre_amp,
                    bands,
                },
            ],
        }
    }
}
