// SPDX-License-Identifier: MIT OR Apache-2.0

//! Exact `#[repr(C)]` COM ABI definitions for `C:\WINDOWS\System32\CtxHdC64.dll` (`CtHdaCtlLib`).
//!
//! Layout, sizes, alignments, vtable offsets, GUIDs, and enum constants verified directly
//! from the embedded TypeLib of driver `6.0.105.0065-1.05.0000`.

#![allow(non_camel_case_types, non_snake_case, dead_code)]

use core::ffi::c_void;
use std::mem::{offset_of, size_of};
use windows_core::{GUID, HRESULT, IUnknown_Vtbl};

use crate::keys::GuidBytes;

pub const fn to_win_guid(g: GuidBytes) -> GUID {
    GUID::from_values(g.data1, g.data2, g.data3, g.data4)
}

pub const CLSID_CT_HDA_MGR: GUID = to_win_guid(crate::keys::com::CLSID_CT_HDA_MGR);
pub const IID_ISOUND_CORE: GUID = to_win_guid(crate::keys::com::IID_ISOUND_CORE);
pub const IID_IEVENT_NOTIFY: GUID = to_win_guid(crate::keys::com::IID_IEVENT_NOTIFY);
pub const IID_ICALLBACK: GUID = to_win_guid(crate::keys::com::IID_ICALLBACK);

/// `_etHardwareInfoType`
pub const HARDWARE_INFO_ENDPOINT_ID: i32 = 0;
pub const HARDWARE_INFO_ADAPTER_ID: i32 = 1;

/// `_etContext`
pub const CONTEXT_CURRENT: i32 = 0;
pub const CONTEXT_STANDARD: i32 = 1;
pub const CONTEXT_ENTERTAINMENT: i32 = 2;
pub const CONTEXT_KARAOKE: i32 = 4;
pub const CONTEXT_THX2: i32 = 8;

/// `_etRestoreState`
pub const RESTORE_LAST_STATE: i32 = 0;
pub const RESTORE_DEFAULT: i32 = 1;
pub const RESTORE_INSTALLATION_DEFAULT: i32 = 2;
pub const RESTORE_ALL_DEFAULT: i32 = 3;

/// `_etParamType`
pub const PARAM_TYPE_FLOAT: i32 = 0;
pub const PARAM_TYPE_BOOL: i32 = 1;
pub const PARAM_TYPE_DWORD: i32 = 2;
pub const PARAM_TYPE_LONG_INT: i32 = 3;
pub const PARAM_TYPE_SELECT: i32 = 4;
pub const PARAM_TYPE_VAR_SIZE: i32 = 5;

/// `_etFeature` constants relevant to AE-7.
pub mod feature {
    pub const INVALID: u32 = 0;
    pub const MALCOLM_DEVICE_CONTROL: u32 = 0x0100_0001;
    pub const PROCESSING_CONTROL: u32 = 0x0100_0002;
    pub const HW_PROFILE_CONTROL: u32 = 0x0100_0003;
    pub const PRODUCT_INFO: u32 = 0x0100_0004;
    pub const DIRECT_MONITOR_CONTROL: u32 = 0x0100_0005;
    pub const SYSTEM_MIC_CONFIG: u32 = 0x0100_0006;
    pub const DEVICE_MIC_CONTROL: u32 = 0x0100_0007;
    pub const CMSS3D: u32 = 0x1000_0001;
    pub const DIALOG_PLUS: u32 = 0x1000_0002;
    pub const SMART_VOLUME: u32 = 0x1000_0004;
    pub const CRYSTALIZER: u32 = 0x1000_0008;
    pub const GRAPHIC_EQ: u32 = 0x1000_0010;
    pub const XBASS: u32 = 0x1000_0020;
    pub const BASS_MANAGEMENT: u32 = 0x1000_0040;
    pub const SPEAKER_ENHANCEMENT: u32 = 0x1000_0080;
    pub const SPEAKER_CALIBRATOR: u32 = 0x1000_0100;
    pub const SIMPLE_SURROUND: u32 = 0x1000_0200;
    pub const VIP_VOICE_FX: u32 = 0x2000_0001;
    pub const VIP_NR: u32 = 0x2000_0004;
    pub const VIP_AEC: u32 = 0x2000_0008;
    pub const VIP_MIC_SVM: u32 = 0x2000_0010;
    pub const VIP_MIC_EQ: u32 = 0x2000_0040;
    pub const DTS_INTERACTIVE: u32 = 0x5000_0002;
    pub const DDLIVE: u32 = 0x5000_0003;
    pub const EFX_MASTER_CONTROL: u32 = 0x6000_0001;
    pub const EFFECTS_PROFILE: u32 = 0x7000_0002;
    pub const SURROUND_TYPE: u32 = 0x8000_0001;
}

