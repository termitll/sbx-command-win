// SPDX-License-Identifier: MIT OR Apache-2.0

//! Live Windows 11 backend combining Core Audio (`WASAPI`) and `CtxHdC64.dll` (`ISoundCore`).

pub mod core_audio;
pub mod sound_core;
pub mod sound_core_abi;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::backend::{Ae7Backend, BackendError, BackendKind, BackendResult, ProbeReport};
use crate::model::{
    Ae7State, AudioQuality, BassManagementState, CrystalVoiceState, DacFilter, DeviceCapabilities,
    DeviceControlState, DeviceInfo, DirectModeState, DirectMonitorState, EncoderState, EqState,
    HeadphoneGain, OutputMode, SbxSettings, SpeakerCalibratorState,
};
use crate::win::core_audio::{ComGuard, CoreAudioEndpoint, find_ae_endpoint, list_ae_devices};
use crate::win::sound_core::{EventSubscription, SoundCoreClient};
use crate::win::sound_core_abi::{CONTEXT_CURRENT, feature, param_malcolm, param_processing};

pub struct WinAe7Backend {
    _com: ComGuard,
    endpoint: CoreAudioEndpoint,
    /// Must drop BEFORE `sound_core` so `UnregisterEventCallback` runs while `ISoundCore` is valid.
    event_sub: Option<EventSubscription>,
    sound_core: Option<SoundCoreClient>,
    caps: DeviceCapabilities,
    dirty: Arc<AtomicBool>,
    init_warnings: Vec<String>,
}

impl WinAe7Backend {
    pub fn list_devices() -> BackendResult<Vec<DeviceInfo>> {
        let _com = ComGuard::init_sta();
        list_ae_devices()
    }

    pub fn list_unmatched_render_names() -> Vec<String> {
        let _com = ComGuard::init_sta();
        core_audio::list_render_endpoint_names()
    }

    pub fn open() -> BackendResult<Self> {
        Self::open_with_selector(None)
    }

    pub fn open_with_selector(selector: Option<&str>) -> BackendResult<Self> {
        let com = ComGuard::init_sta();
        let endpoint = find_ae_endpoint(selector)?;
        let dirty = Arc::new(AtomicBool::new(false));
        let mut init_warnings = Vec::new();
        if !endpoint.model.is_verified() {
            init_warnings.push(format!(
                "Experimental device support: {} (only AE-7 is hardware-verified; please share --probe-file output).",
                endpoint.model.display_name()
            ));
        }
        let sound_core = match SoundCoreClient::create() {
            Ok(mut sc) => match sc.bind_endpoint(&endpoint.id) {
                Ok(()) => Some(sc),
                Err(e) => {
                    init_warnings.push(format!("ISoundCore bind failed (fallback read-only): {e}"));
                    None
                }
            },
            Err(e) => {
                init_warnings.push(format!("CtxHdC64.dll load failed (fallback read-only): {e}"));
                None
            }
        };
        let caps = sound_core
            .as_ref()
            .map(SoundCoreClient::probe_capabilities)
            .unwrap_or_else(DeviceCapabilities::none);
        let event_sub = if let Some(sc) = &sound_core {
            match sc.subscribe_events(Arc::clone(&dirty)) {
                Ok(sub) => Some(sub),
                Err(e) => {
                    init_warnings.push(format!("IEventNotify unavailable (polling fallback): {e}"));
                    None
                }
            }
        } else {
            None
        };

        Ok(Self {
            _com: com,
            endpoint,
            event_sub,
            sound_core,
            caps,
            dirty,
            init_warnings,
        })
    }

    fn require_sc(&self) -> BackendResult<&SoundCoreClient> {
        self.sound_core.as_ref().ok_or(BackendError::NotSupported(
            "CtxHdC64.dll ISoundCore is not attached (check --probe output)",
        ))
    }

