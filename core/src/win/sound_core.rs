// SPDX-License-Identifier: MIT OR Apache-2.0

//! Direct in-process loader and safe wrapper for `CtxHdC64.dll` (`ISoundCore`).

use core::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering, fence};
use std::sync::{Arc, OnceLock};

use windows::Win32::Foundation::{E_NOINTERFACE, E_POINTER, HMODULE, HWND, S_OK};
use windows::Win32::Security::Cryptography::{CERT_NAME_SIMPLE_DISPLAY_TYPE, CertGetNameStringW};
use windows::Win32::Security::WinTrust::{
    WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_DATA_0, WINTRUST_FILE_INFO,
    WTD_CACHE_ONLY_URL_RETRIEVAL, WTD_CHOICE_FILE, WTD_REVOKE_NONE, WTD_STATEACTION_CLOSE,
    WTD_STATEACTION_VERIFY, WTD_UI_NONE, WTHelperGetProvCertFromChain,
    WTHelperGetProvSignerFromChain, WTHelperProvDataFromStateData, WinVerifyTrust,
};
use windows::Win32::System::Com::IClassFactory;
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows_core::{GUID, HRESULT, IUnknown, IUnknown_Vtbl, Interface, PCSTR, PCWSTR};

use crate::backend::{BackendError, BackendResult};
use crate::keys::com::CTX_HDC64_DRIVERSTORE_GLOB_HINT;
use crate::model::{
    BassManagementState, CrystalVoiceState, DeviceCapabilities, DeviceControlState,
    DirectMonitorState, EncoderState, EqState, SbxSettings, SpeakerCalibratorState,
    SpeakerConfigOption,
};
use crate::win::sound_core_abi::{
    CLSID_CT_HDA_MGR, CONTEXT_CURRENT, HARDWARE_INFO_ENDPOINT_ID, ICallback_Vtbl,
    IEventNotify_Vtbl, IID_ICALLBACK, IID_IEVENT_NOTIFY, IID_ISOUND_CORE, ISoundCore_Vtbl,
    PARAM_TYPE_VAR_SIZE, StContextInfo, StEventInfo, StFeatureInfo, StHardwareInfo, StParam,
    StParamData, StParamInfo, StParamValue, cstr_buf_to_string, event_mask, feature,
    param_bass_mgmt, param_crystalizer, param_data_type, param_ddl, param_dialog_plus,
    param_direct_monitor, param_dts, param_eq, param_malcolm, param_master, param_processing,
    param_smart_vol, param_speaker_cal, param_surround, param_vip_aec, param_vip_mic_eq,
    param_vip_mic_svm, param_vip_nr, param_voice_fx, param_xbass,
};

type DllGetClassObjectFn =
    unsafe extern "system" fn(rclsid: *const GUID, riid: *const GUID, ppv: *mut *mut c_void) -> HRESULT;

/// Cache the loaded `CtxHdC64.dll` module for the process lifetime to avoid unloading
/// while Creative helper threads may still be draining.
static LOADED_MODULE: OnceLock<Result<(usize, PathBuf), BackendError>> = OnceLock::new();

fn to_wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn finite_clamp(v: f32, lo: f32, hi: f32, default: f32) -> f32 {
    if v.is_finite() { v.clamp(lo, hi) } else { default }
}

fn system32_dir() -> Option<PathBuf> {
    let mut buf = [0u16; 260];
    let len = unsafe { GetSystemDirectoryW(Some(&mut buf)) } as usize;
    if len == 0 || len >= buf.len() {
        return None;
    }
    Some(PathBuf::from(String::from_utf16_lossy(&buf[..len])))
}

fn is_regular_non_symlink(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .is_ok_and(|m| m.file_type().is_file() && !m.file_type().is_symlink())
}

fn locate_ctx_hdc64() -> Option<PathBuf> {
    let sys32 = system32_dir()?;
    let sys = sys32.join("CtxHdC64.dll");
    if is_regular_non_symlink(&sys) {
        return Some(sys);
    }
    let repo = sys32.join("DriverStore").join("FileRepository");
    let entries = std::fs::read_dir(repo).ok()?;
    let mut candidates = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if name.starts_with(CTX_HDC64_DRIVERSTORE_GLOB_HINT) {
            let candidate = entry.path().join("AMD64").join("CtxHdC64.dll");
            if is_regular_non_symlink(&candidate) {
                candidates.push((name, candidate));
            }
        }
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    candidates.into_iter().next().map(|(_, p)| p)
}

fn verify_authenticode_signature(path: &Path) -> BackendResult<()> {
    let wide = to_wide_z(&path.to_string_lossy());
    let mut file_info = WINTRUST_FILE_INFO {
        cbStruct: core::mem::size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: PCWSTR(wide.as_ptr()),
        ..Default::default()
    };
    let mut data = WINTRUST_DATA {
        cbStruct: core::mem::size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 {
            pFile: &mut file_info,
        },
        dwStateAction: WTD_STATEACTION_VERIFY,
        dwProvFlags: WTD_CACHE_ONLY_URL_RETRIEVAL,
        ..Default::default()
    };
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    let status = unsafe {
        WinVerifyTrust(
            HWND::default(),
            &mut action,
            &mut data as *mut _ as *mut c_void,
        )
    };
    let publisher_ok = if status == 0 {
        unsafe { signer_is_creative_or_whql(data.hWVTStateData) }
    } else {
        None
    };
    data.dwStateAction = WTD_STATEACTION_CLOSE;
    unsafe {
        let _ = WinVerifyTrust(
            HWND::default(),
            &mut action,
            &mut data as *mut _ as *mut c_void,
        );
    }
    if status != 0 {
        return Err(BackendError::ComFailure {
            context: "WinVerifyTrust(CtxHdC64.dll)",
            hresult: status,
            detail: format!("Refusing to load unsigned or untrusted DLL: {}", path.display()),
        });
    }
    match publisher_ok {
        Some(true) => Ok(()),
        _ => Err(BackendError::ComFailure {
            context: "WinVerifyTrust(CtxHdC64.dll publisher)",
            hresult: -2146762485, // TRUST_E_EXPLICIT_DISTRUST
            detail: format!("Unexpected DLL signer on {}", path.display()),
        }),
    }
}

unsafe fn signer_is_creative_or_whql(state_data: windows::Win32::Foundation::HANDLE) -> Option<bool> {
    let prov = unsafe { WTHelperProvDataFromStateData(state_data) };
    if prov.is_null() {
        return None;
    }
    let signer = unsafe { WTHelperGetProvSignerFromChain(prov, 0, false, 0) };
    if signer.is_null() {
        return None;
    }
    let cert = unsafe { WTHelperGetProvCertFromChain(signer, 0) };
    if cert.is_null() {
        return None;
    }
    let ctx = unsafe { (*cert).pCert };
    if ctx.is_null() {
        return None;
    }
    let mut buf = [0u16; 256];
    let len = unsafe {
        CertGetNameStringW(ctx, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, None, Some(&mut buf))
    };
    if len <= 1 {
        return None;
    }
    let subject = String::from_utf16_lossy(&buf[..(len as usize - 1).min(buf.len())])
        .to_ascii_lowercase();
    Some(
        subject.contains("creative technology")
            || subject.contains("microsoft windows hardware compatibility"),
    )
}

fn ensure_module_loaded() -> BackendResult<(HMODULE, PathBuf)> {
    let res = LOADED_MODULE.get_or_init(|| {
        let path = locate_ctx_hdc64().ok_or_else(|| {
            BackendError::DeviceNotFound("CtxHdC64.dll not found in System32 or DriverStore".to_string())
        })?;
        verify_authenticode_signature(&path)?;
        let wide = to_wide_z(&path.to_string_lossy());
        let flags = LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32;
        let hmod = unsafe { LoadLibraryExW(PCWSTR(wide.as_ptr()), None, flags) }
            .map_err(|e| BackendError::ComFailure {
                context: "LoadLibraryExW(CtxHdC64.dll)",
                hresult: e.code().0,
                detail: e.message(),
            })?;
        Ok((hmod.0 as usize, path))
    });
    res.as_ref()
        .map(|(raw, path)| (HMODULE(*raw as *mut c_void), path.clone()))
        .map_err(Clone::clone)
}

/// Safe RAII wrapper around an `ISoundCore` COM pointer bound to an AE-7 endpoint.
pub struct SoundCoreClient {
    raw: *mut c_void,
    dll_path: PathBuf,
    bound_endpoint_id: Option<String>,
}