/// `_etParamMalcolmDeviceControl`
pub mod param_malcolm {
    pub const LINE_OUT_CONFIG: u32 = 0;
    pub const LINE_MIC1_CONFIG: u32 = 1;
    pub const LINE_MIC2_CONFIG: u32 = 2;
    pub const SPDIF_OUT_SOURCE_SELECT: u32 = 3;
    pub const HP_JACK_MUTE_SPEAKER: u32 = 6;
    pub const HP_JACK_OPTIMIZE_HP: u32 = 7;
    pub const JACK_INFO: u32 = 8;
    pub const JACK_STATUS: u32 = 9;
    pub const ENUM_MULTI_OUTPUTS: u32 = 14;
    pub const MULTIPLEX_OUTPUT: u32 = 15;
    pub const HEADPHONE_LOAD_SELECT: u32 = 16;
    pub const RETAIN_HEADPHONE_LOAD_SETTING: u32 = 17;
    pub const HEADPHONE_OUTPUT_SELECT: u32 = 19;
    pub const ROLLOFF_FILTER_SELECT: u32 = 20;
    pub const DAC_FILTER_TYPE_SELECT: u32 = 21;
    pub const ENUM_DAC_FILTER_TYPE_SELECT: u32 = 22;
    pub const INTERNAL_LED_CONTROL: u32 = 29;
}

/// `_etParamProcessingControl`
pub mod param_processing {
    pub const SPEAKER_CONFIG: u32 = 0;
    pub const PHYSICAL_SPEAKER_CONFIG: u32 = 1;
    pub const SIZE_SPEAKER_CONFIG: u32 = 2;
    pub const ENUM_SPEAKER_CONFIG: u32 = 3;
    pub const VIP_SOURCE_SELECT: u32 = 4;
    pub const MASTER_SAMPLE_RATE: u32 = 5;
    pub const ENUM_VIP_SOURCE: u32 = 6;
    pub const DIRECT_MODE: u32 = 7;
    pub const STEREO_DIRECT_MODE: u32 = 8;
    pub const SPDIF_OUT_PASSTHROUGH: u32 = 10;
    pub const SPEAKERS_OUTPUT_TARGET: u32 = 19;

    /// Verified AE-7 `SpeakerConfig` values from `05-diff-direct-on-vs-dsp-off.txt` and live probe.
    pub const SPEAKER_CFG_DSP_MODE: u32 = 0x8000_0000;
    pub const SPEAKER_CFG_DIRECT_STEREO: u32 = 0x9000_0000;
}

/// `_etParamDataType` constants for `GetParamValueEx` / `SetParamValueEx`.
pub mod param_data_type {
    pub const JACK_INFO: i32 = 5;
    pub const ENUM_SPEAKER_CONFIG_DATA: i32 = 7;
    pub const ENUM_DEVICE_CONFIG_DATA: i32 = 8;
    pub const ENUM_MULTIPLEX_INPUTS_DATA: i32 = 9;
    pub const ENUM_MULTIPLEX_OUTPUTS_DATA: i32 = 10;
}