    fn detect_direct_mode(&self, sc: &SoundCoreClient) -> DirectModeState {
        if !self.caps.has_direct_mode {
            return DirectModeState::DspMode;
        }
        let ctx = sc.get_context().unwrap_or(CONTEXT_CURRENT);
        // On AE-7, `Processing Control` exposes `SpeakerConfig` (param 0), NOT params 7/8:
        //   0x90000000 = Direct Stereo (2ch up to 384 kHz)
        //   0x80000000 = DSP Mode (6ch 96 kHz)
        if let Ok(v) = sc.get_param_value(ctx, feature::PROCESSING_CONTROL, param_processing::SPEAKER_CONFIG) {
            return if v.as_u32() == param_processing::SPEAKER_CFG_DIRECT_STEREO {
                DirectModeState::DirectMode
            } else {
                DirectModeState::DspMode
            };
        }
        DirectModeState::DspMode
    }
}

impl Ae7Backend for WinAe7Backend {
    fn kind(&self) -> BackendKind {
        if self.sound_core.is_some() {
            BackendKind::WindowsSoundCore
        } else {
            BackendKind::WindowsCoreAudioOnly
        }
    }

    fn snapshot(&mut self) -> BackendResult<Ae7State> {
        let mix_format = self.endpoint.read_mix_format()?;
        let device_format = self.endpoint.read_device_format(&mix_format);
        let (volume_scalar, muted) = self.endpoint.read_volume_and_mute()?;
        let peak_level = self.endpoint.read_peak().unwrap_or(0.0);

        let mut state = Ae7State {
            endpoint_id: self.endpoint.id.clone(),
            endpoint_name: self.endpoint.friendly_name.clone(),
            card_model: self.endpoint.model,
            caps: self.caps,
            driver_version: None,
            sound_core_attached: self.sound_core.is_some(),
            is_default_render: self.endpoint.is_default_render,
            mix_format,
            device_format,
            volume_scalar,
            muted,
            peak_level,
            warnings: self.init_warnings.clone(),
            ..Ae7State::default()
        };

        if let Some(sc) = &self.sound_core {
            let ctx = sc.get_context().unwrap_or(CONTEXT_CURRENT);
            state.direct_mode = self.detect_direct_mode(sc);
            if self.caps.has_output_select
                && let Ok(v) = sc.get_param_value(ctx, feature::MALCOLM_DEVICE_CONTROL, param_malcolm::MULTIPLEX_OUTPUT)
            {
                // Verified on live AE-7 (`ae7-sc-probe-v2.txt` + user confirmation):
                // `EnumMultiOutputs` = [1, 0], default = 1 (Speakers), current = 0 (Headphones).
                state.output_mode = if v.as_u32() == 0 {
                    OutputMode::Headphones
                } else {
                    OutputMode::Speakers
                };
            }
            if self.caps.has_hp_gain
                && let Ok(v) = sc.get_param_value(ctx, feature::MALCOLM_DEVICE_CONTROL, param_malcolm::HEADPHONE_LOAD_SELECT)
                && let Some(gain) = HeadphoneGain::from_raw(v.as_u32())
            {
                state.headphone_gain = gain;
            }
            if self.caps.has_dac_filter
                && let Ok(v) = sc.get_param_value(ctx, feature::MALCOLM_DEVICE_CONTROL, param_malcolm::DAC_FILTER_TYPE_SELECT)
                && let Some(filter) = DacFilter::from_raw(v.as_u32())
            {
                state.dac_filter = filter;
            }
            if self.caps.has_any_sbx() || self.caps.has_scout {
                state.sbx = sc.read_sbx_settings();
            }
            if self.caps.has_eq {
                state.eq = sc.read_eq_state();
            }
            if self.caps.has_speaker_config {
                let (cur_mask, items) = sc.read_speaker_configs();
                state.speaker_config_mask = cur_mask;
                state.speaker_configs = items;
            }
            if self.caps.has_any_device_ctrl() {
                state.device_ctrl = sc.read_device_ctrl(&self.caps);
            }
            if self.caps.has_bass_mgmt {
                state.bass_mgmt = sc.read_bass_mgmt();
            }
            if self.caps.has_speaker_cal {
                state.speaker_cal = sc.read_speaker_cal();
            }
            if self.caps.has_dts_encoder || self.caps.has_ddl_encoder {
                state.encoders = sc.read_encoders(&self.caps);
            }
            if self.caps.has_direct_monitor {
                state.direct_monitor = sc.read_direct_monitor();
            }
            if self.caps.has_any_recording() {
                state.crystal_voice = sc.read_crystal_voice(&self.caps);
            }
        } else {
            // Infer Direct vs DSP heuristically from WASAPI mix format when read-only.
            state.direct_mode = if state.mix_format.channels == 2 && state.mix_format.sample_rate_hz >= 192_000 {
                DirectModeState::DirectMode
            } else {
                DirectModeState::DspMode
            };
        }

        Ok(state)
    }