impl SoundCoreClient {
    /// Load `CtxHdC64.dll` directly via `DllGetClassObject` and instantiate `CtHdaMgr` (`ISoundCore`).
    pub fn create() -> BackendResult<Self> {
        let (hmod, dll_path) = ensure_module_loaded()?;
        let proc_name = c"DllGetClassObject";
        let proc = unsafe { GetProcAddress(hmod, PCSTR(proc_name.as_ptr() as *const u8)) }
            .ok_or_else(|| BackendError::ComFailure {
                context: "GetProcAddress(DllGetClassObject)",
                hresult: -2147467259, // E_FAIL
                detail: "Export DllGetClassObject missing from CtxHdC64.dll".to_string(),
            })?;
        let get_class_object: DllGetClassObjectFn = unsafe { core::mem::transmute(proc) };

        let mut factory_raw: *mut c_void = core::ptr::null_mut();
        let hr = unsafe { get_class_object(&CLSID_CT_HDA_MGR, &IClassFactory::IID, &mut factory_raw) };
        if hr.is_err() || factory_raw.is_null() {
            return Err(BackendError::ComFailure {
                context: "DllGetClassObject(CLSID_CtHdaMgr)",
                hresult: hr.0,
                detail: hr.message(),
            });
        }
        let factory: IClassFactory = unsafe { IClassFactory::from_raw(factory_raw) };

        let mut sc_raw: *mut c_void = core::ptr::null_mut();
        let hr_create = unsafe {
            let vtbl = factory.vtable();
            (vtbl.CreateInstance)(
                factory.as_raw(),
                core::ptr::null_mut(),
                &IID_ISOUND_CORE,
                &mut sc_raw,
            )
        };
        if hr_create.is_err() || sc_raw.is_null() {
            return Err(BackendError::ComFailure {
                context: "IClassFactory::CreateInstance(ISoundCore)",
                hresult: hr_create.0,
                detail: hr_create.message(),
            });
        }

        Ok(Self {
            raw: sc_raw,
            dll_path,
            bound_endpoint_id: None,
        })
    }

    pub fn dll_path(&self) -> &Path {
        &self.dll_path
    }

    pub fn bound_endpoint_id(&self) -> Option<&str> {
        self.bound_endpoint_id.as_deref()
    }

    #[inline]
    unsafe fn vtbl(&self) -> &ISoundCore_Vtbl {
        let vtbl_ptr = unsafe { *(self.raw as *const *const ISoundCore_Vtbl) };
        unsafe { &*vtbl_ptr }
    }

    /// Bind this `ISoundCore` instance to a specific MMDevice endpoint ID.
    pub fn bind_endpoint(&mut self, endpoint_id: &str) -> BackendResult<()> {
        let mut info = StHardwareInfo::default();
        info.info_type = HARDWARE_INFO_ENDPOINT_ID;
        let utf16: Vec<u16> = endpoint_id.encode_utf16().collect();
        let len = utf16.len().min(info.endpoint_id.len() - 1);
        info.endpoint_id[..len].copy_from_slice(&utf16[..len]);
        info.endpoint_id[len] = 0;

        let hr = unsafe { (self.vtbl().BindHardware)(self.raw, &info) };
        if hr.is_err() {
            return Err(BackendError::ComFailure {
                context: "ISoundCore::BindHardware",
                hresult: hr.0,
                detail: format!("{endpoint_id}: {}", hr.message()),
            });
        }
        self.bound_endpoint_id = Some(endpoint_id.to_string());
        Ok(())
    }

    pub fn get_context(&self) -> BackendResult<i32> {
        let mut ctx = 0i32;
        let hr = unsafe { (self.vtbl().GetContext)(self.raw, &mut ctx) };
        if hr.is_err() {
            return Err(BackendError::ComFailure {
                context: "ISoundCore::GetContext",
                hresult: hr.0,
                detail: hr.message(),
            });
        }
        Ok(ctx)
    }

    pub fn enum_contexts(&self) -> Vec<(i32, String)> {
        let mut out = Vec::new();
        for idx in 0..32u32 {
            let mut info = StContextInfo::default();
            let hr = unsafe { (self.vtbl().EnumContexts)(self.raw, idx, &mut info) };
            if hr.is_err() {
                break;
            }
            out.push((info.context_id, cstr_buf_to_string(&info.sz_description)));
        }
        out
    }

    pub fn enum_features(&self, context_id: i32) -> Vec<(u32, String, String)> {
        let mut out = Vec::new();
        for idx in 0..128u32 {
            let mut info = StFeatureInfo::default();
            let hr = unsafe { (self.vtbl().EnumFeatures)(self.raw, context_id, idx, &mut info) };
            if hr.is_err() {
                break;
            }
            out.push((
                info.feature_id,
                cstr_buf_to_string(&info.sz_description),
                cstr_buf_to_string(&info.sz_version),
            ));
        }
        out
    }

    pub fn enum_params(&self, context_id: i32, feature_id: u32) -> Vec<StParamInfo> {
        let mut out = Vec::new();
        for idx in 0..256u32 {
            let mut info = StParamInfo::default();
            let hr = unsafe { (self.vtbl().EnumParams)(self.raw, context_id, idx, feature_id, &mut info) };
            if hr.is_err() {
                break;
            }
            out.push(info);
        }
        out
    }

    pub fn get_param_info(&self, context_id: i32, feature_id: u32, param_id: u32) -> BackendResult<StParamInfo> {
        let key = StParam {
            param_id,
            feature_id,
            context_id,
        };
        let mut info = StParamInfo::default();
        let hr = unsafe { (self.vtbl().GetParamInfo)(self.raw, key, &mut info) };
        if hr.is_err() {
            return Err(BackendError::ComFailure {
                context: "ISoundCore::GetParamInfo",
                hresult: hr.0,
                detail: format!("feat=0x{feature_id:08X} param={param_id}: {}", hr.message()),
            });
        }
        Ok(info)
    }

    pub fn get_param_value(&self, context_id: i32, feature_id: u32, param_id: u32) -> BackendResult<StParamValue> {
        let key = StParam {
            param_id,
            feature_id,
            context_id,
        };
        let mut val = StParamValue::default();
        let hr = unsafe { (self.vtbl().GetParamValue)(self.raw, key, &mut val) };
        if hr.is_err() {
            return Err(BackendError::ComFailure {
                context: "ISoundCore::GetParamValue",
                hresult: hr.0,
                detail: format!("feat=0x{feature_id:08X} param={param_id}: {}", hr.message()),
            });
        }
        Ok(val)
    }

    pub fn validate_param_value(
        &self,
        context_id: i32,
        feature_id: u32,
        param_id: u32,
        val: StParamValue,
    ) -> BackendResult<()> {
        let key = StParam {
            param_id,
            feature_id,
            context_id,
        };
        let hr = unsafe { (self.vtbl().ValidateParamValue)(self.raw, key, val) };
        if hr.is_err() {
            return Err(BackendError::ComFailure {
                context: "ISoundCore::ValidateParamValue",
                hresult: hr.0,
                detail: format!("feat=0x{feature_id:08X} param={param_id}: {}", hr.message()),
            });
        }
        Ok(())
    }

    /// Write a parameter in a known context using the exact `_etParamType` from `GetParamInfo`.
    pub fn set_param_u32_in_ctx(
        &self,
        ctx: i32,
        feature_id: u32,
        param_id: u32,
        raw: u32,
    ) -> BackendResult<()> {
        let info = self.get_param_info(ctx, feature_id, param_id)?;
        let val = StParamValue::from_u32_with_type(info.param_type, raw);
        self.validate_param_value(ctx, feature_id, param_id, val)?;
        let key = StParam {
            param_id,
            feature_id,
            context_id: ctx,
        };
        let hr = unsafe { (self.vtbl().SetParamValue)(self.raw, key, val) };
        if hr.is_err() {
            return Err(BackendError::ComFailure {
                context: "ISoundCore::SetParamValue",
                hresult: hr.0,
                detail: format!(
                    "feat=0x{feature_id:08X} param={param_id} val={}: {}",
                    val.display_value(),
                    hr.message()
                ),
            });
        }
        Ok(())
    }

    /// Write a parameter using the exact `_etParamType` reported by the driver (via `GetParamInfo`).
    pub fn set_param_u32_checked(&self, feature_id: u32, param_id: u32, raw: u32) -> BackendResult<()> {
        let ctx = self.get_context().unwrap_or(CONTEXT_CURRENT);
        self.set_param_u32_in_ctx(ctx, feature_id, param_id, raw)
    }

    pub fn set_param_bool_in_ctx(
        &self,
        ctx: i32,
        feature_id: u32,
        param_id: u32,
        enabled: bool,
    ) -> BackendResult<()> {
        self.set_param_u32_in_ctx(ctx, feature_id, param_id, u32::from(enabled))
    }

    pub fn set_param_bool_checked(&self, feature_id: u32, param_id: u32, enabled: bool) -> BackendResult<()> {
        self.set_param_u32_checked(feature_id, param_id, u32::from(enabled))
    }

