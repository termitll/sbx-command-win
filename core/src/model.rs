// SPDX-License-Identifier: MIT OR Apache-2.0

//! Domain state model for Sound Blaster AE-7 on Windows 11.

use serde::{Deserialize, Serialize};
use std::fmt;

/// Center frequencies (Hz) for the 10-band graphic equalizer.
pub const EQ_BAND_FREQS_HZ: [u32; 10] = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];

/// Short display labels for the 10-band graphic equalizer.
pub const EQ_BAND_LABELS: [&str; 10] = [
    "31 Hz", "62 Hz", "125 Hz", "250 Hz", "500 Hz", "1 kHz", "2 kHz", "4 kHz", "8 kHz", "16 kHz",
];

/// Channel labels for the 8-channel Speaker Calibrator (`feat=0x10000100`).
pub const CAL_CHANNEL_LABELS: [&str; 8] = ["FL", "FR", "FC", "LFE", "RL", "RR", "SL", "SR"];

/// Default center frequency labels for the 8-band VIP Mic EQ (`feat=0x20000040`).
pub const MIC_EQ_BAND_LABELS: [&str; 8] = [
    "62 Hz", "125 Hz", "250 Hz", "500 Hz", "1 kHz", "2 kHz", "4 kHz", "6 kHz",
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

/// Supported Creative Sound Blaster models (AE-series from `oem92.inf`, plus Level 2 Z-series experimental).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CardModel {
    #[default]
    Ae7,
    Ae5Plus,
    Ae5,
    Ae3,
    Ae9,
    Ae9Pe,
    SbZ,
    SbZSe,
    SbZx,
    SbZxR,
    Recon3d,
    GenericSoundBlaster,
}

impl CardModel {
    pub const ALL: [Self; 11] = [
        Self::Ae7,
        Self::Ae5Plus,
        Self::Ae5,
        Self::Ae3,
        Self::Ae9,
        Self::Ae9Pe,
        Self::SbZ,
        Self::SbZSe,
        Self::SbZx,
        Self::SbZxR,
        Self::Recon3d,
    ];

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Ae7 => "Sound Blaster AE-7",
            Self::Ae5Plus => "Sound BlasterX AE-5 Plus",
            Self::Ae5 => "Sound BlasterX AE-5",
            Self::Ae3 => "Sound BlasterX AE-3",
            Self::Ae9 => "Sound Blaster AE-9",
            Self::Ae9Pe => "Sound Blaster AE-9PE",
            Self::SbZ => "Sound Blaster Z",
            Self::SbZSe => "Sound Blaster Z SE",
            Self::SbZx => "Sound Blaster Zx",
            Self::SbZxR => "Sound Blaster ZxR",
            Self::Recon3d => "Sound Blaster Recon3D",
            Self::GenericSoundBlaster => "Sound Blaster (Generic)",
        }
    }

    pub const fn cli_code(self) -> &'static str {
        match self {
            Self::Ae7 => "ae7",
            Self::Ae5Plus => "ae5plus",
            Self::Ae5 => "ae5",
            Self::Ae3 => "ae3",
            Self::Ae9 => "ae9",
            Self::Ae9Pe => "ae9pe",
            Self::SbZ => "sbz",
            Self::SbZSe => "sbzse",
            Self::SbZx => "sbzx",
            Self::SbZxR => "sbzxr",
            Self::Recon3d => "recon3d",
            Self::GenericSoundBlaster => "generic",
        }
    }

    /// Only AE-7 has been verified live on hardware; all other models are experimental.
    pub const fn is_verified(self) -> bool {
        matches!(self, Self::Ae7)
    }

    /// Ordered Creative `SBCommand\Product\<dir>` lookup candidates (read-only).
    pub const fn product_dirs(self) -> &'static [&'static str] {
        match self {
            Self::Ae7 => &["AE7"],
            Self::Ae5Plus => &["AE5Plus", "AE5", "AE7"],
            Self::Ae5 => &["AE5", "AE5Plus", "AE7"],
            Self::Ae3 => &["AE3", "AE5", "AE7"],
            Self::Ae9 => &["AE9", "AE7"],
            Self::Ae9Pe => &["AE9PE", "AE9", "AE7"],
            Self::SbZ | Self::SbZSe | Self::SbZx | Self::SbZxR => &["SBZ", "AE7"],
            Self::Recon3d => &["Recon3D", "AE7"],
            Self::GenericSoundBlaster => &["AE7"],
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "ae7" | "ae-7" => Some(Self::Ae7),
            "ae5plus" | "ae5-plus" | "ae-5-plus" | "ae-5 plus" => Some(Self::Ae5Plus),
            "ae5" | "ae-5" => Some(Self::Ae5),
            "ae3" | "ae-3" => Some(Self::Ae3),
            "ae9pe" | "ae9-pe" | "ae-9pe" | "ae-9-pe" => Some(Self::Ae9Pe),
            "ae9" | "ae-9" => Some(Self::Ae9),
            "sbz" | "z" => Some(Self::SbZ),
            "sbzse" | "zse" | "z-se" => Some(Self::SbZSe),
            "sbzx" | "zx" => Some(Self::SbZx),
            "sbzxr" | "zxr" => Some(Self::SbZxR),
            "recon3d" | "recon-3d" => Some(Self::Recon3d),
            "generic" => Some(Self::GenericSoundBlaster),
            _ => None,
        }
    }

    /// Classify an endpoint from Core Audio friendly/adapter strings.
    /// Excludes `MSHDAudio` daughter codecs (`AE-9s`, `AE-9PEs`) declared in `oem92.inf`.
    pub fn detect_from_names(friendly: &str, adapter: &str) -> Option<Self> {
        let f = friendly.to_ascii_lowercase();
        let a = adapter.to_ascii_lowercase();
        let combined = format!("{f} {a}");
        if combined.contains("ae-9s") || combined.contains("ae-9pes") {
            return None;
        }
        if combined.contains("ae-5 plus") || combined.contains("ae5plus") || combined.contains("ae-5plus") {
            return Some(Self::Ae5Plus);
        }
        if combined.contains("ae-5") {
            return Some(Self::Ae5);
        }
        if combined.contains("ae-3") {
            return Some(Self::Ae3);
        }
        if combined.contains("ae-9pe") {
            return Some(Self::Ae9Pe);
        }
        if combined.contains("ae-9") {
            return Some(Self::Ae9);
        }
        if combined.contains("ae-7") {
            return Some(Self::Ae7);
        }
        if combined.contains("sound blaster zxr") {
            return Some(Self::SbZxR);
        }
        if combined.contains("sound blaster zx") {
            return Some(Self::SbZx);
        }
        if combined.contains("sound blaster z se") || combined.contains("sound blaster zse") {
            return Some(Self::SbZSe);
        }
        if combined.contains("sound blaster z") {
            return Some(Self::SbZ);
        }
        if combined.contains("recon3d") {
            return Some(Self::Recon3d);
        }
        if combined.contains("sound blaster") {
            return Some(Self::GenericSoundBlaster);
        }
        None
    }

    pub const fn is_ae_series(self) -> bool {
        matches!(
            self,
            Self::Ae7 | Self::Ae5Plus | Self::Ae5 | Self::Ae3 | Self::Ae9 | Self::Ae9Pe
        )
    }
}