    fn peak_level(&mut self) -> BackendResult<f32> {
        self.endpoint.read_peak()
    }

    fn set_volume(&mut self, scalar: f32) -> BackendResult<()> {
        if !(0.0..=1.0).contains(&scalar) {
            return Err(BackendError::InvalidArgument(format!(
                "volume {scalar} outside 0.0..=1.0"
            )));
        }
        self.endpoint.set_volume(scalar)
    }

    fn set_mute(&mut self, muted: bool) -> BackendResult<()> {
        self.endpoint.set_mute(muted)
    }

    fn set_direct_mode(&mut self, mode: DirectModeState) -> BackendResult<()> {
        if !self.caps.has_direct_mode {
            return Err(BackendError::NotSupported(
                "Direct Mode (SpeakerConfig 0x90000000) is not exposed by this card",
            ));
        }
        let sc = self.require_sc()?;
        // Verified on AE-7 `ae7-sc-probe.txt` + `05-diff-direct-on-vs-dsp-off.txt`:
        // `SpeakerConfig` (param 0) switches between 0x90000000 (Direct) and 0x80000000 (DSP).
        let target_cfg = match mode {
            DirectModeState::DirectMode => param_processing::SPEAKER_CFG_DIRECT_STEREO,
            DirectModeState::DspMode => param_processing::SPEAKER_CFG_DSP_MODE,
        };
        sc.set_param_u32_checked(
            feature::PROCESSING_CONTROL,
            param_processing::SPEAKER_CONFIG,
            target_cfg,
        )
    }

    fn set_output_mode(&mut self, output: OutputMode) -> BackendResult<()> {
        if !self.caps.has_output_select {
            return Err(BackendError::NotSupported(
                "Output selection (SelectOutput) is not exposed by this card",
            ));
        }
        let sc = self.require_sc()?;
        // Verified on live AE-7: 0 = Headphones, 1 = Speakers.
        let raw = match output {
            OutputMode::Headphones => 0,
            OutputMode::Speakers => 1,
        };
        sc.set_param_u32_checked(feature::MALCOLM_DEVICE_CONTROL, param_malcolm::MULTIPLEX_OUTPUT, raw)
    }

    fn set_headphone_gain(&mut self, gain: HeadphoneGain) -> BackendResult<()> {
        if !self.caps.has_hp_gain {
            return Err(BackendError::NotSupported(
                "Headphone gain (HPLoadSelect) is not exposed by this card",
            ));
        }
        let sc = self.require_sc()?;
        sc.set_param_u32_checked(
            feature::MALCOLM_DEVICE_CONTROL,
            param_malcolm::HEADPHONE_LOAD_SELECT,
            gain.raw(),
        )
    }

    fn set_dac_filter(&mut self, filter: DacFilter) -> BackendResult<()> {
        if !self.caps.has_dac_filter {
            return Err(BackendError::NotSupported(
                "DAC filter selection (DACFilterTypeSelect) is not exposed by this card",
            ));
        }
        let sc = self.require_sc()?;
        sc.set_param_u32_checked(
            feature::MALCOLM_DEVICE_CONTROL,
            param_malcolm::DAC_FILTER_TYPE_SELECT,
            filter.raw(),
        )
    }

