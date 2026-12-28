// SPDX-License-Identifier: MIT OR Apache-2.0

//! Deterministic mock backend for unit tests, Linux UI preview, and hardware-free runs.

use crate::backend::{Ae7Backend, BackendError, BackendKind, BackendResult, ProbeReport};
use crate::model::{
    Ae7State, AudioQuality, BassManagementState, CardModel, CrystalVoiceState, DacFilter,
    DeviceCapabilities, DeviceControlState, DirectModeState, DirectMonitorState, EncoderState,
    EqState, HeadphoneGain, MixFormat, OutputMode, SbxSettings, SpeakerCalibratorState,
};

pub struct MockBackend {
    state: Ae7State,
    tick: u32,
}

impl Default for MockBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl MockBackend {
    pub fn new() -> Self {
        Self::with_model(CardModel::Ae7)
    }

    pub fn with_model(model: CardModel) -> Self {
        let mut state = Ae7State {
            card_model: model,
            endpoint_name: format!("Speakers ({})", model.display_name()),
            caps: DeviceCapabilities::all(),
            sound_core_attached: false,
            ..Ae7State::default()
        };
        if !model.is_verified() {
            state.warnings.push(format!(
                "Experimental model preview: {} (hardware mappings unverified outside AE-7).",
                model.display_name()
            ));
        }
        state.warnings.push("Mock backend active — no hardware commands are sent.".to_string());
        Self { state, tick: 0 }
    }

    fn sync_mix_format_for_mode(&mut self) {
        self.state.mix_format = match self.state.direct_mode {
            DirectModeState::DirectMode => MixFormat {
                channels: 2,
                sample_rate_hz: 384_000,
                bits_per_sample: 32,
                valid_bits_per_sample: 32,
                channel_mask: 0x03,
                is_float: true,
            },
            DirectModeState::DspMode => MixFormat {
                channels: 6,
                sample_rate_hz: 96_000,
                bits_per_sample: 32,
                valid_bits_per_sample: 32,
                channel_mask: 0x3F,
                is_float: true,
            },
        };
        self.state.device_format = AudioQuality::new(
            self.state.device_format.bit_depth,
            self.state.mix_format.sample_rate_hz,
        );
    }
}

impl Ae7Backend for MockBackend {
    fn kind(&self) -> BackendKind {
        BackendKind::Mock
    }

    fn snapshot(&mut self) -> BackendResult<Ae7State> {
        Ok(self.state.clone())
    }

    fn peak_level(&mut self) -> BackendResult<f32> {
        self.tick = self.tick.wrapping_add(1);
        if self.state.muted || self.state.volume_scalar <= 0.001 {
            self.state.peak_level = 0.0;
        } else {
            // Smooth synthetic meter bar so UI preview shows live activity.
            let phase = (self.tick as f32) * 0.23;
            let wave = (phase.sin() * 0.35 + (phase * 2.17).cos() * 0.15 + 0.50).clamp(0.0, 1.0);
            self.state.peak_level = wave * self.state.volume_scalar * 0.85;
        }
        Ok(self.state.peak_level)
    }

    fn set_volume(&mut self, scalar: f32) -> BackendResult<()> {
        if !(0.0..=1.0).contains(&scalar) {
            return Err(BackendError::InvalidArgument(format!("volume {scalar} outside 0.0..=1.0")));
        }
        self.state.volume_scalar = scalar;
        Ok(())
    }

    fn set_mute(&mut self, muted: bool) -> BackendResult<()> {
        self.state.muted = muted;
        Ok(())
    }

    fn set_direct_mode(&mut self, mode: DirectModeState) -> BackendResult<()> {
        self.state.direct_mode = mode;
        self.state.speaker_config_mask = match mode {
            DirectModeState::DirectMode => 0x9000_0000,
            DirectModeState::DspMode => 0x8000_0000,
        };
        self.sync_mix_format_for_mode();
        Ok(())
    }

    fn set_output_mode(&mut self, output: OutputMode) -> BackendResult<()> {
        self.state.output_mode = output;
        Ok(())
    }

    fn set_headphone_gain(&mut self, gain: HeadphoneGain) -> BackendResult<()> {
        self.state.headphone_gain = gain;
        Ok(())
    }

    fn set_dac_filter(&mut self, filter: DacFilter) -> BackendResult<()> {
        self.state.dac_filter = filter;
        Ok(())
    }

    fn supported_qualities(&mut self) -> Vec<AudioQuality> {
        let max_rate = match self.state.direct_mode {
            DirectModeState::DirectMode => 384_000,
            DirectModeState::DspMode => 96_000,
        };
        let mut out = Vec::new();
        for bits in AudioQuality::CANDIDATE_BITS {
            for rate in AudioQuality::CANDIDATE_RATES {
                if rate <= max_rate {
                    out.push(AudioQuality::new(bits, rate));
                }
            }
        }
        out
    }