    pub fn set_param_float_in_ctx(
        &self,
        ctx: i32,
        feature_id: u32,
        param_id: u32,
        value: f32,
    ) -> BackendResult<()> {
        if !value.is_finite() {
            return Err(BackendError::InvalidArgument(format!(
                "non-finite float value for feat=0x{feature_id:08X} param={param_id}"
            )));
        }
        let info = self.get_param_info(ctx, feature_id, param_id)?;
        let min_v = info.min_val.as_f32();
        let max_v = info.max_val.as_f32();
        let clamped = if min_v.is_finite() && max_v.is_finite() && max_v >= min_v {
            value.clamp(min_v, max_v)
        } else {
            return Err(BackendError::InvalidArgument(format!(
                "driver reported invalid float range for feat=0x{feature_id:08X} param={param_id}"
            )));
        };
        let val = StParamValue::from_float(clamped);
        self.validate_param_value(ctx, feature_id, param_id, val)?;
        let key = StParam {
            param_id,
            feature_id,
            context_id: ctx,
        };
        let hr = unsafe { (self.vtbl().SetParamValue)(self.raw, key, val) };
        if hr.is_err() {
            return Err(BackendError::ComFailure {
                context: "ISoundCore::SetParamValue(float)",
                hresult: hr.0,
                detail: format!(
                    "feat=0x{feature_id:08X} param={param_id} val={clamped}: {}",
                    hr.message()
                ),
            });
        }
        Ok(())
    }

    pub fn set_param_float_checked(&self, feature_id: u32, param_id: u32, value: f32) -> BackendResult<()> {
        let ctx = self.get_context().unwrap_or(CONTEXT_CURRENT);
        self.set_param_float_in_ctx(ctx, feature_id, param_id, value)
    }

    /// Register `IEventNotify` callback to receive live AE-7 change notifications.
    pub fn subscribe_events(&self, dirty: Arc<AtomicBool>) -> BackendResult<EventSubscription> {
        EventSubscription::register(self.raw, unsafe { self.vtbl() }, dirty)
    }

    /// Read current SBX + Scout state from `ISoundCore`.
    pub fn read_sbx_settings(&self) -> SbxSettings {
        let ctx = self.get_context().unwrap_or(CONTEXT_CURRENT);
        let mut sbx = SbxSettings::default();
        if let Ok(v) = self.get_param_value(ctx, feature::EFX_MASTER_CONTROL, param_master::THX_MASTER_ON_OFF) {
            sbx.master_enabled = v.as_bool();
        }
        if let Ok(v) = self.get_param_value(ctx, feature::EFX_MASTER_CONTROL, param_master::SCOUT_MODE_ON_OFF) {
            sbx.scout_enabled = v.as_bool();
        }
        if let Ok(v) = self.get_param_value(ctx, feature::CMSS3D, param_surround::ENABLE) {
            sbx.surround_enabled = v.as_bool();
        }
        if let Ok(v) = self.get_param_value(ctx, feature::CMSS3D, param_surround::LEVEL) {
            sbx.surround_level = finite_clamp(v.as_f32(), 0.0, 1.0, sbx.surround_level);
        }
        if let Ok(v) = self.get_param_value(ctx, feature::CRYSTALIZER, param_crystalizer::ENABLE) {
            sbx.crystalizer_enabled = v.as_bool();
        }
        if let Ok(v) = self.get_param_value(ctx, feature::CRYSTALIZER, param_crystalizer::LEVEL) {
            sbx.crystalizer_level = finite_clamp(v.as_f32(), 0.0, 1.0, sbx.crystalizer_level);
        }
        if let Ok(v) = self.get_param_value(ctx, feature::XBASS, param_xbass::ENABLE) {
            sbx.bass_enabled = v.as_bool();
        }
        if let Ok(v) = self.get_param_value(ctx, feature::XBASS, param_xbass::STRENGTH) {
            sbx.bass_level = finite_clamp(v.as_f32(), 0.0, 1.0, sbx.bass_level);
        }
        if let Ok(v) = self.get_param_value(ctx, feature::XBASS, param_xbass::FREQ_HZ) {
            sbx.bass_xover_hz = finite_clamp(v.as_f32(), 10.0, 1000.0, sbx.bass_xover_hz);
        }
        if let Ok(v) = self.get_param_value(ctx, feature::SMART_VOLUME, param_smart_vol::ENABLE) {
            sbx.svm_enabled = v.as_bool();
        }
        if let Ok(v) = self.get_param_value(ctx, feature::SMART_VOLUME, param_smart_vol::STRENGTH) {
            sbx.svm_level = finite_clamp(v.as_f32(), 0.0, 1.0, sbx.svm_level);
        }
        if let Ok(v) = self.get_param_value(ctx, feature::SMART_VOLUME, param_smart_vol::MODE) {
            sbx.svm_mode = v.as_u32().min(2);
        }
        if let Ok(v) = self.get_param_value(ctx, feature::DIALOG_PLUS, param_dialog_plus::ENABLE) {
            sbx.dialog_plus_enabled = v.as_bool();
        }
        if let Ok(v) = self.get_param_value(ctx, feature::DIALOG_PLUS, param_dialog_plus::STRENGTH) {
            sbx.dialog_plus_level = finite_clamp(v.as_f32(), 0.0, 1.0, sbx.dialog_plus_level);
        }
        sbx
    }

    /// Dynamically probe which `ISoundCore` features/parameters exist on the bound card.
    pub fn probe_capabilities(&self) -> DeviceCapabilities {
        use std::collections::HashSet;

        let ctx = self.get_context().unwrap_or(CONTEXT_CURRENT);
        let features: HashSet<u32> = self.enum_features(ctx).into_iter().map(|(id, _, _)| id).collect();
        let param_ids = |fid: u32| -> HashSet<u32> {
            if !features.contains(&fid) {
                return HashSet::new();
            }
            self.enum_params(ctx, fid)
                .into_iter()
                .map(|p| p.param_id.param_id)
                .collect()
        };

        let proc_params = param_ids(feature::PROCESSING_CONTROL);
        let dev_params = param_ids(feature::MALCOLM_DEVICE_CONTROL);
        let master_params = param_ids(feature::EFX_MASTER_CONTROL);
        let surround_params = param_ids(feature::CMSS3D);
        let cryst_params = param_ids(feature::CRYSTALIZER);
        let bass_params = param_ids(feature::XBASS);
        let svm_params = param_ids(feature::SMART_VOLUME);
        let dialog_params = param_ids(feature::DIALOG_PLUS);
        let eq_params = param_ids(feature::GRAPHIC_EQ);
        let bass_mgmt_params = param_ids(feature::BASS_MANAGEMENT);
        let cal_params = param_ids(feature::SPEAKER_CALIBRATOR);
        let dts_params = param_ids(feature::DTS_INTERACTIVE);
        let ddl_params = param_ids(feature::DDLIVE);
        let dm_params = param_ids(feature::DIRECT_MONITOR_CONTROL);
        let nr_params = param_ids(feature::VIP_NR);
        let aec_params = param_ids(feature::VIP_AEC);
        let mic_svm_params = param_ids(feature::VIP_MIC_SVM);
        let vfx_params = param_ids(feature::VIP_VOICE_FX);
        let mic_eq_params = param_ids(feature::VIP_MIC_EQ);

        let spk_cfgs = if proc_params.contains(&param_processing::SPEAKER_CONFIG) {
            self.enum_u32_items(
                ctx,
                feature::PROCESSING_CONTROL,
                param_processing::ENUM_SPEAKER_CONFIG,
                param_data_type::ENUM_SPEAKER_CONFIG_DATA,
            )
        } else {
            Vec::new()
        };
        let has_direct_mode = spk_cfgs
            .iter()
            .any(|&(_, mask)| mask == param_processing::SPEAKER_CFG_DIRECT_STEREO);
        let has_speaker_config = !spk_cfgs.is_empty();

        DeviceCapabilities {
            has_direct_mode,
            has_speaker_config,
            has_output_select: dev_params.contains(&param_malcolm::MULTIPLEX_OUTPUT),
            has_hp_gain: dev_params.contains(&param_malcolm::HEADPHONE_LOAD_SELECT),
            has_dac_filter: dev_params.contains(&param_malcolm::DAC_FILTER_TYPE_SELECT),
            has_led_control: dev_params.contains(&param_malcolm::INTERNAL_LED_CONTROL),
            has_hp_jack_mute: dev_params.contains(&param_malcolm::HP_JACK_MUTE_SPEAKER),
            has_hp_jack_optimize: dev_params.contains(&param_malcolm::HP_JACK_OPTIMIZE_HP),
            has_retain_hp_load: dev_params.contains(&param_malcolm::RETAIN_HEADPHONE_LOAD_SETTING),
            has_spdif_out_source: dev_params.contains(&param_malcolm::SPDIF_OUT_SOURCE_SELECT),
            has_line_configs: dev_params.contains(&param_malcolm::LINE_OUT_CONFIG),
            has_jack_status: dev_params.contains(&param_malcolm::JACK_STATUS),
            has_sbx_master: master_params.contains(&param_master::THX_MASTER_ON_OFF),
            has_scout: master_params.contains(&param_master::SCOUT_MODE_ON_OFF),
            has_surround: surround_params.contains(&param_surround::ENABLE),
            has_crystalizer: cryst_params.contains(&param_crystalizer::ENABLE),
            has_bass: bass_params.contains(&param_xbass::ENABLE),
            has_svm: svm_params.contains(&param_smart_vol::ENABLE),
            has_dialog_plus: dialog_params.contains(&param_dialog_plus::ENABLE),
            has_eq: eq_params.contains(&param_eq::ENABLE)
                && eq_params.contains(&param_eq::BAND0_GAIN),
            has_bass_mgmt: bass_mgmt_params.contains(&param_bass_mgmt::ENABLE),
            has_speaker_cal: cal_params.contains(&param_speaker_cal::LEVEL_BASE),
            has_dts_encoder: dts_params.contains(&param_dts::ENABLE),
            has_ddl_encoder: ddl_params.contains(&param_ddl::ENABLE),
            has_direct_monitor: dm_params.contains(&param_direct_monitor::LINE_IN1)
                || dm_params.contains(&param_direct_monitor::MIC1),
            has_vip_master: master_params.contains(&param_master::VIP_MASTER_ON_OFF),
            has_vip_nr: nr_params.contains(&param_vip_nr::ENABLE),
            has_vip_aec: aec_params.contains(&param_vip_aec::ENABLE),
            has_vip_mic_svm: mic_svm_params.contains(&param_vip_mic_svm::ENABLE),
            has_vip_voice_fx: vfx_params.contains(&param_voice_fx::ENABLE),
            has_vip_mic_eq: mic_eq_params.contains(&param_vip_mic_eq::ENABLE)
                && mic_eq_params.contains(&param_vip_mic_eq::BAND0_LEVEL),
        }
    }