impl fmt::Display for CardModel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.display_name())
    }
}

/// Speaker configuration option reported by `EnumSpeakerConfig`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeakerConfigOption {
    pub mask: u32,
    pub label: String,
}

impl SpeakerConfigOption {
    pub fn label_for_mask(mask: u32) -> String {
        match mask {
            0x9000_0000 => "Direct Stereo (2ch)".to_string(),
            0x8000_0000 => "DSP Mode".to_string(),
            0x0003_F03F => "5.1 Surround".to_string(),
            0x0000_3003 => "Stereo (2.0 / 2.1)".to_string(),
            0x1000_3003 => "Stereo (Virtual)".to_string(),
            other => format!("0x{other:08X}"),
        }
    }
}

/// Extra `Device Control` (`feat=0x01000001`) toggles & read-only jack status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceControlState {
    pub led_enabled: bool,
    pub hp_jack_mute_speaker: bool,
    pub hp_jack_optimize_hp: bool,
    pub retain_hp_load: bool,
    pub spdif_out_source: u32,
    pub line_out_config: u32,
    pub line_mic1_config: u32,
    pub line_mic2_config: u32,
    pub jack_status: u32,
}

impl Default for DeviceControlState {
    fn default() -> Self {
        Self {
            led_enabled: true,
            hp_jack_mute_speaker: false,
            hp_jack_optimize_hp: false,
            retain_hp_load: true,
            spdif_out_source: 0,
            line_out_config: 0,
            line_mic1_config: 0,
            line_mic2_config: 1,
            jack_status: 0,
        }
    }
}

/// `Bass Management` (`feat=0x10000040`) state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BassManagementState {
    pub enabled: bool,
    pub crossover_hz: f32,
    pub small_front: bool,
    pub small_center: bool,
    pub small_rear: bool,
    pub small_side: bool,
    pub subwoofer_boost: bool,
}

impl Default for BassManagementState {
    fn default() -> Self {
        Self {
            enabled: false,
            crossover_hz: 80.0,
            small_front: true,
            small_center: true,
            small_rear: true,
            small_side: true,
            subwoofer_boost: false,
        }
    }
}

