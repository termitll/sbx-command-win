// SPDX-License-Identifier: MIT OR Apache-2.0

//! Hardware backend trait and error types shared by Core Audio, `ISoundCore`, and `MockBackend`.

use crate::model::{
    Ae7State, AudioQuality, BassManagementState, CrystalVoiceState, DacFilter, DeviceControlState,
    DirectModeState, DirectMonitorState, EncoderState, EqState, HeadphoneGain, OutputMode,
    SbxSettings, SpeakerCalibratorState,
};
use std::fmt;

/// Identifies which control path is active at runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackendKind {
    Mock,
    WindowsSoundCore,
    WindowsCoreAudioOnly,
}

impl BackendKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Mock => "Mock (simulation)",
            Self::WindowsSoundCore => "Core Audio + CtxHdC64 ISoundCore",
            Self::WindowsCoreAudioOnly => "Core Audio only (read-only fallback)",
        }
    }
}

/// Errors returned by backend operations.
#[derive(Debug, Clone)]
pub enum BackendError {
    DeviceNotFound(String),
    NotSupported(&'static str),
    LockedInDirectMode(&'static str),
    ComFailure {
        context: &'static str,
        hresult: i32,
        detail: String,
    },
    InvalidArgument(String),
}

impl fmt::Display for BackendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DeviceNotFound(msg) => write!(f, "Supported audio card not found: {msg}"),
            Self::NotSupported(msg) => write!(f, "Not supported by active backend: {msg}"),
            Self::LockedInDirectMode(op) => {
                write!(f, "{op} is unavailable while Direct Mode is ON")
            }
            Self::ComFailure {
                context,
                hresult,
                detail,
            } => {
                write!(f, "{context} failed (HRESULT 0x{:08X}): {detail}", *hresult as u32)
            }
            Self::InvalidArgument(msg) => write!(f, "Invalid argument: {msg}"),
        }
    }
}

impl std::error::Error for BackendError {}

pub type BackendResult<T> = Result<T, BackendError>;

/// Read-only hardware diagnostic report (used by `--probe` CLI and About tab).
#[derive(Debug, Clone, Default)]
pub struct ProbeReport {
    pub text: String,
    pub sound_core_bound: bool,
    pub endpoint_id: Option<String>,
    pub endpoint_name: Option<String>,
}

/// Unified control abstraction over the AE-7 driver stack.
pub trait Ae7Backend {
    fn kind(&self) -> BackendKind;

    /// Read full current state (endpoint info, mix format, volume, mode, gain, filter).
    fn snapshot(&mut self) -> BackendResult<Ae7State>;

    /// Fast poll of peak meter scalar (`0.0..=1.0`).
    fn peak_level(&mut self) -> BackendResult<f32>;

    /// Set endpoint master volume scalar (`0.0..=1.0`).
    fn set_volume(&mut self, scalar: f32) -> BackendResult<()>;

    /// Set endpoint mute toggle.
    fn set_mute(&mut self, muted: bool) -> BackendResult<()>;

    /// Switch `Direct Mode` ON/OFF via the driver's control stack.
    fn set_direct_mode(&mut self, mode: DirectModeState) -> BackendResult<()>;

    /// Switch shared endpoint output (`Speakers` <-> `Headphones`).
    fn set_output_mode(&mut self, output: OutputMode) -> BackendResult<()>;

    /// Set Xamp headphone amplifier gain (`Low` / `Normal` / `High`).
    fn set_headphone_gain(&mut self, gain: HeadphoneGain) -> BackendResult<()>;

    /// Set ESS SABRE DAC reconstruction filter (`Fast` / `Slow` / `Minimum Phase`).
    fn set_dac_filter(&mut self, filter: DacFilter) -> BackendResult<()>;

    /// List supported `(bit_depth, sample_rate_hz)` combinations for the active mode/channels.
    fn supported_qualities(&mut self) -> Vec<AudioQuality> {
        Vec::new()
    }