/// `_etParamEfxMasterControl` (verified on AE-7 `ae7-sc-probe-v2.txt`).
pub mod param_master {
    pub const THX_MASTER_ON_OFF: u32 = 2;
    pub const VIP_MASTER_ON_OFF: u32 = 5;
    pub const SCOUT_MODE_ON_OFF: u32 = 6;
}

/// `_etParamCMSS3D` (`CMSS3D Surround` = `0x1000_0001`).
pub mod param_surround {
    pub const ENABLE: u32 = 0;
    pub const LEVEL: u32 = 1;
}

/// `_etParamCrystalizer` (`0x1000_0008`).
pub mod param_crystalizer {
    pub const ENABLE: u32 = 0;
    pub const LEVEL: u32 = 1;
}

/// `_etParamXBass` (`0x1000_0020`).
pub mod param_xbass {
    pub const ENABLE: u32 = 0;
    pub const STRENGTH: u32 = 1;
    pub const FREQ_HZ: u32 = 2;
}

/// `_etParamSmartVolume` (`0x1000_0004`).
pub mod param_smart_vol {
    pub const ENABLE: u32 = 0;
    pub const STRENGTH: u32 = 1;
    pub const MODE: u32 = 2;
}

/// `_etParamDialogPlus` (`0x1000_0002`).
pub mod param_dialog_plus {
    pub const ENABLE: u32 = 0;
    pub const STRENGTH: u32 = 1;
}

/// `_etParamGraphicEQ` (`0x1000_0010`).
pub mod param_eq {
    pub const ENABLE: u32 = 0;
    pub const PREAMP_GAIN: u32 = 1;
    pub const BAND0_GAIN: u32 = 2;
    pub const ACTIVE_PRESET: u32 = 258;
}

/// `Direct Monitor Control` (`0x0100_0005`).
pub mod param_direct_monitor {
    pub const LINE_IN1: u32 = 0;
    pub const MIC1: u32 = 1;
    pub const FP_MIC1: u32 = 2;
    pub const FP_AUX1: u32 = 3;
    pub const LINE_IN2: u32 = 4;
    pub const MIC2: u32 = 5;
}

/// `Bass Management` (`0x1000_0040`).
pub mod param_bass_mgmt {
    pub const ENABLE: u32 = 0;
    pub const CROSSOVER_HZ: u32 = 1;
    pub const SMALL_FRONT: u32 = 2;
    pub const SMALL_CENTER: u32 = 3;
    pub const SMALL_REAR: u32 = 4;
    pub const SMALL_SIDE: u32 = 5;
    pub const SUBWOOFER_BOOST: u32 = 6;
}

/// `Speaker Calibrator` (`0x1000_0100`).
pub mod param_speaker_cal {
    pub const CENTER_EQ_ENABLE: u32 = 0;
    pub const LEVEL_BASE: u32 = 1;  // 1..=8 (FL, FR, FC, LFE, RL, RR, SL, SR)
    pub const INVERT_BASE: u32 = 9; // 9..=16
    pub const DELAY_BASE: u32 = 17; // 17..=24 (0.0..=0.015 s)
}

/// `VIP VoiceFx` (`0x2000_0001`).
pub mod param_voice_fx {
    pub const ENABLE: u32 = 0;
    pub const FORMANT1_HZ: u32 = 1;
    pub const FORMANT2_HZ: u32 = 2;
    pub const FORMANT3_HZ: u32 = 3;
    pub const PITCH_MOD: u32 = 4;
    pub const ENVELOPE_MOD: u32 = 5;
    pub const PITCH_VAR: u32 = 6;
    pub const QUIVER_DEPTH: u32 = 7;
    pub const CONTOUR_DEPTH: u32 = 8;
}

/// `VIP Noise Reduction` (`0x2000_0004`).
pub mod param_vip_nr {
    pub const ENABLE: u32 = 0;
    pub const STRENGTH: u32 = 1;
}

/// `VIP AEC` (`0x2000_0008`).
pub mod param_vip_aec {
    pub const ENABLE: u32 = 0;
    pub const DELAY_MS: u32 = 1;
    pub const AUTO_DELAY: u32 = 2;
}