/// Per-channel state for `Speaker Calibrator` (`feat=0x10000100`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct SpeakerCalChannel {
    pub level_db: f32,
    pub invert: bool,
    pub delay_ms: f32,
}

/// 8-channel `Speaker Calibrator` (`feat=0x10000100`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct SpeakerCalibratorState {
    pub center_eq_enabled: bool,
    pub channels: [SpeakerCalChannel; 8],
}

/// SPDIF hardware encoders (`DTS Interactive` + `Dolby Digital Live`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct EncoderState {
    pub dts_enabled: bool,
    pub dts_neo_pc_enabled: bool,
    pub dts_neo_pc_mode: u32,
    pub dts_neo_pc_level_db: f32,
    pub ddl_enabled: bool,
}

/// `Direct Monitor Control` (`feat=0x01000005`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct DirectMonitorState {
    pub line_in1: bool,
    pub mic1: bool,
    pub fp_mic1: bool,
    pub fp_aux1: bool,
    pub line_in2: bool,
    pub mic2: bool,
}

/// `CrystalVoice` (`VIP`) capture DSP state (`0x20000001..0x20000040` + master).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CrystalVoiceState {
    pub master_enabled: bool,
    pub nr_enabled: bool,
    pub nr_strength: f32,
    pub aec_enabled: bool,
    pub aec_delay_ms: f32,
    pub aec_auto_delay: bool,
    pub mic_svm_enabled: bool,
    pub mic_svm_strength: f32,
    pub voice_fx_enabled: bool,
    pub formant1_hz: f32,
    pub formant2_hz: f32,
    pub formant3_hz: f32,
    pub pitch_mod: f32,
    pub envelope_mod: f32,
    pub pitch_var: f32,
    pub quiver_depth: f32,
    pub contour_depth: f32,
    pub mic_eq_enabled: bool,
    pub mic_eq_bands_db: [f32; 8],
}

impl Default for CrystalVoiceState {
    fn default() -> Self {
        Self {
            master_enabled: false,
            nr_enabled: false,
            nr_strength: 0.5,
            aec_enabled: false,
            aec_delay_ms: 0.73,
            aec_auto_delay: false,
            mic_svm_enabled: false,
            mic_svm_strength: 0.74,
            voice_fx_enabled: false,
            formant1_hz: 400.0,
            formant2_hz: 1400.0,
            formant3_hz: 2000.0,
            pitch_mod: 1.0,
            envelope_mod: 1.0,
            pitch_var: 1.0,
            quiver_depth: 0.0,
            contour_depth: 0.0,
            mic_eq_enabled: false,
            mic_eq_bands_db: [0.0; 8],
        }
    }
}

/// Runtime capabilities probed dynamically from `ISoundCore` (`EnumFeatures` / `EnumParams`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceCapabilities {
    pub has_direct_mode: bool,
    pub has_speaker_config: bool,
    pub has_output_select: bool,
    pub has_hp_gain: bool,
    pub has_dac_filter: bool,
    pub has_led_control: bool,
    pub has_hp_jack_mute: bool,
    pub has_hp_jack_optimize: bool,
    pub has_retain_hp_load: bool,
    pub has_spdif_out_source: bool,
    pub has_line_configs: bool,
    pub has_jack_status: bool,
    pub has_sbx_master: bool,
    pub has_scout: bool,
    pub has_surround: bool,
    pub has_crystalizer: bool,
    pub has_bass: bool,
    pub has_svm: bool,
    pub has_dialog_plus: bool,
    pub has_eq: bool,
    pub has_bass_mgmt: bool,
    pub has_speaker_cal: bool,
    pub has_dts_encoder: bool,
    pub has_ddl_encoder: bool,
    pub has_direct_monitor: bool,
    pub has_vip_master: bool,
    pub has_vip_nr: bool,
    pub has_vip_aec: bool,
    pub has_vip_mic_svm: bool,
    pub has_vip_voice_fx: bool,
    pub has_vip_mic_eq: bool,
}

impl DeviceCapabilities {
    pub const fn all() -> Self {
        Self {
            has_direct_mode: true,
            has_speaker_config: true,
            has_output_select: true,
            has_hp_gain: true,
            has_dac_filter: true,
            has_led_control: true,
            has_hp_jack_mute: true,
            has_hp_jack_optimize: true,
            has_retain_hp_load: true,
            has_spdif_out_source: true,
            has_line_configs: true,
            has_jack_status: true,
            has_sbx_master: true,
            has_scout: true,
            has_surround: true,
            has_crystalizer: true,
            has_bass: true,
            has_svm: true,
            has_dialog_plus: true,
            has_eq: true,
            has_bass_mgmt: true,
            has_speaker_cal: true,
            has_dts_encoder: true,
            has_ddl_encoder: true,
            has_direct_monitor: true,
            has_vip_master: true,
            has_vip_nr: true,
            has_vip_aec: true,
            has_vip_mic_svm: true,
            has_vip_voice_fx: true,
            has_vip_mic_eq: true,
        }
    }