    pub fn read_speaker_configs(&self) -> (u32, Vec<SpeakerConfigOption>) {
        let ctx = self.get_context().unwrap_or(CONTEXT_CURRENT);
        let current = self
            .get_param_value(ctx, feature::PROCESSING_CONTROL, param_processing::SPEAKER_CONFIG)
            .map(StParamValue::as_u32)
            .unwrap_or(0);
        let items = self
            .enum_u32_items(
                ctx,
                feature::PROCESSING_CONTROL,
                param_processing::ENUM_SPEAKER_CONFIG,
                param_data_type::ENUM_SPEAKER_CONFIG_DATA,
            )
            .into_iter()
            .map(|(_, mask)| SpeakerConfigOption {
                mask,
                label: SpeakerConfigOption::label_for_mask(mask),
            })
            .collect();
        (current, items)
    }

    pub fn read_device_ctrl(&self, caps: &DeviceCapabilities) -> DeviceControlState {
        let ctx = self.get_context().unwrap_or(CONTEXT_CURRENT);
        let mut st = DeviceControlState::default();
        if caps.has_led_control
            && let Ok(v) = self.get_param_value(ctx, feature::MALCOLM_DEVICE_CONTROL, param_malcolm::INTERNAL_LED_CONTROL)
        {
            st.led_enabled = v.as_bool();
        }
        if caps.has_hp_jack_mute
            && let Ok(v) = self.get_param_value(ctx, feature::MALCOLM_DEVICE_CONTROL, param_malcolm::HP_JACK_MUTE_SPEAKER)
        {
            st.hp_jack_mute_speaker = v.as_bool();
        }
        if caps.has_hp_jack_optimize
            && let Ok(v) = self.get_param_value(ctx, feature::MALCOLM_DEVICE_CONTROL, param_malcolm::HP_JACK_OPTIMIZE_HP)
        {
            st.hp_jack_optimize_hp = v.as_bool();
        }
        if caps.has_retain_hp_load
            && let Ok(v) = self.get_param_value(ctx, feature::MALCOLM_DEVICE_CONTROL, param_malcolm::RETAIN_HEADPHONE_LOAD_SETTING)
        {
            st.retain_hp_load = v.as_bool();
        }
        if caps.has_spdif_out_source
            && let Ok(v) = self.get_param_value(ctx, feature::MALCOLM_DEVICE_CONTROL, param_malcolm::SPDIF_OUT_SOURCE_SELECT)
        {
            st.spdif_out_source = v.as_u32();
        }
        if caps.has_line_configs {
            if let Ok(v) = self.get_param_value(ctx, feature::MALCOLM_DEVICE_CONTROL, param_malcolm::LINE_OUT_CONFIG) {
                st.line_out_config = v.as_u32();
            }
            if let Ok(v) = self.get_param_value(ctx, feature::MALCOLM_DEVICE_CONTROL, param_malcolm::LINE_MIC1_CONFIG) {
                st.line_mic1_config = v.as_u32();
            }
            if let Ok(v) = self.get_param_value(ctx, feature::MALCOLM_DEVICE_CONTROL, param_malcolm::LINE_MIC2_CONFIG) {
                st.line_mic2_config = v.as_u32();
            }
        }
        if caps.has_jack_status
            && let Ok(v) = self.get_param_value(ctx, feature::MALCOLM_DEVICE_CONTROL, param_malcolm::JACK_STATUS)
        {
            st.jack_status = v.as_u32();
        }
        st
    }

    pub fn apply_device_ctrl_delta(
        &self,
        prev: &DeviceControlState,
        next: &DeviceControlState,
        caps: &DeviceCapabilities,
    ) -> BackendResult<()> {
        let ctx = self.get_context().unwrap_or(CONTEXT_CURRENT);
        if caps.has_led_control && prev.led_enabled != next.led_enabled {
            self.set_param_bool_in_ctx(ctx, feature::MALCOLM_DEVICE_CONTROL, param_malcolm::INTERNAL_LED_CONTROL, next.led_enabled)?;
        }
        if caps.has_hp_jack_mute && prev.hp_jack_mute_speaker != next.hp_jack_mute_speaker {
            self.set_param_bool_in_ctx(ctx, feature::MALCOLM_DEVICE_CONTROL, param_malcolm::HP_JACK_MUTE_SPEAKER, next.hp_jack_mute_speaker)?;
        }
        if caps.has_hp_jack_optimize && prev.hp_jack_optimize_hp != next.hp_jack_optimize_hp {
            self.set_param_bool_in_ctx(ctx, feature::MALCOLM_DEVICE_CONTROL, param_malcolm::HP_JACK_OPTIMIZE_HP, next.hp_jack_optimize_hp)?;
        }
        if caps.has_retain_hp_load && prev.retain_hp_load != next.retain_hp_load {
            self.set_param_bool_in_ctx(ctx, feature::MALCOLM_DEVICE_CONTROL, param_malcolm::RETAIN_HEADPHONE_LOAD_SETTING, next.retain_hp_load)?;
        }
        if caps.has_spdif_out_source && prev.spdif_out_source != next.spdif_out_source {
            self.set_param_u32_in_ctx(ctx, feature::MALCOLM_DEVICE_CONTROL, param_malcolm::SPDIF_OUT_SOURCE_SELECT, next.spdif_out_source.min(1))?;
        }
        if caps.has_line_configs {
            if prev.line_out_config != next.line_out_config {
                self.set_param_u32_in_ctx(ctx, feature::MALCOLM_DEVICE_CONTROL, param_malcolm::LINE_OUT_CONFIG, next.line_out_config.min(2))?;
            }
            if prev.line_mic1_config != next.line_mic1_config {
                self.set_param_u32_in_ctx(ctx, feature::MALCOLM_DEVICE_CONTROL, param_malcolm::LINE_MIC1_CONFIG, next.line_mic1_config.min(1))?;
            }
            if prev.line_mic2_config != next.line_mic2_config {
                self.set_param_u32_in_ctx(ctx, feature::MALCOLM_DEVICE_CONTROL, param_malcolm::LINE_MIC2_CONFIG, next.line_mic2_config.min(1))?;
            }
        }
        Ok(())
    }

    pub fn read_bass_mgmt(&self) -> BassManagementState {
        let ctx = self.get_context().unwrap_or(CONTEXT_CURRENT);
        let mut st = BassManagementState::default();
        if let Ok(v) = self.get_param_value(ctx, feature::BASS_MANAGEMENT, param_bass_mgmt::ENABLE) {
            st.enabled = v.as_bool();
        }
        if let Ok(v) = self.get_param_value(ctx, feature::BASS_MANAGEMENT, param_bass_mgmt::CROSSOVER_HZ) {
            st.crossover_hz = finite_clamp(v.as_f32(), 10.0, 1000.0, 80.0);
        }
        if let Ok(v) = self.get_param_value(ctx, feature::BASS_MANAGEMENT, param_bass_mgmt::SMALL_FRONT) {
            st.small_front = v.as_bool();
        }
        if let Ok(v) = self.get_param_value(ctx, feature::BASS_MANAGEMENT, param_bass_mgmt::SMALL_CENTER) {
            st.small_center = v.as_bool();
        }
        if let Ok(v) = self.get_param_value(ctx, feature::BASS_MANAGEMENT, param_bass_mgmt::SMALL_REAR) {
            st.small_rear = v.as_bool();
        }
        if let Ok(v) = self.get_param_value(ctx, feature::BASS_MANAGEMENT, param_bass_mgmt::SMALL_SIDE) {
            st.small_side = v.as_bool();
        }
        if let Ok(v) = self.get_param_value(ctx, feature::BASS_MANAGEMENT, param_bass_mgmt::SUBWOOFER_BOOST) {
            st.subwoofer_boost = v.as_bool();
        }
        st
    }