    fn set_audio_quality(&mut self, quality: AudioQuality) -> BackendResult<()> {
        let supported = self.supported_qualities();
        if !supported.contains(&quality) {
            return Err(BackendError::InvalidArgument(format!(
                "Unsupported quality in current mode: {quality}"
            )));
        }
        self.state.device_format = quality;
        self.state.mix_format.sample_rate_hz = quality.sample_rate_hz;
        Ok(())
    }

    fn apply_sbx(&mut self, sbx: &SbxSettings) -> BackendResult<()> {
        if self.state.direct_mode.effects_locked() {
            return Err(BackendError::LockedInDirectMode("SBX"));
        }
        self.state.sbx = sbx.clone();
        Ok(())
    }

    fn apply_sbx_delta(&mut self, _prev: &SbxSettings, next: &SbxSettings) -> BackendResult<()> {
        self.apply_sbx(next)
    }

    fn set_sbx_master(&mut self, enabled: bool) -> BackendResult<()> {
        if self.state.direct_mode.effects_locked() {
            return Err(BackendError::LockedInDirectMode("SBX Master"));
        }
        self.state.sbx.master_enabled = enabled;
        Ok(())
    }

    fn set_scout_mode(&mut self, enabled: bool) -> BackendResult<()> {
        if self.state.direct_mode.effects_locked() {
            return Err(BackendError::LockedInDirectMode("Scout Mode"));
        }
        self.state.sbx.scout_enabled = enabled;
        Ok(())
    }

    fn apply_eq(&mut self, eq: &EqState) -> BackendResult<()> {
        if self.state.direct_mode.effects_locked() {
            return Err(BackendError::LockedInDirectMode("EQ"));
        }
        self.state.eq = eq.clone();
        Ok(())
    }

    fn set_speaker_config(&mut self, mask: u32) -> BackendResult<()> {
        self.state.speaker_config_mask = mask;
        self.state.direct_mode = if mask == 0x9000_0000 {
            DirectModeState::DirectMode
        } else {
            DirectModeState::DspMode
        };
        self.sync_mix_format_for_mode();
        Ok(())
    }

    fn apply_device_ctrl(
        &mut self,
        _prev: &DeviceControlState,
        next: &DeviceControlState,
    ) -> BackendResult<()> {
        self.state.device_ctrl = next.clone();
        Ok(())
    }

    fn apply_bass_mgmt(&mut self, next: &BassManagementState) -> BackendResult<()> {
        if self.state.direct_mode.effects_locked() {
            return Err(BackendError::LockedInDirectMode("Bass Management"));
        }
        self.state.bass_mgmt = next.clone();
        Ok(())
    }

    fn apply_speaker_cal(&mut self, next: &SpeakerCalibratorState) -> BackendResult<()> {
        self.state.speaker_cal = next.clone();
        Ok(())
    }

    fn apply_encoders(
        &mut self,
        _prev: &EncoderState,
        next: &EncoderState,
    ) -> BackendResult<()> {
        self.state.encoders = next.clone();
        Ok(())
    }

    fn apply_direct_monitor(&mut self, next: &DirectMonitorState) -> BackendResult<()> {
        self.state.direct_monitor = next.clone();
        Ok(())
    }

    fn apply_crystal_voice(
        &mut self,
        _prev: &CrystalVoiceState,
        next: &CrystalVoiceState,
    ) -> BackendResult<()> {
        self.state.crystal_voice = next.clone();
        Ok(())
    }