    fn supported_qualities(&mut self) -> Vec<AudioQuality> {
        let Ok(mf) = self.endpoint.read_mix_format() else {
            return Vec::new();
        };
        self.endpoint
            .supported_audio_qualities(mf.channels, mf.channel_mask)
    }

    fn set_audio_quality(&mut self, quality: AudioQuality) -> BackendResult<()> {
        let mf = self.endpoint.read_mix_format()?;
        self.endpoint
            .set_audio_quality(quality, mf.channels, mf.channel_mask)
    }

    fn apply_sbx(&mut self, sbx: &SbxSettings) -> BackendResult<()> {
        if !self.caps.has_any_sbx() {
            return Err(BackendError::NotSupported("SBX effects are not exposed by this card"));
        }
        let sc = self.require_sc()?;
        if self.detect_direct_mode(sc).effects_locked() {
            return Err(BackendError::LockedInDirectMode("SBX"));
        }
        sc.apply_sbx_settings(sbx, &self.caps)
    }

    fn apply_sbx_delta(&mut self, prev: &SbxSettings, next: &SbxSettings) -> BackendResult<()> {
        if !self.caps.has_any_sbx() {
            return Err(BackendError::NotSupported("SBX effects are not exposed by this card"));
        }
        let sc = self.require_sc()?;
        if self.detect_direct_mode(sc).effects_locked() {
            return Err(BackendError::LockedInDirectMode("SBX"));
        }
        sc.apply_sbx_settings_delta(Some(prev), next, &self.caps)
    }

    fn set_sbx_master(&mut self, enabled: bool) -> BackendResult<()> {
        if !self.caps.has_sbx_master {
            return Err(BackendError::NotSupported("SBX Master is not exposed by this card"));
        }
        let sc = self.require_sc()?;
        if self.detect_direct_mode(sc).effects_locked() {
            return Err(BackendError::LockedInDirectMode("SBX Master"));
        }
        sc.set_sbx_master(enabled)
    }

    fn set_scout_mode(&mut self, enabled: bool) -> BackendResult<()> {
        if !self.caps.has_scout {
            return Err(BackendError::NotSupported("Scout Mode is not exposed by this card"));
        }
        let sc = self.require_sc()?;
        if self.detect_direct_mode(sc).effects_locked() {
            return Err(BackendError::LockedInDirectMode("Scout Mode"));
        }
        sc.set_scout_mode(enabled)
    }

    fn apply_eq(&mut self, eq: &EqState) -> BackendResult<()> {
        if !self.caps.has_eq {
            return Err(BackendError::NotSupported("10-band EQ is not exposed by this card"));
        }
        let sc = self.require_sc()?;
        if self.detect_direct_mode(sc).effects_locked() {
            return Err(BackendError::LockedInDirectMode("EQ"));
        }
        sc.apply_eq_state(eq)
    }

    fn set_speaker_config(&mut self, mask: u32) -> BackendResult<()> {
        if !self.caps.has_speaker_config {
            return Err(BackendError::NotSupported(
                "Speaker configuration is not exposed by this card",
            ));
        }
        let sc = self.require_sc()?;
        sc.set_param_u32_checked(
            feature::PROCESSING_CONTROL,
            param_processing::SPEAKER_CONFIG,
            mask,
        )
    }

    fn apply_device_ctrl(
        &mut self,
        prev: &DeviceControlState,
        next: &DeviceControlState,
    ) -> BackendResult<()> {
        if !self.caps.has_any_device_ctrl() {
            return Err(BackendError::NotSupported(
                "Device Control is not exposed by this card",
            ));
        }
        let sc = self.require_sc()?;
        sc.apply_device_ctrl_delta(prev, next, &self.caps)
    }

    fn apply_bass_mgmt(&mut self, next: &BassManagementState) -> BackendResult<()> {
        if !self.caps.has_bass_mgmt {
            return Err(BackendError::NotSupported(
                "Bass Management is not exposed by this card",
            ));
        }
        let sc = self.require_sc()?;
        if self.detect_direct_mode(sc).effects_locked() {
            return Err(BackendError::LockedInDirectMode("Bass Management"));
        }
        sc.apply_bass_mgmt(next)
    }