    pub fn apply_bass_mgmt(&self, next: &BassManagementState) -> BackendResult<()> {
        let ctx = self.get_context().unwrap_or(CONTEXT_CURRENT);
        self.set_param_bool_in_ctx(ctx, feature::BASS_MANAGEMENT, param_bass_mgmt::ENABLE, next.enabled)?;
        self.set_param_float_in_ctx(ctx, feature::BASS_MANAGEMENT, param_bass_mgmt::CROSSOVER_HZ, next.crossover_hz)?;
        self.set_param_bool_in_ctx(ctx, feature::BASS_MANAGEMENT, param_bass_mgmt::SMALL_FRONT, next.small_front)?;
        self.set_param_bool_in_ctx(ctx, feature::BASS_MANAGEMENT, param_bass_mgmt::SMALL_CENTER, next.small_center)?;
        self.set_param_bool_in_ctx(ctx, feature::BASS_MANAGEMENT, param_bass_mgmt::SMALL_REAR, next.small_rear)?;
        self.set_param_bool_in_ctx(ctx, feature::BASS_MANAGEMENT, param_bass_mgmt::SMALL_SIDE, next.small_side)?;
        self.set_param_bool_in_ctx(ctx, feature::BASS_MANAGEMENT, param_bass_mgmt::SUBWOOFER_BOOST, next.subwoofer_boost)?;
        Ok(())
    }

    pub fn read_speaker_cal(&self) -> SpeakerCalibratorState {
        let ctx = self.get_context().unwrap_or(CONTEXT_CURRENT);
        let mut st = SpeakerCalibratorState::default();
        if let Ok(v) = self.get_param_value(ctx, feature::SPEAKER_CALIBRATOR, param_speaker_cal::CENTER_EQ_ENABLE) {
            st.center_eq_enabled = v.as_bool();
        }
        for i in 0..8u32 {
            if let Ok(v) = self.get_param_value(ctx, feature::SPEAKER_CALIBRATOR, param_speaker_cal::LEVEL_BASE + i) {
                st.channels[i as usize].level_db = finite_clamp(v.as_f32(), -20.0, 20.0, 0.0);
            }
            if let Ok(v) = self.get_param_value(ctx, feature::SPEAKER_CALIBRATOR, param_speaker_cal::INVERT_BASE + i) {
                st.channels[i as usize].invert = v.as_bool();
            }
            if let Ok(v) = self.get_param_value(ctx, feature::SPEAKER_CALIBRATOR, param_speaker_cal::DELAY_BASE + i) {
                st.channels[i as usize].delay_ms = finite_clamp(v.as_f32() * 1000.0, 0.0, 15.0, 0.0);
            }
        }
        st
    }

    pub fn apply_speaker_cal(&self, next: &SpeakerCalibratorState) -> BackendResult<()> {
        let ctx = self.get_context().unwrap_or(CONTEXT_CURRENT);
        self.set_param_bool_in_ctx(ctx, feature::SPEAKER_CALIBRATOR, param_speaker_cal::CENTER_EQ_ENABLE, next.center_eq_enabled)?;
        for (i, ch) in next.channels.iter().enumerate() {
            let idx = i as u32;
            self.set_param_float_in_ctx(ctx, feature::SPEAKER_CALIBRATOR, param_speaker_cal::LEVEL_BASE + idx, ch.level_db.clamp(-20.0, 20.0))?;
            self.set_param_bool_in_ctx(ctx, feature::SPEAKER_CALIBRATOR, param_speaker_cal::INVERT_BASE + idx, ch.invert)?;
            let delay_sec = ch.delay_ms.clamp(0.0, 15.0) / 1000.0;
            self.set_param_float_in_ctx(ctx, feature::SPEAKER_CALIBRATOR, param_speaker_cal::DELAY_BASE + idx, delay_sec)?;
        }
        Ok(())
    }

    pub fn read_encoders(&self, caps: &DeviceCapabilities) -> EncoderState {
        let ctx = self.get_context().unwrap_or(CONTEXT_CURRENT);
        let mut st = EncoderState::default();
        if caps.has_dts_encoder {
            if let Ok(v) = self.get_param_value(ctx, feature::DTS_INTERACTIVE, param_dts::ENABLE) {
                st.dts_enabled = v.as_bool();
            }
            if let Ok(v) = self.get_param_value(ctx, feature::DTS_INTERACTIVE, param_dts::NEO_PC_ENABLE) {
                st.dts_neo_pc_enabled = v.as_bool();
            }
            if let Ok(v) = self.get_param_value(ctx, feature::DTS_INTERACTIVE, param_dts::NEO_PC_MODE) {
                st.dts_neo_pc_mode = v.as_u32().min(1);
            }
            if let Ok(v) = self.get_param_value(ctx, feature::DTS_INTERACTIVE, param_dts::NEO_PC_LEVEL) {
                st.dts_neo_pc_level_db = finite_clamp(v.as_f32(), -63.0, 0.0, 0.0);
            }
        }
        if caps.has_ddl_encoder
            && let Ok(v) = self.get_param_value(ctx, feature::DDLIVE, param_ddl::ENABLE)
        {
            st.ddl_enabled = v.as_bool();
        }
        st
    }

    pub fn apply_encoders_delta(
        &self,
        prev: &EncoderState,
        next: &EncoderState,
        caps: &DeviceCapabilities,
    ) -> BackendResult<()> {
        let ctx = self.get_context().unwrap_or(CONTEXT_CURRENT);
        if caps.has_dts_encoder {
            if prev.dts_enabled != next.dts_enabled {
                self.set_param_bool_in_ctx(ctx, feature::DTS_INTERACTIVE, param_dts::ENABLE, next.dts_enabled)?;
            }
            if prev.dts_neo_pc_enabled != next.dts_neo_pc_enabled {
                self.set_param_bool_in_ctx(ctx, feature::DTS_INTERACTIVE, param_dts::NEO_PC_ENABLE, next.dts_neo_pc_enabled)?;
            }
            if prev.dts_neo_pc_mode != next.dts_neo_pc_mode {
                self.set_param_u32_in_ctx(ctx, feature::DTS_INTERACTIVE, param_dts::NEO_PC_MODE, next.dts_neo_pc_mode.min(1))?;
            }
            if (prev.dts_neo_pc_level_db - next.dts_neo_pc_level_db).abs() > 1e-4 {
                self.set_param_float_in_ctx(ctx, feature::DTS_INTERACTIVE, param_dts::NEO_PC_LEVEL, next.dts_neo_pc_level_db.clamp(-63.0, 0.0))?;
            }
        }
        if caps.has_ddl_encoder && prev.ddl_enabled != next.ddl_enabled {
            self.set_param_bool_in_ctx(ctx, feature::DDLIVE, param_ddl::ENABLE, next.ddl_enabled)?;
        }
        Ok(())
    }

    pub fn read_direct_monitor(&self) -> DirectMonitorState {
        let ctx = self.get_context().unwrap_or(CONTEXT_CURRENT);
        let read_b = |pid: u32| {
            self.get_param_value(ctx, feature::DIRECT_MONITOR_CONTROL, pid)
                .map(|v| v.as_u32() != 0)
                .unwrap_or(false)
        };
        DirectMonitorState {
            line_in1: read_b(param_direct_monitor::LINE_IN1),
            mic1: read_b(param_direct_monitor::MIC1),
            fp_mic1: read_b(param_direct_monitor::FP_MIC1),
            fp_aux1: read_b(param_direct_monitor::FP_AUX1),
            line_in2: read_b(param_direct_monitor::LINE_IN2),
            mic2: read_b(param_direct_monitor::MIC2),
        }
    }

    pub fn apply_direct_monitor(&self, next: &DirectMonitorState) -> BackendResult<()> {
        let ctx = self.get_context().unwrap_or(CONTEXT_CURRENT);
        self.set_param_u32_in_ctx(ctx, feature::DIRECT_MONITOR_CONTROL, param_direct_monitor::LINE_IN1, u32::from(next.line_in1))?;
        self.set_param_u32_in_ctx(ctx, feature::DIRECT_MONITOR_CONTROL, param_direct_monitor::MIC1, u32::from(next.mic1))?;
        self.set_param_u32_in_ctx(ctx, feature::DIRECT_MONITOR_CONTROL, param_direct_monitor::FP_MIC1, u32::from(next.fp_mic1))?;
        self.set_param_u32_in_ctx(ctx, feature::DIRECT_MONITOR_CONTROL, param_direct_monitor::FP_AUX1, u32::from(next.fp_aux1))?;
        self.set_param_u32_in_ctx(ctx, feature::DIRECT_MONITOR_CONTROL, param_direct_monitor::LINE_IN2, u32::from(next.line_in2))?;
        self.set_param_u32_in_ctx(ctx, feature::DIRECT_MONITOR_CONTROL, param_direct_monitor::MIC2, u32::from(next.mic2))?;
        Ok(())
    }