    /// Change endpoint PCM format (`Audio Quality`) via `IPolicyConfig::SetDeviceFormat`.
    fn set_audio_quality(&mut self, _quality: AudioQuality) -> BackendResult<()> {
        Err(BackendError::NotSupported(
            "Audio Quality switching is not supported on this backend",
        ))
    }

    /// Stage 3: apply SBX settings (rejected when Direct Mode is active).
    fn apply_sbx(&mut self, _sbx: &SbxSettings) -> BackendResult<()> {
        Err(BackendError::NotSupported("SBX control is not available on this backend"))
    }

    /// Stage 3: apply only changed SBX fields relative to `prev` (master written last).
    fn apply_sbx_delta(&mut self, _prev: &SbxSettings, next: &SbxSettings) -> BackendResult<()> {
        self.apply_sbx(next)
    }

    /// Stage 3: toggle SBX Master (`THXEfx Master OnOff`) without rewriting child effects.
    fn set_sbx_master(&mut self, _enabled: bool) -> BackendResult<()> {
        Err(BackendError::NotSupported("SBX Master control is not available on this backend"))
    }

    /// Stage 3: toggle Scout Mode (rejected when Direct Mode is active).
    fn set_scout_mode(&mut self, _enabled: bool) -> BackendResult<()> {
        Err(BackendError::NotSupported("Scout Mode is not available on this backend"))
    }

    /// Stage 3: apply 10-band EQ state (rejected when Direct Mode is active).
    fn apply_eq(&mut self, _eq: &EqState) -> BackendResult<()> {
        Err(BackendError::NotSupported("EQ control is not available on this backend"))
    }

    /// Set raw `SpeakerConfig` mask reported by `EnumSpeakerConfig`.
    fn set_speaker_config(&mut self, _mask: u32) -> BackendResult<()> {
        Err(BackendError::NotSupported(
            "Speaker configuration switching is not available on this backend",
        ))
    }

    /// Apply changed fields of `Device Control` (`feat=0x01000001`).
    fn apply_device_ctrl(
        &mut self,
        _prev: &DeviceControlState,
        _next: &DeviceControlState,
    ) -> BackendResult<()> {
        Err(BackendError::NotSupported(
            "Device Control settings are not available on this backend",
        ))
    }

    /// Apply `Bass Management` (`feat=0x10000040`, rejected in Direct Mode).
    fn apply_bass_mgmt(&mut self, _next: &BassManagementState) -> BackendResult<()> {
        Err(BackendError::NotSupported(
            "Bass Management is not available on this backend",
        ))
    }

    /// Apply `Speaker Calibrator` (`feat=0x10000100`).
    fn apply_speaker_cal(&mut self, _next: &SpeakerCalibratorState) -> BackendResult<()> {
        Err(BackendError::NotSupported(
            "Speaker Calibrator is not available on this backend",
        ))
    }

    /// Apply SPDIF encoders (`DTS Interactive` / `Dolby Digital Live`).
    fn apply_encoders(
        &mut self,
        _prev: &EncoderState,
        _next: &EncoderState,
    ) -> BackendResult<()> {
        Err(BackendError::NotSupported(
            "SPDIF encoder controls are not available on this backend",
        ))
    }

    /// Apply `Direct Monitor Control` (`feat=0x01000005`).
    fn apply_direct_monitor(&mut self, _next: &DirectMonitorState) -> BackendResult<()> {
        Err(BackendError::NotSupported(
            "Direct Monitor Control is not available on this backend",
        ))
    }

    /// Apply changed `CrystalVoice` (`VIP`) capture DSP parameters.
    fn apply_crystal_voice(
        &mut self,
        _prev: &CrystalVoiceState,
        _next: &CrystalVoiceState,
    ) -> BackendResult<()> {
        Err(BackendError::NotSupported(
            "CrystalVoice DSP is not available on this backend",
        ))
    }

    /// Returns `true` once if the driver pushed a state-change event (`IEventNotify`) since last check.
    fn take_dirty_flag(&self) -> bool {
        false
    }

    /// Produce a read-only diagnostic dump (Core Audio endpoints + `ISoundCore` parameter tree).
    fn probe_report(&mut self) -> BackendResult<ProbeReport>;
}