    fn apply_speaker_cal(&mut self, next: &SpeakerCalibratorState) -> BackendResult<()> {
        if !self.caps.has_speaker_cal {
            return Err(BackendError::NotSupported(
                "Speaker Calibrator is not exposed by this card",
            ));
        }
        let sc = self.require_sc()?;
        sc.apply_speaker_cal(next)
    }

    fn apply_encoders(
        &mut self,
        prev: &EncoderState,
        next: &EncoderState,
    ) -> BackendResult<()> {
        if !self.caps.has_dts_encoder && !self.caps.has_ddl_encoder {
            return Err(BackendError::NotSupported(
                "SPDIF encoders are not exposed by this card",
            ));
        }
        let sc = self.require_sc()?;
        sc.apply_encoders_delta(prev, next, &self.caps)
    }

    fn apply_direct_monitor(&mut self, next: &DirectMonitorState) -> BackendResult<()> {
        if !self.caps.has_direct_monitor {
            return Err(BackendError::NotSupported(
                "Direct Monitor is not exposed by this card",
            ));
        }
        let sc = self.require_sc()?;
        sc.apply_direct_monitor(next)
    }

    fn apply_crystal_voice(
        &mut self,
        prev: &CrystalVoiceState,
        next: &CrystalVoiceState,
    ) -> BackendResult<()> {
        if !self.caps.has_any_recording() {
            return Err(BackendError::NotSupported(
                "CrystalVoice DSP is not exposed by this card",
            ));
        }
        let sc = self.require_sc()?;
        sc.apply_crystal_voice_delta(prev, next, &self.caps)
    }

    fn take_dirty_flag(&self) -> bool {
        self.dirty.swap(false, Ordering::AcqRel)
    }

    fn probe_report(&mut self) -> BackendResult<ProbeReport> {
        let mut text = String::new();
        text.push_str("=== sbx-command-win Read-Only Hardware Probe ===\n");
        text.push_str(&format!("Backend: {}\n", self.kind().label()));
        text.push_str(&format!(
            "Model: {} ({})\n",
            self.endpoint.model.display_name(),
            if self.endpoint.model.is_verified() {
                "verified"
            } else {
                "experimental"
            }
        ));
        text.push_str(&format!("Capabilities: {:?}\n", self.caps));
        text.push_str(&format!("Endpoint ID: {}\n", self.endpoint.id));
        text.push_str(&format!("Endpoint Name: {}\n", self.endpoint.friendly_name));
        text.push_str(&format!("Adapter Name: {}\n", self.endpoint.adapter_name));
        text.push_str(&format!("Default Render: {}\n", self.endpoint.is_default_render));
        if let Ok(mf) = self.endpoint.read_mix_format() {
            text.push_str(&format!("MixFormat: {}\n", mf.display_compact()));
        }
        if let Ok((v, m)) = self.endpoint.read_volume_and_mute() {
            text.push_str(&format!("Volume: {:.0}% | Muted: {}\n", v * 100.0, m));
        }
        if !self.init_warnings.is_empty() {
            text.push_str("\nWarnings:\n");
            for w in &self.init_warnings {
                text.push_str(&format!("  - {w}\n"));
            }
        }
        text.push('\n');
        if let Some(sc) = &self.sound_core {
            text.push_str(&format!(
                "IEventNotify: {}\n\n",
                if self.event_sub.is_some() { "SUBSCRIBED" } else { "FALLBACK (polling)" }
            ));
            text.push_str(&sc.dump_parameter_tree());
        } else {
            text.push_str("ISoundCore: NOT ATTACHED\n");
        }
        Ok(ProbeReport {
            text,
            sound_core_bound: self.sound_core.is_some(),
            endpoint_id: Some(self.endpoint.id.clone()),
            endpoint_name: Some(self.endpoint.friendly_name.clone()),
        })
    }
}