    pub fn read_crystal_voice(&self, caps: &DeviceCapabilities) -> CrystalVoiceState {
        let ctx = self.get_context().unwrap_or(CONTEXT_CURRENT);
        let mut st = CrystalVoiceState::default();
        if caps.has_vip_master
            && let Ok(v) = self.get_param_value(ctx, feature::EFX_MASTER_CONTROL, param_master::VIP_MASTER_ON_OFF)
        {
            st.master_enabled = v.as_bool();
        }
        if caps.has_vip_nr {
            if let Ok(v) = self.get_param_value(ctx, feature::VIP_NR, param_vip_nr::ENABLE) {
                st.nr_enabled = v.as_bool();
            }
            if let Ok(v) = self.get_param_value(ctx, feature::VIP_NR, param_vip_nr::STRENGTH) {
                st.nr_strength = finite_clamp(v.as_f32(), 0.0, 1.0, 0.5);
            }
        }
        if caps.has_vip_aec {
            if let Ok(v) = self.get_param_value(ctx, feature::VIP_AEC, param_vip_aec::ENABLE) {
                st.aec_enabled = v.as_bool();
            }
            if let Ok(v) = self.get_param_value(ctx, feature::VIP_AEC, param_vip_aec::DELAY_MS) {
                st.aec_delay_ms = finite_clamp(v.as_f32(), 0.0, 11.66, 0.73);
            }
            if let Ok(v) = self.get_param_value(ctx, feature::VIP_AEC, param_vip_aec::AUTO_DELAY) {
                st.aec_auto_delay = v.as_bool();
            }
        }
        if caps.has_vip_mic_svm {
            if let Ok(v) = self.get_param_value(ctx, feature::VIP_MIC_SVM, param_vip_mic_svm::ENABLE) {
                st.mic_svm_enabled = v.as_bool();
            }
            if let Ok(v) = self.get_param_value(ctx, feature::VIP_MIC_SVM, param_vip_mic_svm::STRENGTH) {
                st.mic_svm_strength = finite_clamp(v.as_f32(), 0.0, 1.0, 0.74);
            }
        }
        if caps.has_vip_voice_fx {
            if let Ok(v) = self.get_param_value(ctx, feature::VIP_VOICE_FX, param_voice_fx::ENABLE) {
                st.voice_fx_enabled = v.as_bool();
            }
            if let Ok(v) = self.get_param_value(ctx, feature::VIP_VOICE_FX, param_voice_fx::FORMANT1_HZ) {
                st.formant1_hz = finite_clamp(v.as_f32(), 200.0, 800.0, 400.0);
            }
            if let Ok(v) = self.get_param_value(ctx, feature::VIP_VOICE_FX, param_voice_fx::FORMANT2_HZ) {
                st.formant2_hz = finite_clamp(v.as_f32(), 800.0, 1800.0, 1400.0);
            }
            if let Ok(v) = self.get_param_value(ctx, feature::VIP_VOICE_FX, param_voice_fx::FORMANT3_HZ) {
                st.formant3_hz = finite_clamp(v.as_f32(), 1600.0, 2750.0, 2000.0);
            }
            if let Ok(v) = self.get_param_value(ctx, feature::VIP_VOICE_FX, param_voice_fx::PITCH_MOD) {
                st.pitch_mod = finite_clamp(v.as_f32(), 0.25, 4.0, 1.0);
            }
            if let Ok(v) = self.get_param_value(ctx, feature::VIP_VOICE_FX, param_voice_fx::ENVELOPE_MOD) {
                st.envelope_mod = finite_clamp(v.as_f32(), 0.4, 2.0, 1.0);
            }
            if let Ok(v) = self.get_param_value(ctx, feature::VIP_VOICE_FX, param_voice_fx::PITCH_VAR) {
                st.pitch_var = finite_clamp(v.as_f32(), -1.0, 5.0, 1.0);
            }
            if let Ok(v) = self.get_param_value(ctx, feature::VIP_VOICE_FX, param_voice_fx::QUIVER_DEPTH) {
                st.quiver_depth = finite_clamp(v.as_f32(), 0.0, 0.2, 0.0);
            }
            if let Ok(v) = self.get_param_value(ctx, feature::VIP_VOICE_FX, param_voice_fx::CONTOUR_DEPTH) {
                st.contour_depth = finite_clamp(v.as_f32(), 0.0, 0.4, 0.0);
            }
        }
        if caps.has_vip_mic_eq {
            if let Ok(v) = self.get_param_value(ctx, feature::VIP_MIC_EQ, param_vip_mic_eq::ENABLE) {
                st.mic_eq_enabled = v.as_bool();
            }
            for (i, slot) in st.mic_eq_bands_db.iter_mut().enumerate() {
                if let Ok(v) = self.get_param_value(ctx, feature::VIP_MIC_EQ, param_vip_mic_eq::BAND0_LEVEL + i as u32) {
                    *slot = finite_clamp(v.as_f32(), -12.0, 12.0, 0.0);
                }
            }
        }
        st
    }

    pub fn apply_crystal_voice_delta(
        &self,
        prev: &CrystalVoiceState,
        next: &CrystalVoiceState,
        caps: &DeviceCapabilities,
    ) -> BackendResult<()> {
        let ctx = self.get_context().unwrap_or(CONTEXT_CURRENT);
        let f_ch = |a: f32, b: f32| (a - b).abs() > 1e-4;
        if caps.has_vip_nr {
            if prev.nr_enabled != next.nr_enabled {
                self.set_param_bool_in_ctx(ctx, feature::VIP_NR, param_vip_nr::ENABLE, next.nr_enabled)?;
            }
            if f_ch(prev.nr_strength, next.nr_strength) {
                self.set_param_float_in_ctx(ctx, feature::VIP_NR, param_vip_nr::STRENGTH, next.nr_strength)?;
            }
        }
        if caps.has_vip_aec {
            if prev.aec_enabled != next.aec_enabled {
                self.set_param_bool_in_ctx(ctx, feature::VIP_AEC, param_vip_aec::ENABLE, next.aec_enabled)?;
            }
            if f_ch(prev.aec_delay_ms, next.aec_delay_ms) {
                self.set_param_float_in_ctx(ctx, feature::VIP_AEC, param_vip_aec::DELAY_MS, next.aec_delay_ms)?;
            }
            if prev.aec_auto_delay != next.aec_auto_delay {
                self.set_param_bool_in_ctx(ctx, feature::VIP_AEC, param_vip_aec::AUTO_DELAY, next.aec_auto_delay)?;
            }
        }
        if caps.has_vip_mic_svm {
            if prev.mic_svm_enabled != next.mic_svm_enabled {
                self.set_param_bool_in_ctx(ctx, feature::VIP_MIC_SVM, param_vip_mic_svm::ENABLE, next.mic_svm_enabled)?;
            }
            if f_ch(prev.mic_svm_strength, next.mic_svm_strength) {
                self.set_param_float_in_ctx(ctx, feature::VIP_MIC_SVM, param_vip_mic_svm::STRENGTH, next.mic_svm_strength)?;
            }
        }
        if caps.has_vip_voice_fx {
            if prev.voice_fx_enabled != next.voice_fx_enabled {
                self.set_param_bool_in_ctx(ctx, feature::VIP_VOICE_FX, param_voice_fx::ENABLE, next.voice_fx_enabled)?;
            }
            if f_ch(prev.formant1_hz, next.formant1_hz) {
                self.set_param_float_in_ctx(ctx, feature::VIP_VOICE_FX, param_voice_fx::FORMANT1_HZ, next.formant1_hz)?;
            }
            if f_ch(prev.formant2_hz, next.formant2_hz) {
                self.set_param_float_in_ctx(ctx, feature::VIP_VOICE_FX, param_voice_fx::FORMANT2_HZ, next.formant2_hz)?;
            }
            if f_ch(prev.formant3_hz, next.formant3_hz) {
                self.set_param_float_in_ctx(ctx, feature::VIP_VOICE_FX, param_voice_fx::FORMANT3_HZ, next.formant3_hz)?;
            }
            if f_ch(prev.pitch_mod, next.pitch_mod) {
                self.set_param_float_in_ctx(ctx, feature::VIP_VOICE_FX, param_voice_fx::PITCH_MOD, next.pitch_mod)?;
            }
            if f_ch(prev.envelope_mod, next.envelope_mod) {
                self.set_param_float_in_ctx(ctx, feature::VIP_VOICE_FX, param_voice_fx::ENVELOPE_MOD, next.envelope_mod)?;
            }
            if f_ch(prev.pitch_var, next.pitch_var) {
                self.set_param_float_in_ctx(ctx, feature::VIP_VOICE_FX, param_voice_fx::PITCH_VAR, next.pitch_var)?;
            }
            if f_ch(prev.quiver_depth, next.quiver_depth) {
                self.set_param_float_in_ctx(ctx, feature::VIP_VOICE_FX, param_voice_fx::QUIVER_DEPTH, next.quiver_depth)?;
            }
            if f_ch(prev.contour_depth, next.contour_depth) {
                self.set_param_float_in_ctx(ctx, feature::VIP_VOICE_FX, param_voice_fx::CONTOUR_DEPTH, next.contour_depth)?;
            }
        }
        if caps.has_vip_mic_eq {
            if prev.mic_eq_enabled != next.mic_eq_enabled {
                self.set_param_bool_in_ctx(ctx, feature::VIP_MIC_EQ, param_vip_mic_eq::ENABLE, next.mic_eq_enabled)?;
            }
            for i in 0..8 {
                if f_ch(prev.mic_eq_bands_db[i], next.mic_eq_bands_db[i]) {
                    self.set_param_float_in_ctx(ctx, feature::VIP_MIC_EQ, param_vip_mic_eq::BAND0_LEVEL + i as u32, next.mic_eq_bands_db[i])?;
                }
            }
        }
        if caps.has_vip_master && prev.master_enabled != next.master_enabled {
            self.set_param_bool_in_ctx(ctx, feature::EFX_MASTER_CONTROL, param_master::VIP_MASTER_ON_OFF, next.master_enabled)?;
        }
        Ok(())
    }