    pub const fn none() -> Self {
        Self {
            has_direct_mode: false,
            has_speaker_config: false,
            has_output_select: false,
            has_hp_gain: false,
            has_dac_filter: false,
            has_led_control: false,
            has_hp_jack_mute: false,
            has_hp_jack_optimize: false,
            has_retain_hp_load: false,
            has_spdif_out_source: false,
            has_line_configs: false,
            has_jack_status: false,
            has_sbx_master: false,
            has_scout: false,
            has_surround: false,
            has_crystalizer: false,
            has_bass: false,
            has_svm: false,
            has_dialog_plus: false,
            has_eq: false,
            has_bass_mgmt: false,
            has_speaker_cal: false,
            has_dts_encoder: false,
            has_ddl_encoder: false,
            has_direct_monitor: false,
            has_vip_master: false,
            has_vip_nr: false,
            has_vip_aec: false,
            has_vip_mic_svm: false,
            has_vip_voice_fx: false,
            has_vip_mic_eq: false,
        }
    }

    pub const fn has_any_sbx(self) -> bool {
        self.has_sbx_master
            || self.has_surround
            || self.has_crystalizer
            || self.has_bass
            || self.has_svm
            || self.has_dialog_plus
    }

    pub const fn has_any_device_ctrl(self) -> bool {
        self.has_led_control
            || self.has_hp_jack_mute
            || self.has_hp_jack_optimize
            || self.has_retain_hp_load
            || self.has_spdif_out_source
            || self.has_line_configs
            || self.has_jack_status
    }

    pub const fn has_any_recording(self) -> bool {
        self.has_direct_monitor
            || self.has_vip_master
            || self.has_vip_nr
            || self.has_vip_aec
            || self.has_vip_mic_svm
            || self.has_vip_voice_fx
            || self.has_vip_mic_eq
    }
}

impl Default for DeviceCapabilities {
    fn default() -> Self {
        Self::all()
    }
}

/// Summary of a discovered active Sound Blaster render endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub id: String,
    pub friendly_name: String,
    pub adapter_name: String,
    pub model: CardModel,
    pub is_default_render: bool,
}

/// Complete observed state of the active Sound Blaster endpoint.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ae7State {
    pub endpoint_id: String,
    pub endpoint_name: String,
    #[serde(default)]
    pub card_model: CardModel,
    #[serde(default)]
    pub caps: DeviceCapabilities,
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
    #[serde(default)]
    pub speaker_config_mask: u32,
    #[serde(default)]
    pub speaker_configs: Vec<SpeakerConfigOption>,
    #[serde(default)]
    pub device_ctrl: DeviceControlState,
    #[serde(default)]
    pub bass_mgmt: BassManagementState,
    #[serde(default)]
    pub speaker_cal: SpeakerCalibratorState,
    #[serde(default)]
    pub encoders: EncoderState,
    #[serde(default)]
    pub direct_monitor: DirectMonitorState,
    #[serde(default)]
    pub crystal_voice: CrystalVoiceState,
    pub warnings: Vec<String>,
}

impl Default for Ae7State {
    fn default() -> Self {
        Self {
            endpoint_id: "<none>".to_string(),
            endpoint_name: "Speakers (Sound Blaster AE-7)".to_string(),
            card_model: CardModel::Ae7,
            caps: DeviceCapabilities::all(),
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
            speaker_config_mask: 0x9000_0000,
            speaker_configs: vec![
                SpeakerConfigOption {
                    mask: 0x0003_F03F,
                    label: SpeakerConfigOption::label_for_mask(0x0003_F03F),
                },
                SpeakerConfigOption {
                    mask: 0x0000_3003,
                    label: SpeakerConfigOption::label_for_mask(0x0000_3003),
                },
                SpeakerConfigOption {
                    mask: 0x1000_3003,
                    label: SpeakerConfigOption::label_for_mask(0x1000_3003),
                },
                SpeakerConfigOption {
                    mask: 0x8000_0000,
                    label: SpeakerConfigOption::label_for_mask(0x8000_0000),
                },
                SpeakerConfigOption {
                    mask: 0x9000_0000,
                    label: SpeakerConfigOption::label_for_mask(0x9000_0000),
                },
            ],
            device_ctrl: DeviceControlState::default(),
            bass_mgmt: BassManagementState::default(),
            speaker_cal: SpeakerCalibratorState::default(),
            encoders: EncoderState::default(),
            direct_monitor: DirectMonitorState::default(),
            crystal_voice: CrystalVoiceState::default(),
            warnings: Vec::new(),
        }
    }
}
