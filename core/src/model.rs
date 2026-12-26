//! Domain state model for Sound Blaster AE-7 on Windows 11.

use serde::{Deserialize, Serialize};
use std::fmt;

/// Center frequencies (Hz) for the 10-band graphic equalizer.
pub const EQ_BAND_FREQS_HZ: [u32; 10] = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];

/// Short display labels for the 10-band graphic equalizer.
pub const EQ_BAND_LABELS: [&str; 10] = [
    "31 Hz", "62 Hz", "125 Hz", "250 Hz", "500 Hz", "1 kHz", "2 kHz", "4 kHz", "8 kHz", "16 kHz",
];

/// Shared AE-7 output destination (`Speakers` vs `Headphones`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum OutputMode {
    #[default]
    Speakers,
    Headphones,
}

impl OutputMode {
    pub const ALL: [Self; 2] = [Self::Speakers, Self::Headphones];

    pub fn label_en(self) -> &'static str {
        match self {
            Self::Speakers => "Speakers",
            Self::Headphones => "Headphones",
        }
    }

    pub fn label_ru(self) -> &'static str {
        match self {
            Self::Speakers => "Колонки",
            Self::Headphones => "Наушники",
        }
    }
}

impl fmt::Display for OutputMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label_en())
    }
}

/// Active DSP / Direct Stereo operating mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DirectModeState {
    /// DSP Mode (`Direct Mode OFF`): 6ch 96 kHz, SBX / EQ / Scout available.
    #[default]
    DspMode,
    /// Direct Stereo (`Direct Mode ON`): 2ch up to 384 kHz, SBX / EQ / Scout locked.
    DirectMode,
}

impl DirectModeState {
    pub fn is_direct(self) -> bool {
        matches!(self, Self::DirectMode)
    }

    pub fn effects_locked(self) -> bool {
        self.is_direct()
    }
}

/// Xamp discrete headphone amplifier gain (`{77f01702},16` / `HeadphoneLoadSelect`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[repr(u32)]
pub enum HeadphoneGain {
    Low = 0,
    #[default]
    Normal = 1,
    High = 2,
}

impl HeadphoneGain {
    pub const ALL: [Self; 3] = [Self::Low, Self::Normal, Self::High];

    pub fn from_raw(v: u32) -> Option<Self> {
        match v {
            0 => Some(Self::Low),
            1 => Some(Self::Normal),
            2 => Some(Self::High),
            _ => None,
        }
    }

    pub fn raw(self) -> u32 {
        self as u32
    }

    pub fn label_en(self) -> &'static str {
        match self {
            Self::Low => "Low (16–31 Ω)",
            Self::Normal => "Normal (32–149 Ω)",
            Self::High => "High (150–600 Ω)",
        }
    }

    pub fn label_ru(self) -> &'static str {
        match self {
            Self::Low => "Низкий (16–31 Ом)",
            Self::Normal => "Обычный (32–149 Ом)",
            Self::High => "Высокий (150–600 Ом)",
        }
    }
}

impl fmt::Display for HeadphoneGain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label_en())
    }
}

/// ESS SABRE DAC reconstruction filter (`{77f01702},21` / `DACFilterTypeSelect`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[repr(u32)]
pub enum DacFilter {
    #[default]
    FastRollOff = 0,
    SlowRollOff = 1,
    MinimumPhase = 2,
}

impl DacFilter {
    pub const ALL: [Self; 3] = [Self::FastRollOff, Self::SlowRollOff, Self::MinimumPhase];

    pub fn from_raw(v: u32) -> Option<Self> {
        match v {
            0 => Some(Self::FastRollOff),
            1 => Some(Self::SlowRollOff),
            2 => Some(Self::MinimumPhase),
            _ => None,
        }
    }

    pub fn raw(self) -> u32 {
        self as u32
    }

    pub fn label_en(self) -> &'static str {
        match self {
            Self::FastRollOff => "Fast Roll Off",
            Self::SlowRollOff => "Slow Roll Off",
            Self::MinimumPhase => "Minimum Phase",
        }
    }

    pub fn label_ru(self) -> &'static str {
        match self {
            Self::FastRollOff => "Быстрый спад (Fast)",
            Self::SlowRollOff => "Плавный спад (Slow)",
            Self::MinimumPhase => "Минимальная фаза",
        }
    }
}

impl fmt::Display for DacFilter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label_en())
    }
}

/// Shared-mode WASAPI engine format reported by `IAudioClient::GetMixFormat`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MixFormat {
    pub channels: u16,
    pub sample_rate_hz: u32,
    pub bits_per_sample: u16,
    pub valid_bits_per_sample: u16,
    pub channel_mask: u32,
    pub is_float: bool,
}

impl Default for MixFormat {
    fn default() -> Self {
        Self {
            channels: 2,
            sample_rate_hz: 384_000,
            bits_per_sample: 32,
            valid_bits_per_sample: 32,
            channel_mask: 0x3,
            is_float: true,
        }
    }
}