    pub fn apply_sbx_settings(&self, sbx: &SbxSettings, caps: &DeviceCapabilities) -> BackendResult<()> {
        self.apply_sbx_settings_delta(None, sbx, caps)
    }

    /// Apply only SBX parameters supported by `caps` that differ from `prev` (or all when `prev` is `None`).
    /// Writes `THXEfx Master OnOff` **last** so enabling child effects cannot flip Master back on
    /// when `master_enabled == false`, and vice versa.
    pub fn apply_sbx_settings_delta(
        &self,
        prev: Option<&SbxSettings>,
        next: &SbxSettings,
        caps: &DeviceCapabilities,
    ) -> BackendResult<()> {
        let ctx = self.get_context().unwrap_or(CONTEXT_CURRENT);
        let f_changed = |a: f32, b: f32| (a - b).abs() > 1e-4;

        if caps.has_surround {
            if prev.is_none_or(|p| p.surround_enabled != next.surround_enabled) {
                self.set_param_bool_in_ctx(ctx, feature::CMSS3D, param_surround::ENABLE, next.surround_enabled)?;
            }
            if prev.is_none_or(|p| f_changed(p.surround_level, next.surround_level)) {
                self.set_param_float_in_ctx(ctx, feature::CMSS3D, param_surround::LEVEL, next.surround_level)?;
            }
        }
        if caps.has_crystalizer {
            if prev.is_none_or(|p| p.crystalizer_enabled != next.crystalizer_enabled) {
                self.set_param_bool_in_ctx(ctx, feature::CRYSTALIZER, param_crystalizer::ENABLE, next.crystalizer_enabled)?;
            }
            if prev.is_none_or(|p| f_changed(p.crystalizer_level, next.crystalizer_level)) {
                self.set_param_float_in_ctx(ctx, feature::CRYSTALIZER, param_crystalizer::LEVEL, next.crystalizer_level)?;
            }
        }
        if caps.has_bass {
            if prev.is_none_or(|p| p.bass_enabled != next.bass_enabled) {
                self.set_param_bool_in_ctx(ctx, feature::XBASS, param_xbass::ENABLE, next.bass_enabled)?;
            }
            if prev.is_none_or(|p| f_changed(p.bass_level, next.bass_level)) {
                self.set_param_float_in_ctx(ctx, feature::XBASS, param_xbass::STRENGTH, next.bass_level)?;
            }
            if prev.is_none_or(|p| f_changed(p.bass_xover_hz, next.bass_xover_hz)) {
                self.set_param_float_in_ctx(ctx, feature::XBASS, param_xbass::FREQ_HZ, next.bass_xover_hz)?;
            }
        }
        if caps.has_svm {
            if prev.is_none_or(|p| p.svm_enabled != next.svm_enabled) {
                self.set_param_bool_in_ctx(ctx, feature::SMART_VOLUME, param_smart_vol::ENABLE, next.svm_enabled)?;
            }
            if prev.is_none_or(|p| f_changed(p.svm_level, next.svm_level)) {
                self.set_param_float_in_ctx(ctx, feature::SMART_VOLUME, param_smart_vol::STRENGTH, next.svm_level)?;
            }
            if prev.is_none_or(|p| p.svm_mode.min(2) != next.svm_mode.min(2)) {
                self.set_param_u32_in_ctx(ctx, feature::SMART_VOLUME, param_smart_vol::MODE, next.svm_mode.min(2))?;
            }
        }
        if caps.has_dialog_plus {
            if prev.is_none_or(|p| p.dialog_plus_enabled != next.dialog_plus_enabled) {
                self.set_param_bool_in_ctx(ctx, feature::DIALOG_PLUS, param_dialog_plus::ENABLE, next.dialog_plus_enabled)?;
            }
            if prev.is_none_or(|p| f_changed(p.dialog_plus_level, next.dialog_plus_level)) {
                self.set_param_float_in_ctx(ctx, feature::DIALOG_PLUS, param_dialog_plus::STRENGTH, next.dialog_plus_level)?;
            }
        }
        if caps.has_sbx_master && prev.is_none_or(|p| p.master_enabled != next.master_enabled) {
            self.set_param_bool_in_ctx(
                ctx,
                feature::EFX_MASTER_CONTROL,
                param_master::THX_MASTER_ON_OFF,
                next.master_enabled,
            )?;
        }
        Ok(())
    }

    /// Toggle `THXEfx Master OnOff` alone without touching child SBX effect flags.
    pub fn set_sbx_master(&self, enabled: bool) -> BackendResult<()> {
        self.set_param_bool_checked(feature::EFX_MASTER_CONTROL, param_master::THX_MASTER_ON_OFF, enabled)
    }

    pub fn set_scout_mode(&self, enabled: bool) -> BackendResult<()> {
        self.set_param_bool_checked(feature::EFX_MASTER_CONTROL, param_master::SCOUT_MODE_ON_OFF, enabled)
    }

    pub fn read_eq_state(&self) -> EqState {
        let ctx = self.get_context().unwrap_or(CONTEXT_CURRENT);
        let mut eq = EqState::default();
        if let Ok(v) = self.get_param_value(ctx, feature::GRAPHIC_EQ, param_eq::ENABLE) {
            eq.enabled = v.as_bool();
        }
        if let Ok(v) = self.get_param_value(ctx, feature::GRAPHIC_EQ, param_eq::PREAMP_GAIN) {
            eq.preamp_db = finite_clamp(v.as_f32(), -12.0, 12.0, 0.0);
        }
        for (i, slot) in eq.bands_db.iter_mut().enumerate() {
            if let Ok(v) = self.get_param_value(ctx, feature::GRAPHIC_EQ, param_eq::BAND0_GAIN + i as u32) {
                *slot = finite_clamp(v.as_f32(), -24.0, 24.0, 0.0);
            }
        }
        eq
    }

    pub fn apply_eq_state(&self, eq: &EqState) -> BackendResult<()> {
        self.set_param_bool_checked(feature::GRAPHIC_EQ, param_eq::ENABLE, eq.enabled)?;
        self.set_param_float_checked(feature::GRAPHIC_EQ, param_eq::PREAMP_GAIN, eq.preamp_db)?;
        for (i, &db) in eq.bands_db.iter().enumerate() {
            self.set_param_float_checked(feature::GRAPHIC_EQ, param_eq::BAND0_GAIN + i as u32, db)?;
        }
        Ok(())
    }

    pub fn get_param_value_ex(
        &self,
        context_id: i32,
        feature_id: u32,
        param_id: u32,
        data: &mut StParamData,
    ) -> BackendResult<u32> {
        let key = StParam {
            param_id,
            feature_id,
            context_id,
        };
        let mut size = core::mem::size_of::<StParamData>() as u32;
        let hr = unsafe { (self.vtbl().GetParamValueEx)(self.raw, key, &mut size, data) };
        if hr.is_err() {
            return Err(BackendError::ComFailure {
                context: "ISoundCore::GetParamValueEx",
                hresult: hr.0,
                detail: format!("feat=0x{feature_id:08X} param={param_id}: {}", hr.message()),
            });
        }
        Ok(size)
    }

    /// Enumerate `{ index: i32, value: u32 }` entries from a VarSize enum parameter via `GetParamValueEx`.
    pub fn enum_u32_items(
        &self,
        context_id: i32,
        feature_id: u32,
        param_id: u32,
        data_type: i32,
    ) -> Vec<(i32, u32)> {
        let mut items = Vec::new();
        for idx in 0..32i32 {
            let mut data = StParamData::default();
            data.param_data_type = data_type;
            data.param_data[0..4].copy_from_slice(&idx.to_le_bytes());
            if self.get_param_value_ex(context_id, feature_id, param_id, &mut data).is_err() {
                break;
            }
            let out_idx = i32::from_le_bytes(data.param_data[0..4].try_into().unwrap());
            let out_val = u32::from_le_bytes(data.param_data[4..8].try_into().unwrap());
            items.push((out_idx, out_val));
        }
        items
    }

    /// Read-only dump of all contexts, features, parameters, ranges, and current values.
    pub fn dump_parameter_tree(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("CtxHdC64 DLL: {}\n", self.dll_path.display()));
        out.push_str(&format!(
            "Bound Endpoint: {}\n",
            self.bound_endpoint_id.as_deref().unwrap_or("<none>")
        ));