/// `VIP Mic Smart Volume` (`0x2000_0010`).
pub mod param_vip_mic_svm {
    pub const ENABLE: u32 = 0;
    pub const STRENGTH: u32 = 1;
}

/// `VIP Mic EQ` (`0x2000_0040`).
pub mod param_vip_mic_eq {
    pub const ENABLE: u32 = 0;
    pub const BAND0_LEVEL: u32 = 2; // 2..=9 (-12..=12 dB)
}

/// `DTSInteractive Encoder` (`0x5000_0002`).
pub mod param_dts {
    pub const ENABLE: u32 = 0;
    pub const NEO_PC_ENABLE: u32 = 1;
    pub const NEO_PC_MODE: u32 = 2;
    pub const NEO_PC_LEVEL: u32 = 3;
}

/// `DDLive Encoder` (`0x5000_0003`).
pub mod param_ddl {
    pub const ENABLE: u32 = 0;
}

/// `_etEventMask`
pub mod event_mask {
    pub const CONTEXT_CHANGE: u32 = 0x01;
    pub const PARAM_CHANGE: u32 = 0x02;
    pub const CONFIG_CHANGE: u32 = 0x04;
    pub const EXTERNAL: u32 = 0x10;
    pub const FEATURE_REQUERY: u32 = 0x20;
    pub const DEVICE_RESET: u32 = 0x40;
}

/// `_stHardwareInfo` (524 bytes, align 4).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StHardwareInfo {
    pub info_type: i32,
    pub endpoint_id: [u16; 260],
}

impl Default for StHardwareInfo {
    fn default() -> Self {
        Self {
            info_type: HARDWARE_INFO_ENDPOINT_ID,
            endpoint_id: [0u16; 260],
        }
    }
}

/// `_stContextInfo` (36 bytes, align 4).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StContextInfo {
    pub context_id: i32,
    pub sz_description: [u8; 32],
}

impl Default for StContextInfo {
    fn default() -> Self {
        Self {
            context_id: 0,
            sz_description: [0u8; 32],
        }
    }
}

/// `_stFeatureInfo` (52 bytes, align 4).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StFeatureInfo {
    pub feature_id: u32,
    pub sz_description: [u8; 32],
    pub sz_version: [u8; 16],
}

impl Default for StFeatureInfo {
    fn default() -> Self {
        Self {
            feature_id: 0,
            sz_description: [0u8; 32],
            sz_version: [0u8; 16],
        }
    }
}

/// `_stParam` (12 bytes, align 4).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct StParam {
    pub param_id: u32,
    pub feature_id: u32,
    pub context_id: i32,
}

/// `_utParamValue` (4 bytes, align 4).
#[repr(C)]
#[derive(Clone, Copy)]
pub union UtParamValue {
    pub float_val: f32,
    pub bool_val: i32,
    pub dword_val: u32,
    pub long_val: i32,
}

impl Default for UtParamValue {
    fn default() -> Self {
        Self { dword_val: 0 }
    }
}

/// `_stParamValue` (8 bytes, align 4).
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct StParamValue {
    pub param_type: i32,
    pub param_val: UtParamValue,
}

impl StParamValue {
    pub const fn from_bool(v: bool) -> Self {
        Self {
            param_type: PARAM_TYPE_BOOL,
            param_val: UtParamValue {
                bool_val: if v { 1 } else { 0 },
            },
        }
    }

    pub const fn from_dword(v: u32) -> Self {
        Self {
            param_type: PARAM_TYPE_DWORD,
            param_val: UtParamValue { dword_val: v },
        }
    }

    pub const fn from_select(v: u32) -> Self {
        Self {
            param_type: PARAM_TYPE_SELECT,
            param_val: UtParamValue { dword_val: v },
        }
    }

    pub const fn from_long(v: i32) -> Self {
        Self {
            param_type: PARAM_TYPE_LONG_INT,
            param_val: UtParamValue { long_val: v },
        }
    }