    fn probe_report(&mut self) -> BackendResult<ProbeReport> {
        Ok(ProbeReport {
            text: format!(
                "Backend: {}\nEndpoint: {} ({})\nMode: {:?}\nMixFormat: {}\nOutput: {:?}\nHP Gain: {:?}\nDAC Filter: {:?}\n",
                self.kind().label(),
                self.state.endpoint_name,
                self.state.endpoint_id,
                self.state.direct_mode,
                self.state.mix_format.display_compact(),
                self.state.output_mode,
                self.state.headphone_gain,
                self.state.dac_filter,
            ),
            sound_core_bound: false,
            endpoint_id: Some(self.state.endpoint_id.clone()),
            endpoint_name: Some(self.state.endpoint_name.clone()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direct_mode_switches_mix_format_and_locks_effects() {
        let mut backend = MockBackend::new();
        assert_eq!(backend.snapshot().unwrap().mix_format.sample_rate_hz, 384_000);
        assert!(matches!(
            backend.apply_sbx(&SbxSettings::default()),
            Err(BackendError::LockedInDirectMode("SBX"))
        ));

        backend.set_direct_mode(DirectModeState::DspMode).unwrap();
        let snap = backend.snapshot().unwrap();
        assert_eq!(snap.mix_format.channels, 6);
        assert_eq!(snap.mix_format.sample_rate_hz, 96_000);
        assert_eq!(snap.mix_format.channel_mask, 0x3F);
        assert!(backend.apply_sbx(&SbxSettings::default()).is_ok());
        assert!(backend.apply_eq(&EqState::default()).is_ok());
    }

    #[test]
    fn gain_filter_output_and_volume_roundtrip() {
        let mut backend = MockBackend::new();
        backend.set_output_mode(OutputMode::Speakers).unwrap();
        backend.set_headphone_gain(HeadphoneGain::High).unwrap();
        backend.set_dac_filter(DacFilter::MinimumPhase).unwrap();
        backend.set_volume(0.75).unwrap();
        backend.set_mute(true).unwrap();

        let snap = backend.snapshot().unwrap();
        assert_eq!(snap.output_mode, OutputMode::Speakers);
        assert_eq!(snap.headphone_gain, HeadphoneGain::High);
        assert_eq!(snap.dac_filter, DacFilter::MinimumPhase);
        assert!((snap.volume_scalar - 0.75).abs() < f32::EPSILON);
        assert!(snap.muted);
        assert_eq!(backend.peak_level().unwrap(), 0.0);
        assert!(matches!(
            backend.set_volume(1.5),
            Err(BackendError::InvalidArgument(_))
        ));
    }

    #[test]
    fn audio_quality_respects_direct_vs_dsp_mode() {
        let mut backend = MockBackend::new();
        let direct_q = backend.supported_qualities();
        assert!(direct_q.contains(&AudioQuality::new(32, 384_000)));
        backend.set_audio_quality(AudioQuality::new(24, 192_000)).unwrap();
        assert_eq!(backend.snapshot().unwrap().device_format, AudioQuality::new(24, 192_000));

        backend.set_direct_mode(DirectModeState::DspMode).unwrap();
        let dsp_q = backend.supported_qualities();
        assert!(!dsp_q.contains(&AudioQuality::new(32, 384_000)));
        assert!(dsp_q.contains(&AudioQuality::new(32, 96_000)));
        assert!(backend.set_audio_quality(AudioQuality::new(32, 192_000)).is_err());
    }

    #[test]
    fn sbx_master_toggle_preserves_children_and_locks_in_direct() {
        let mut backend = MockBackend::new();
        assert!(matches!(
            backend.set_sbx_master(false),
            Err(BackendError::LockedInDirectMode("SBX Master"))
        ));

        backend.set_direct_mode(DirectModeState::DspMode).unwrap();
        let sbx = SbxSettings {
            master_enabled: true,
            surround_enabled: true,
            surround_level: 0.42,
            ..SbxSettings::default()
        };
        backend.apply_sbx(&sbx).unwrap();

        backend.set_sbx_master(false).unwrap();
        let snap = backend.snapshot().unwrap();
        assert!(!snap.sbx.master_enabled);
        assert!(snap.sbx.surround_enabled);
        assert!((snap.sbx.surround_level - 0.42).abs() < f32::EPSILON);

        backend.set_sbx_master(true).unwrap();
        assert!(backend.snapshot().unwrap().sbx.master_enabled);
    }

    #[test]
    fn card_model_detects_ae_series_and_skips_daughter_codecs() {
        assert_eq!(
            CardModel::detect_from_names("Speakers (Sound Blaster AE-7)", "Sound Blaster AE-7"),
            Some(CardModel::Ae7)
        );
        assert_eq!(
            CardModel::detect_from_names("Speakers (Sound BlasterX AE-5 Plus)", ""),
            Some(CardModel::Ae5Plus)
        );
        assert_eq!(
            CardModel::detect_from_names("Speakers (Sound BlasterX AE-5)", ""),
            Some(CardModel::Ae5)
        );
        assert_eq!(
            CardModel::detect_from_names("Speakers (Sound BlasterX AE-3)", ""),
            Some(CardModel::Ae3)
        );
        assert_eq!(
            CardModel::detect_from_names("Speakers (Sound Blaster AE-9PE)", ""),
            Some(CardModel::Ae9Pe)
        );
        assert_eq!(
            CardModel::detect_from_names("Speakers (Sound Blaster AE-9)", ""),
            Some(CardModel::Ae9)
        );
        // Secondary MSHDAudio daughter codecs must be skipped.
        assert_eq!(CardModel::detect_from_names("Sound Blaster AE-9s", ""), None);
        assert_eq!(CardModel::detect_from_names("Sound Blaster AE-9PEs", ""), None);
        // Level 2 experimental Z-series / Recon3D detection.
        assert_eq!(CardModel::detect_from_names("Speakers (Sound Blaster ZxR)", ""), Some(CardModel::SbZxR));
        assert_eq!(CardModel::detect_from_names("Speakers (Sound Blaster Z SE)", ""), Some(CardModel::SbZSe));
        assert_eq!(CardModel::detect_from_names("Speakers (Sound Blaster Z)", ""), Some(CardModel::SbZ));
        assert_eq!(CardModel::detect_from_names("Speakers (Sound Blaster Recon3D)", ""), Some(CardModel::Recon3d));
        // Non-Creative endpoints must be ignored.
        assert_eq!(CardModel::detect_from_names("Realtek(R) Audio", "Realtek High Definition Audio"), None);
    }
}