impl MixFormat {
    /// Human-readable summary (e.g., `2ch • 384 kHz • 32-bit float (0x03)`).
    pub fn display_compact(&self) -> String {
        let rate = if self.sample_rate_hz % 1000 == 0 {
            format!("{} kHz", self.sample_rate_hz / 1000)
        } else {
            format!("{:.1} kHz", self.sample_rate_hz as f64 / 1000.0)
        };
        let fmt_kind = if self.is_float { "float" } else { "PCM" };
        if self.valid_bits_per_sample != 0 && self.valid_bits_per_sample != self.bits_per_sample {
            format!(
                "{}ch • {} • {}-in-{}-bit {} (0x{:02X})",
                self.channels, rate, self.valid_bits_per_sample, self.bits_per_sample, fmt_kind, self.channel_mask
            )
        } else {
            format!(
                "{}ch • {} • {}-bit {} (0x{:02X})",
                self.channels, rate, self.bits_per_sample, fmt_kind, self.channel_mask
            )
        }
    }
}

/// SBX Acoustic Engine snapshot (UI/profile model ready for Stage 3).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SbxSettings {
    pub master_enabled: bool,
    pub surround_enabled: bool,
    pub surround_level: f32,
    pub crystalizer_enabled: bool,
    pub crystalizer_level: f32,
    pub bass_enabled: bool,
    pub bass_level: f32,
    pub bass_xover_hz: f32,
    pub svm_enabled: bool,
    pub svm_level: f32,
    pub svm_mode: u32,
    pub dialog_plus_enabled: bool,
    pub dialog_plus_level: f32,
    pub scout_enabled: bool,
}

impl Default for SbxSettings {
    fn default() -> Self {
        Self {
            master_enabled: true,
            surround_enabled: false,
            surround_level: 0.67,
            crystalizer_enabled: true,
            crystalizer_level: 0.30,
            bass_enabled: false,
            bass_level: 0.10,
            bass_xover_hz: 80.0,
            svm_enabled: false,
            svm_level: 0.74,
            svm_mode: 0,
            dialog_plus_enabled: false,
            dialog_plus_level: 0.50,
            scout_enabled: false,
        }
    }
}

/// 10-band graphic EQ snapshot (values in dB, `-12.0..=12.0`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EqState {
    pub enabled: bool,
    pub preset_name: String,
    pub preamp_db: f32,
    pub bands_db: [f32; 10],
}

impl Default for EqState {
    fn default() -> Self {
        Self {
            enabled: false,
            preset_name: "Flat".to_string(),
            preamp_db: 0.0,
            bands_db: [0.0; 10],
        }
    }
}

/// Endpoint PCM output quality selectable in Sound Blaster Command (`Audio Quality`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AudioQuality {
    /// Valid PCM bit depth (`16`, `24` [stored in 32-bit container], or `32`).
    pub bit_depth: u16,
    /// Sample rate in Hz (`44100`, `48000`, `88200`, `96000`, `192000`, `384000`).
    pub sample_rate_hz: u32,
}

impl AudioQuality {
    pub const CANDIDATE_BITS: [u16; 3] = [16, 24, 32];
    pub const CANDIDATE_RATES: [u32; 6] = [44_100, 48_000, 88_200, 96_000, 192_000, 384_000];

    pub const fn new(bit_depth: u16, sample_rate_hz: u32) -> Self {
        Self {
            bit_depth,
            sample_rate_hz,
        }
    }

    pub fn format_label(self) -> String {
        let rate = match self.sample_rate_hz {
            44_100 => "44.1 kHz".to_string(),
            88_200 => "88.2 kHz".to_string(),
            176_400 => "176.4 kHz".to_string(),
            352_800 => "352.8 kHz".to_string(),
            hz if hz % 1000 == 0 => format!("{} kHz", hz / 1000),
            hz => format!("{:.1} kHz", hz as f64 / 1000.0),
        };
        format!("{} bit, {}", self.bit_depth, rate)
    }
}

impl Default for AudioQuality {
    fn default() -> Self {
        Self::new(32, 384_000)
    }
}

impl fmt::Display for AudioQuality {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.format_label())
    }
}

/// Complete observed state of the active Sound Blaster AE-7 endpoint.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ae7State {
    pub endpoint_id: String,
    pub endpoint_name: String,
    pub driver_version: Option<String>,
    pub sound_core_attached: bool,
    pub is_default_render: bool,
    pub mix_format: MixFormat,
    /// Configured endpoint PCM format (`PKEY_AudioEngine_DeviceFormat`).
    pub device_format: AudioQuality,
    /// Normalized master volume `0.0..=1.0`.
    pub volume_scalar: f32,
    pub muted: bool,
    /// Real-time peak meter level `0.0..=1.0`.
    pub peak_level: f32,
    pub direct_mode: DirectModeState,
    pub output_mode: OutputMode,
    pub headphone_gain: HeadphoneGain,
    pub dac_filter: DacFilter,
    pub sbx: SbxSettings,
    pub eq: EqState,
    pub warnings: Vec<String>,
}

impl Default for Ae7State {
    fn default() -> Self {
        Self {
            endpoint_id: "{0.0.0.00000000}.{9b238073-d4a9-4235-a30e-0a2865078a3f}".to_string(),
            endpoint_name: "Speakers (Sound Blaster AE-7)".to_string(),
            driver_version: Some("6.0.105.65".to_string()),
            sound_core_attached: false,
            is_default_render: true,
            mix_format: MixFormat::default(),
            device_format: AudioQuality::default(),
            volume_scalar: 0.50,
            muted: false,
            peak_level: 0.0,
            direct_mode: DirectModeState::DirectMode,
            output_mode: OutputMode::Headphones,
            headphone_gain: HeadphoneGain::Normal,
            dac_filter: DacFilter::FastRollOff,
            sbx: SbxSettings::default(),
            eq: EqState::default(),
            warnings: Vec::new(),
        }
    }
}