    pub const fn from_float(v: f32) -> Self {
        Self {
            param_type: PARAM_TYPE_FLOAT,
            param_val: UtParamValue { float_val: v },
        }
    }

    /// Build a value preserving the target parameter's reported `_etParamType`.
    pub const fn from_u32_with_type(param_type: i32, v: u32) -> Self {
        Self {
            param_type,
            param_val: UtParamValue { dword_val: v },
        }
    }

    pub fn as_u32(self) -> u32 {
        unsafe { self.param_val.dword_val }
    }

    pub fn as_i32(self) -> i32 {
        unsafe { self.param_val.long_val }
    }

    pub fn as_bool(self) -> bool {
        unsafe { self.param_val.bool_val != 0 }
    }

    pub fn as_f32(self) -> f32 {
        unsafe { self.param_val.float_val }
    }

    pub fn display_value(self) -> String {
        match self.param_type {
            PARAM_TYPE_FLOAT => format!("float({})", self.as_f32()),
            PARAM_TYPE_BOOL => format!("bool({})", self.as_bool()),
            PARAM_TYPE_DWORD => format!("dword(0x{:X}={})", self.as_u32(), self.as_u32()),
            PARAM_TYPE_LONG_INT => format!("i32({})", self.as_i32()),
            PARAM_TYPE_SELECT => format!("select({})", self.as_u32()),
            PARAM_TYPE_VAR_SIZE => format!("varsize(0x{:X})", self.as_u32()),
            other => format!("type{}({})", other, self.as_u32()),
        }
    }
}

/// `_stParamInfo` (88 bytes, align 4).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StParamInfo {
    pub param_id: StParam,
    pub param_type: i32,
    pub param_data_size: u32,
    pub min_val: StParamValue,
    pub max_val: StParamValue,
    pub step_size: StParamValue,
    pub default_val: StParamValue,
    pub param_attrib: u32,
    pub sz_description: [u8; 32],
}

impl Default for StParamInfo {
    fn default() -> Self {
        unsafe { core::mem::zeroed() }
    }
}

/// `_stParamData` (664 bytes, align 4).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StParamData {
    pub param_data: [u8; 660],
    pub param_data_type: i32,
}

impl Default for StParamData {
    fn default() -> Self {
        Self {
            param_data: [0u8; 660],
            param_data_type: 0,
        }
    }
}

/// `_PARAM_DATA` (16 bytes, align 8).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ParamDataPtr {
    pub param_size: u32,
    pub param_data: *mut StParamData,
}

/// `_stCallbackParam` (8 bytes, align 4).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct StCallbackParam {
    pub feature_id: u32,
    pub param_id: u32,
}

/// `_stEventInfo` (12 bytes, align 4).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct StEventInfo {
    pub event: u32,
    pub callback_param: StCallbackParam,
}