        let active_ctx = match self.get_context() {
            Ok(c) => {
                out.push_str(&format!("Active Context: {c} (0x{c:X})\n"));
                c
            }
            Err(e) => {
                out.push_str(&format!("GetContext error: {e}\n"));
                CONTEXT_CURRENT
            }
        };

        let contexts = self.enum_contexts();
        out.push_str(&format!("Contexts found: {}\n", contexts.len()));
        for (cid, desc) in &contexts {
            out.push_str(&format!("  [ctx={cid}] {desc}\n"));
        }

        let probe_ctx = if contexts.iter().any(|(id, _)| *id == active_ctx) {
            active_ctx
        } else {
            contexts.first().map(|(id, _)| *id).unwrap_or(CONTEXT_CURRENT)
        };

        out.push_str("\nVarSize Enumerations (AE-7):\n");
        let spk_cfgs = self.enum_u32_items(
            probe_ctx,
            feature::PROCESSING_CONTROL,
            param_processing::ENUM_SPEAKER_CONFIG,
            param_data_type::ENUM_SPEAKER_CONFIG_DATA,
        );
        out.push_str(&format!("  EnumSpeakerConfig ({} items):\n", spk_cfgs.len()));
        for (i, mask) in &spk_cfgs {
            out.push_str(&format!("    [{i}] 0x{mask:08X} ({mask})\n"));
        }

        let multi_out = self.enum_u32_items(
            probe_ctx,
            feature::MALCOLM_DEVICE_CONTROL,
            param_malcolm::ENUM_MULTI_OUTPUTS,
            param_data_type::ENUM_MULTIPLEX_OUTPUTS_DATA,
        );
        out.push_str(&format!("  EnumMultiOutputs ({} items):\n", multi_out.len()));
        for (i, item) in &multi_out {
            out.push_str(&format!("    [{i}] 0x{item:08X} ({item})\n"));
        }

        // Try reading EnumDACFilterTypeSelect as raw VarSize bytes (type 0..32 probe).
        let mut dac_data = StParamData::default();
        match self.get_param_value_ex(
            probe_ctx,
            feature::MALCOLM_DEVICE_CONTROL,
            param_malcolm::ENUM_DAC_FILTER_TYPE_SELECT,
            &mut dac_data,
        ) {
            Ok(sz) => {
                let preview: String = dac_data.param_data[..sz.min(48) as usize]
                    .iter()
                    .map(|b| format!("{b:02X}"))
                    .collect::<Vec<_>>()
                    .join(" ");
                out.push_str(&format!(
                    "  EnumDACFilterTypeSelect: size={sz} data_type={} bytes=[{preview}]\n",
                    dac_data.param_data_type
                ));
            }
            Err(e) => out.push_str(&format!("  EnumDACFilterTypeSelect error: {e}\n")),
        }

        let features = self.enum_features(probe_ctx);
        out.push_str(&format!(
            "\nFeatures in context {probe_ctx}: {}\n",
            features.len()
        ));
        for (fid, fdesc, fver) in &features {
            out.push_str(&format!(
                "  [feat=0x{fid:08X}] {fdesc} (ver={fver})\n"
            ));
            let params = self.enum_params(probe_ctx, *fid);
            for p in params {
                let pdesc = cstr_buf_to_string(&p.sz_description);
                let cur = if p.param_type == PARAM_TYPE_VAR_SIZE {
                    "<varsize>".to_string()
                } else {
                    self.get_param_value(probe_ctx, *fid, p.param_id.param_id)
                        .map(|v| v.display_value())
                        .unwrap_or_else(|e| format!("<err: {e}>"))
                };
                out.push_str(&format!(
                    "    param={:3} (0x{:02X}) type={} attr=0x{:X} cur={} min={} max={} step={} def={} '{}'\n",
                    p.param_id.param_id,
                    p.param_id.param_id,
                    p.param_type,
                    p.param_attrib,
                    cur,
                    p.min_val.display_value(),
                    p.max_val.display_value(),
                    p.step_size.display_value(),
                    p.default_val.display_value(),
                    pdesc,
                ));
            }
        }
        out
    }
}

impl Drop for SoundCoreClient {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe {
                let _ = (self.vtbl().base__.Release)(self.raw);
            }
            self.raw = core::ptr::null_mut();
        }
    }
}

/// Atomic-refcounted COM `ICallback` sink that flips a dirty flag on Creative events.
#[repr(C)]
struct CallbackObject {
    vtbl: *const ICallback_Vtbl,
    ref_count: AtomicU32,
    dirty: Arc<AtomicBool>,
}

unsafe extern "system" fn cb_query_interface(
    this: *mut c_void,
    iid: *const GUID,
    interface: *mut *mut c_void,
) -> HRESULT {
    if this.is_null() || interface.is_null() || iid.is_null() {
        return E_POINTER;
    }
    let requested = unsafe { *iid };
    if requested == IUnknown::IID || requested == IID_ICALLBACK {
        unsafe {
            *interface = this;
            cb_add_ref(this);
        }
        S_OK
    } else {
        unsafe { *interface = core::ptr::null_mut() };
        E_NOINTERFACE
    }
}

unsafe extern "system" fn cb_add_ref(this: *mut c_void) -> u32 {
    if this.is_null() {
        return 0;
    }
    let obj = unsafe { &*(this as *const CallbackObject) };
    obj.ref_count
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |c| c.checked_add(1))
        .map(|prev| prev + 1)
        .unwrap_or_else(|_| std::process::abort())
}

unsafe extern "system" fn cb_release(this: *mut c_void) -> u32 {
    if this.is_null() {
        return 0;
    }
    let obj = unsafe { &*(this as *const CallbackObject) };
    let prev = obj
        .ref_count
        .try_update(Ordering::Release, Ordering::Relaxed, |c| c.checked_sub(1))
        .unwrap_or_else(|_| std::process::abort());
    if prev == 1 {
        fence(Ordering::Acquire);
        unsafe {
            drop(Box::from_raw(this as *mut CallbackObject));
        }
    }
    prev - 1
}

unsafe extern "system" fn cb_event_callback(this: *mut c_void, _info: StEventInfo) -> HRESULT {
    if this.is_null() {
        return E_POINTER;
    }
    let obj = unsafe { &*(this as *const CallbackObject) };
    obj.dirty.store(true, Ordering::Release);
    S_OK
}

static CALLBACK_VTBL: ICallback_Vtbl = ICallback_Vtbl {
    base__: IUnknown_Vtbl {
        QueryInterface: cb_query_interface,
        AddRef: cb_add_ref,
        Release: cb_release,
    },
    EventCallback: cb_event_callback,
};

/// Active `IEventNotify` subscription tied to an `ISoundCore` instance.
pub struct EventSubscription {
    notify_raw: *mut c_void,
    callback_raw: *mut c_void,
}

impl EventSubscription {
    fn register(
        sc_raw: *mut c_void,
        sc_vtbl: &ISoundCore_Vtbl,
        dirty: Arc<AtomicBool>,
    ) -> BackendResult<Self> {
        let mut notify_raw: *mut c_void = core::ptr::null_mut();
        let hr = unsafe { (sc_vtbl.base__.QueryInterface)(sc_raw, &IID_IEVENT_NOTIFY, &mut notify_raw) };
        if hr.is_err() || notify_raw.is_null() {
            return Err(BackendError::ComFailure {
                context: "QueryInterface(IEventNotify)",
                hresult: hr.0,
                detail: hr.message(),
            });
        }

        let callback_raw = Box::into_raw(Box::new(CallbackObject {
            vtbl: &CALLBACK_VTBL,
            ref_count: AtomicU32::new(1),
            dirty,
        })) as *mut c_void;

        let mask = event_mask::CONTEXT_CHANGE
            | event_mask::PARAM_CHANGE
            | event_mask::CONFIG_CHANGE
            | event_mask::EXTERNAL
            | event_mask::FEATURE_REQUERY
            | event_mask::DEVICE_RESET;
        let notify_vtbl = unsafe { &*(*(notify_raw as *const *const IEventNotify_Vtbl)) };
        let hr_reg = unsafe { (notify_vtbl.RegisterEventCallback)(notify_raw, mask, callback_raw) };
        if hr_reg.is_err() {
            unsafe {
                let _ = (notify_vtbl.base__.Release)(notify_raw);
                cb_release(callback_raw);
            }
            return Err(BackendError::ComFailure {
                context: "IEventNotify::RegisterEventCallback",
                hresult: hr_reg.0,
                detail: hr_reg.message(),
            });
        }

        Ok(Self {
            notify_raw,
            callback_raw,
        })
    }
}

impl Drop for EventSubscription {
    fn drop(&mut self) {
        if !self.notify_raw.is_null() {
            let notify_vtbl = unsafe { &*(*(self.notify_raw as *const *const IEventNotify_Vtbl)) };
            unsafe {
                let _ = (notify_vtbl.UnregisterEventCallback)(self.notify_raw);
                let _ = (notify_vtbl.base__.Release)(self.notify_raw);
            }
            self.notify_raw = core::ptr::null_mut();
        }
        if !self.callback_raw.is_null() {
            unsafe {
                cb_release(self.callback_raw);
            }
            self.callback_raw = core::ptr::null_mut();
        }
    }
}