/// `ISoundCore` vtable (`0x000..0x0A0` on x86-64).
#[repr(C)]
pub struct ISoundCore_Vtbl {
    pub base__: IUnknown_Vtbl,
    pub BindHardware: unsafe extern "system" fn(*mut c_void, *const StHardwareInfo) -> HRESULT,
    pub EnumContexts: unsafe extern "system" fn(*mut c_void, u32, *mut StContextInfo) -> HRESULT,
    pub GetContextInfo: unsafe extern "system" fn(*mut c_void, i32, *mut StContextInfo) -> HRESULT,
    pub GetContext: unsafe extern "system" fn(*mut c_void, *mut i32) -> HRESULT,
    pub SetContext: unsafe extern "system" fn(*mut c_void, i32, i32) -> HRESULT,
    pub EnumFeatures: unsafe extern "system" fn(*mut c_void, i32, u32, *mut StFeatureInfo) -> HRESULT,
    pub GetFeatureInfo: unsafe extern "system" fn(*mut c_void, i32, u32, *mut StFeatureInfo) -> HRESULT,
    pub EnumParams: unsafe extern "system" fn(*mut c_void, i32, u32, u32, *mut StParamInfo) -> HRESULT,
    pub GetParamInfo: unsafe extern "system" fn(*mut c_void, StParam, *mut StParamInfo) -> HRESULT,
    pub GetParamValue: unsafe extern "system" fn(*mut c_void, StParam, *mut StParamValue) -> HRESULT,
    pub SetParamValue: unsafe extern "system" fn(*mut c_void, StParam, StParamValue) -> HRESULT,
    pub GetParamValueEx: unsafe extern "system" fn(*mut c_void, StParam, *mut u32, *mut StParamData) -> HRESULT,
    pub SetParamValueEx: unsafe extern "system" fn(*mut c_void, StParam, u32, *const StParamData) -> HRESULT,
    pub ValidateParamValue: unsafe extern "system" fn(*mut c_void, StParam, StParamValue) -> HRESULT,
    pub ValidateParamValueEx: unsafe extern "system" fn(*mut c_void, StParam, u32, *const StParamData) -> HRESULT,
    pub GetParamValueEx_unsafe: unsafe extern "system" fn(*mut c_void, StParam, *mut ParamDataPtr) -> HRESULT,
    pub SetParamValueEx_unsafe: unsafe extern "system" fn(*mut c_void, StParam, *mut ParamDataPtr) -> HRESULT,
    pub ValidateParamValueEx_unsafe: unsafe extern "system" fn(*mut c_void, StParam, *mut ParamDataPtr) -> HRESULT,
}

/// `IEventNotify` vtable (`0x000..0x020` on x86-64).
#[repr(C)]
pub struct IEventNotify_Vtbl {
    pub base__: IUnknown_Vtbl,
    pub RegisterEventCallback: unsafe extern "system" fn(*mut c_void, u32, *mut c_void) -> HRESULT,
    pub UnregisterEventCallback: unsafe extern "system" fn(*mut c_void) -> HRESULT,
}

/// `ICallback` vtable (`0x000..0x018` on x86-64).
#[repr(C)]
pub struct ICallback_Vtbl {
    pub base__: IUnknown_Vtbl,
    pub EventCallback: unsafe extern "system" fn(*mut c_void, StEventInfo) -> HRESULT,
}

pub fn cstr_buf_to_string(buf: &[u8]) -> String {
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    String::from_utf8_lossy(&buf[..end]).trim().to_string()
}

// Compile-time ABI checks directly matching `ae7-typelib-out.txt`.
const _: () = {
    assert!(size_of::<StHardwareInfo>() == 524);
    assert!(size_of::<StContextInfo>() == 36);
    assert!(size_of::<StFeatureInfo>() == 52);
    assert!(size_of::<StParam>() == 12);
    assert!(size_of::<StParamValue>() == 8);
    assert!(size_of::<StParamInfo>() == 88);
    assert!(offset_of!(StParamInfo, param_type) == 0x00C);
    assert!(offset_of!(StParamInfo, min_val) == 0x014);
    assert!(offset_of!(StParamInfo, max_val) == 0x01C);
    assert!(offset_of!(StParamInfo, step_size) == 0x024);
    assert!(offset_of!(StParamInfo, default_val) == 0x02C);
    assert!(offset_of!(StParamInfo, param_attrib) == 0x034);
    assert!(offset_of!(StParamInfo, sz_description) == 0x038);
    assert!(size_of::<StParamData>() == 664);
    assert!(offset_of!(StParamData, param_data_type) == 0x294);
    assert!(size_of::<StEventInfo>() == 12);
    assert!(size_of::<StCallbackParam>() == 8);
    assert!(offset_of!(ISoundCore_Vtbl, BindHardware) == 0x018);
    assert!(offset_of!(ISoundCore_Vtbl, SetParamValue) == 0x068);
    assert!(offset_of!(ISoundCore_Vtbl, ValidateParamValueEx_unsafe) == 0x0A0);
    #[cfg(target_pointer_width = "64")]
    {
        assert!(size_of::<ParamDataPtr>() == 16);
        assert!(offset_of!(ParamDataPtr, param_data) == 8);
    }
};
