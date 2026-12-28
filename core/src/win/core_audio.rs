// SPDX-License-Identifier: MIT OR Apache-2.0

//! Windows Core Audio (`WASAPI` / `MMDevice` / `IPropertyStore`) wrapper for AE-7.

use windows::Win32::Devices::FunctionDiscovery::{
    PKEY_Device_FriendlyName, PKEY_DeviceInterface_FriendlyName,
};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
use windows::Win32::Media::Audio::{
    AUDCLNT_SHAREMODE_EXCLUSIVE, DEVICE_STATE_ACTIVE, IAudioClient, IMMDevice,
    IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEX, WAVEFORMATEXTENSIBLE,
    WAVEFORMATEXTENSIBLE_0, eConsole, eRender,
};
use windows::Win32::Media::KernelStreaming::{KSDATAFORMAT_SUBTYPE_PCM, WAVE_FORMAT_EXTENSIBLE};
use windows::Win32::Media::Multimedia::KSDATAFORMAT_SUBTYPE_IEEE_FLOAT;
use windows::Win32::System::Com::StructuredStorage::PropVariantClear;
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize, STGM_READ,
};
use windows::Win32::System::Variant::{VT_BLOB, VT_LPWSTR};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows_core::{GUID, HRESULT, IUnknown_Vtbl, Interface, PCWSTR};

use core::ffi::c_void;
use core::marker::PhantomData;

use crate::backend::{BackendError, BackendResult};
use crate::model::{AudioQuality, CardModel, DeviceInfo, MixFormat};

/// `PKEY_AudioEngine_DeviceFormat` (`{f19f064d-082c-4e27-bc73-6882a1bb8e4c},0`).
const PKEY_AUDIO_ENGINE_DEVICE_FORMAT: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xf19f_064d_082c_4e27_bc73_6882a1bb8e4c),
    pid: 0,
};

/// `CPolicyConfigClient` CLSID (`{870af99c-171d-4f9e-af0d-e63df40c2bc9}`).
const CLSID_POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870a_f99c_171d_4f9e_af0d_e63df40c2bc9);
/// `IPolicyConfig` IID (`{f8679f50-850a-41cf-9c72-430f290290c8}`).
/// Note: undocumented Windows internal interface verified on Windows 11 26H2 (`26300.10253`).
const IID_IPOLICY_CONFIG: GUID = GUID::from_u128(0xf867_9f50_850a_41cf_9c72_430f290290c8);

#[repr(C)]
#[allow(non_snake_case)]
struct IPolicyConfig_Vtbl {
    base__: IUnknown_Vtbl,
    GetMixFormat: unsafe extern "system" fn(*mut c_void, PCWSTR, *mut *mut WAVEFORMATEX) -> HRESULT,
    GetDeviceFormat:
        unsafe extern "system" fn(*mut c_void, PCWSTR, i32, *mut *mut WAVEFORMATEX) -> HRESULT,
    ResetDeviceFormat: unsafe extern "system" fn(*mut c_void, PCWSTR) -> HRESULT,
    SetDeviceFormat: unsafe extern "system" fn(
        *mut c_void,
        PCWSTR,
        *const WAVEFORMATEX,
        *const WAVEFORMATEX,
    ) -> HRESULT,
    GetProcessingPeriod:
        unsafe extern "system" fn(*mut c_void, PCWSTR, i32, *mut i64, *mut i64) -> HRESULT,
    SetProcessingPeriod: unsafe extern "system" fn(*mut c_void, PCWSTR, *const i64) -> HRESULT,
    GetShareMode: unsafe extern "system" fn(*mut c_void, PCWSTR, *mut c_void) -> HRESULT,
    SetShareMode: unsafe extern "system" fn(*mut c_void, PCWSTR, *const c_void) -> HRESULT,
    GetPropertyValue:
        unsafe extern "system" fn(*mut c_void, PCWSTR, i32, *const PROPERTYKEY, *mut c_void) -> HRESULT,
    SetPropertyValue:
        unsafe extern "system" fn(*mut c_void, PCWSTR, i32, *const PROPERTYKEY, *const c_void) -> HRESULT,
    SetDefaultEndpoint: unsafe extern "system" fn(*mut c_void, PCWSTR, i32) -> HRESULT,
    SetEndpointVisibility: unsafe extern "system" fn(*mut c_void, PCWSTR, i32) -> HRESULT,
}

/// Properly 4-byte aligned wrapper around the `packed(1)` `WAVEFORMATEXTENSIBLE` struct
/// so raw pointers passed to Core Audio / `IPolicyConfig` are always aligned without `E0793`.
#[repr(C, align(4))]
struct AlignedWaveFormat(WAVEFORMATEXTENSIBLE);

fn compute_pcm_layout(
    channels: u16,
    sample_rate_hz: u32,
    container_bits: u16,
) -> BackendResult<(u16, u32)> {
    let bytes_per_sample = container_bits / 8;
    if channels == 0 || sample_rate_hz == 0 || bytes_per_sample == 0 {
        return Err(BackendError::InvalidArgument(
            "Invalid audio format parameters (zero channels, rate, or bit depth)".to_string(),
        ));
    }
    let block_align = channels
        .checked_mul(bytes_per_sample)
        .ok_or_else(|| BackendError::InvalidArgument("block_align overflow".to_string()))?;
    let avg_bytes = sample_rate_hz
        .checked_mul(u32::from(block_align))
        .ok_or_else(|| BackendError::InvalidArgument("avg_bytes overflow".to_string()))?;
    Ok((block_align, avg_bytes))
}

fn build_extensible(
    channels: u16,
    sample_rate_hz: u32,
    container_bits: u16,
    valid_bits: u16,
    channel_mask: u32,
    sub_format: GUID,
) -> BackendResult<AlignedWaveFormat> {
    let (block_align, avg_bytes) = compute_pcm_layout(channels, sample_rate_hz, container_bits)?;
    Ok(AlignedWaveFormat(WAVEFORMATEXTENSIBLE {
        Format: WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_EXTENSIBLE as u16,
            nChannels: channels,
            nSamplesPerSec: sample_rate_hz,
            nAvgBytesPerSec: avg_bytes,
            nBlockAlign: block_align,
            wBitsPerSample: container_bits,
            cbSize: 22,
        },
        Samples: WAVEFORMATEXTENSIBLE_0 {
            wValidBitsPerSample: valid_bits,
        },
        dwChannelMask: channel_mask,
        SubFormat: sub_format,
    }))
}

fn build_pcm_extensible(
    channels: u16,
    sample_rate_hz: u32,
    valid_bits: u16,
    channel_mask: u32,
) -> BackendResult<AlignedWaveFormat> {
    let container_bits = if valid_bits <= 16 { 16 } else { 32 };
    build_extensible(
        channels,
        sample_rate_hz,
        container_bits,
        valid_bits,
        channel_mask,
        KSDATAFORMAT_SUBTYPE_PCM,
    )
}

fn build_float_extensible(
    channels: u16,
    sample_rate_hz: u32,
    channel_mask: u32,
) -> BackendResult<AlignedWaveFormat> {
    build_extensible(
        channels,
        sample_rate_hz,
        32,
        32,
        channel_mask,
        KSDATAFORMAT_SUBTYPE_IEEE_FLOAT,
    )
}

/// Thread-scoped COM apartment guard (`STA`). `!Send + !Sync` so `CoUninitialize` always runs
/// on the same thread that called `CoInitializeEx`.
pub struct ComGuard {
    should_uninit: bool,
    _not_send_sync: PhantomData<*const ()>,
}

impl ComGuard {
    pub fn init_sta() -> Self {
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        // S_OK (0) or S_FALSE (1) -> pair with CoUninitialize; RPC_E_CHANGED_MODE -> leave alone.
        Self {
            should_uninit: hr.0 == 0 || hr.0 == 1,
            _not_send_sync: PhantomData,
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe { CoUninitialize() };
        }
    }
}

/// Discovered Sound Blaster AE-series Render endpoint.
pub struct CoreAudioEndpoint {
    pub id: String,
    pub friendly_name: String,
    pub adapter_name: String,
    pub model: CardModel,
    pub is_default_render: bool,
    device: IMMDevice,
}

fn read_prop_string(store: &IPropertyStore, key: &PROPERTYKEY) -> Option<String> {
    let mut pv = unsafe { store.GetValue(key) }.ok()?;
    let out = unsafe {
        if pv.Anonymous.Anonymous.vt == VT_LPWSTR {
            let pwsz = pv.Anonymous.Anonymous.Anonymous.pwszVal;
            if !pwsz.is_null() {
                pwsz.to_string().ok()
            } else {
                None
            }
        } else {
            None
        }
    };
    let _ = unsafe { PropVariantClear(&mut pv) };
    out
}

fn device_id(dev: &IMMDevice) -> BackendResult<String> {
    let pw = unsafe { dev.GetId() }.map_err(|e| BackendError::ComFailure {
        context: "IMMDevice::GetId",
        hresult: e.code().0,
        detail: e.message(),
    })?;
    let s = unsafe { pw.to_string() }.unwrap_or_default();
    unsafe { CoTaskMemFree(Some(pw.0 as *const _)) };
    Ok(s)
}

/// Enumerate all active Render endpoints matching supported Sound Blaster models
/// (primary `oem92.inf` AE-series first, excluding `AE-9s`/`AE-9PEs` `MSHDAudio` codecs).
pub fn enumerate_ae_endpoints() -> BackendResult<(Vec<CoreAudioEndpoint>, Vec<String>)> {
    let enumerator: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.map_err(|e| {
            BackendError::ComFailure {
                context: "CoCreateInstance(MMDeviceEnumerator)",
                hresult: e.code().0,
                detail: e.message(),
            }
        })?;

    let default_id = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }
        .ok()
        .and_then(|d| device_id(&d).ok());

    let collection = unsafe { enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) }
        .map_err(|e| BackendError::ComFailure {
            context: "IMMDeviceEnumerator::EnumAudioEndpoints",
            hresult: e.code().0,
            detail: e.message(),
        })?;
    let count = unsafe { collection.GetCount() }.map_err(|e| BackendError::ComFailure {
        context: "IMMDeviceCollection::GetCount",
        hresult: e.code().0,
        detail: e.message(),
    })?;

    let mut matched = Vec::new();
    let mut seen_names = Vec::new();
    for idx in 0..count {
        let Ok(dev) = (unsafe { collection.Item(idx) }) else {
            continue;
        };
        let Ok(id) = device_id(&dev) else {
            continue;
        };
        let store = unsafe { dev.OpenPropertyStore(STGM_READ) }.ok();
        let friendly = store
            .as_ref()
            .and_then(|s| read_prop_string(s, &PKEY_Device_FriendlyName))
            .unwrap_or_default();
        let adapter = store
            .as_ref()
            .and_then(|s| read_prop_string(s, &PKEY_DeviceInterface_FriendlyName))
            .unwrap_or_default();

        if let Some(model) = CardModel::detect_from_names(&friendly, &adapter) {
            matched.push(CoreAudioEndpoint {
                is_default_render: default_id.as_deref() == Some(id.as_str()),
                id,
                friendly_name: friendly,
                adapter_name: adapter,
                model,
                device: dev,
            });
        } else {
            seen_names.push(friendly);
        }
    }

    // Prefer: explicit AE-series > Generic, verified AE-7 first on ties, non-SPDIF > SPDIF, default render > non-default.
    matched.sort_by_key(|ep| {
        let is_spdif = ep.friendly_name.to_ascii_lowercase().contains("spdif");
        (
            !ep.model.is_ae_series(),
            !ep.model.is_verified(),
            is_spdif,
            !ep.is_default_render,
            ep.friendly_name.clone(),
        )
    });

    Ok((matched, seen_names))
}

/// List metadata for all active supported Sound Blaster Render endpoints.
pub fn list_ae_devices() -> BackendResult<Vec<DeviceInfo>> {
    let (eps, _) = enumerate_ae_endpoints()?;
    Ok(eps
        .into_iter()
        .map(|ep| DeviceInfo {
            id: ep.id,
            friendly_name: ep.friendly_name,
            adapter_name: ep.adapter_name,
            model: ep.model,
            is_default_render: ep.is_default_render,
        })
        .collect())
}

/// Return non-empty friendly names of active Render endpoints that did not match supported models.
pub fn list_render_endpoint_names() -> Vec<String> {
    enumerate_ae_endpoints()
        .map(|(_, seen)| seen.into_iter().filter(|n| !n.trim().is_empty()).collect())
        .unwrap_or_default()
}

/// Locate the preferred supported Sound Blaster endpoint, optionally filtered by endpoint ID or model code.
pub fn find_ae_endpoint(selector: Option<&str>) -> BackendResult<CoreAudioEndpoint> {
    let (endpoints, seen_names) = enumerate_ae_endpoints()?;
    if endpoints.is_empty() {
        let non_empty: Vec<&str> = seen_names
            .iter()
            .map(String::as_str)
            .filter(|n| !n.trim().is_empty())
            .collect();
        let seen = if non_empty.is_empty() {
            "none".to_string()
        } else {
            non_empty.join(", ")
        };
        return Err(BackendError::DeviceNotFound(format!(
            "No active supported Sound Blaster Render endpoint found. Seen: {seen}"
        )));
    }
    if let Some(sel) = selector.map(str::trim).filter(|s| !s.is_empty()) {
        let wanted_model = CardModel::parse(sel);
        let sel_low = sel.to_ascii_lowercase();
        if let Some(pos) = endpoints.iter().position(|ep| {
            ep.id.eq_ignore_ascii_case(sel)
                || wanted_model.is_some_and(|m| ep.model == m)
                || ep.friendly_name.to_ascii_lowercase().contains(&sel_low)
        }) {
            return Ok(endpoints.into_iter().nth(pos).unwrap());
        }
        return Err(BackendError::DeviceNotFound(format!(
            "No active Sound Blaster endpoint matched selector '{sel}'."
        )));
    }
    Ok(endpoints.into_iter().next().unwrap())
}

impl CoreAudioEndpoint {
    pub fn read_mix_format(&self) -> BackendResult<MixFormat> {
        let client: IAudioClient = unsafe { self.device.Activate(CLSCTX_ALL, None) }.map_err(|e| {
            BackendError::ComFailure {
                context: "IMMDevice::Activate(IAudioClient)",
                hresult: e.code().0,
                detail: e.message(),
            }
        })?;
        let wf_ptr = unsafe { client.GetMixFormat() }.map_err(|e| BackendError::ComFailure {
            context: "IAudioClient::GetMixFormat",
            hresult: e.code().0,
            detail: e.message(),
        })?;
        if wf_ptr.is_null() {
            return Err(BackendError::ComFailure {
                context: "IAudioClient::GetMixFormat",
                hresult: -2147467261, // E_POINTER
                detail: "GetMixFormat returned null pointer".to_string(),
            });
        }
        let wf = unsafe { wf_ptr.read_unaligned() };
        let out = if wf.wFormatTag as u32 == WAVE_FORMAT_EXTENSIBLE && wf.cbSize >= 22 {
            let wfe_ptr = wf_ptr as *const WAVEFORMATEXTENSIBLE;
            let sub_format = unsafe { core::ptr::addr_of!((*wfe_ptr).SubFormat).read_unaligned() };
            let valid_bits = unsafe {
                core::ptr::addr_of!((*wfe_ptr).Samples)
                    .read_unaligned()
                    .wValidBitsPerSample
            };
            let channel_mask = unsafe { core::ptr::addr_of!((*wfe_ptr).dwChannelMask).read_unaligned() };
            MixFormat {
                channels: wf.nChannels,
                sample_rate_hz: wf.nSamplesPerSec,
                bits_per_sample: wf.wBitsPerSample,
                valid_bits_per_sample: valid_bits,
                channel_mask,
                is_float: sub_format == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT,
            }
        } else {
            MixFormat {
                channels: wf.nChannels,
                sample_rate_hz: wf.nSamplesPerSec,
                bits_per_sample: wf.wBitsPerSample,
                valid_bits_per_sample: wf.wBitsPerSample,
                channel_mask: if wf.nChannels == 2 { 0x03 } else { 0 },
                is_float: wf.wFormatTag == 3,
            }
        };
        unsafe { CoTaskMemFree(Some(wf_ptr as *const _)) };
        Ok(out)
    }

    pub fn read_volume_and_mute(&self) -> BackendResult<(f32, bool)> {
        let vol: IAudioEndpointVolume =
            unsafe { self.device.Activate(CLSCTX_ALL, None) }.map_err(|e| BackendError::ComFailure {
                context: "IMMDevice::Activate(IAudioEndpointVolume)",
                hresult: e.code().0,
                detail: e.message(),
            })?;
        let level = unsafe { vol.GetMasterVolumeLevelScalar() }.map_err(|e| BackendError::ComFailure {
            context: "IAudioEndpointVolume::GetMasterVolumeLevelScalar",
            hresult: e.code().0,
            detail: e.message(),
        })?;
        let mute = unsafe { vol.GetMute() }.map_err(|e| BackendError::ComFailure {
            context: "IAudioEndpointVolume::GetMute",
            hresult: e.code().0,
            detail: e.message(),
        })?;
        Ok((level, mute.as_bool()))
    }

    pub fn set_volume(&self, scalar: f32) -> BackendResult<()> {
        let vol: IAudioEndpointVolume =
            unsafe { self.device.Activate(CLSCTX_ALL, None) }.map_err(|e| BackendError::ComFailure {
                context: "IMMDevice::Activate(IAudioEndpointVolume)",
                hresult: e.code().0,
                detail: e.message(),
            })?;
        unsafe { vol.SetMasterVolumeLevelScalar(scalar.clamp(0.0, 1.0), core::ptr::null()) }
            .map_err(|e| BackendError::ComFailure {
                context: "IAudioEndpointVolume::SetMasterVolumeLevelScalar",
                hresult: e.code().0,
                detail: e.message(),
            })
    }

    pub fn set_mute(&self, muted: bool) -> BackendResult<()> {
        let vol: IAudioEndpointVolume =
            unsafe { self.device.Activate(CLSCTX_ALL, None) }.map_err(|e| BackendError::ComFailure {
                context: "IMMDevice::Activate(IAudioEndpointVolume)",
                hresult: e.code().0,
                detail: e.message(),
            })?;
        unsafe { vol.SetMute(muted, core::ptr::null()) }.map_err(|e| BackendError::ComFailure {
            context: "IAudioEndpointVolume::SetMute",
            hresult: e.code().0,
            detail: e.message(),
        })
    }

    pub fn read_device_format(&self, fallback: &MixFormat) -> AudioQuality {
        let Ok(store) = (unsafe { self.device.OpenPropertyStore(STGM_READ) }) else {
            return AudioQuality::new(
                if fallback.valid_bits_per_sample != 0 {
                    fallback.valid_bits_per_sample
                } else {
                    fallback.bits_per_sample
                },
                fallback.sample_rate_hz,
            );
        };
        let Ok(mut pv) = (unsafe { store.GetValue(&PKEY_AUDIO_ENGINE_DEVICE_FORMAT) }) else {
            return AudioQuality::new(32, fallback.sample_rate_hz);
        };
        let parsed = unsafe {
            if pv.Anonymous.Anonymous.vt == VT_BLOB {
                let blob = pv.Anonymous.Anonymous.Anonymous.blob;
                if blob.cbSize >= 40 && !blob.pBlobData.is_null() {
                    let wfe_ptr = blob.pBlobData as *const WAVEFORMATEXTENSIBLE;
                    let fmt = core::ptr::addr_of!((*wfe_ptr).Format).read_unaligned();
                    let valid = core::ptr::addr_of!((*wfe_ptr).Samples)
                        .read_unaligned()
                        .wValidBitsPerSample;
                    let bits = if fmt.wFormatTag as u32 == WAVE_FORMAT_EXTENSIBLE && valid != 0 {
                        valid
                    } else {
                        fmt.wBitsPerSample
                    };
                    Some(AudioQuality::new(bits, fmt.nSamplesPerSec))
                } else if blob.cbSize >= 18 && !blob.pBlobData.is_null() {
                    let wf = (blob.pBlobData as *const WAVEFORMATEX).read_unaligned();
                    Some(AudioQuality::new(wf.wBitsPerSample, wf.nSamplesPerSec))
                } else {
                    None
                }
            } else {
                None
            }
        };
        let _ = unsafe { PropVariantClear(&mut pv) };
        parsed.unwrap_or_else(|| AudioQuality::new(32, fallback.sample_rate_hz))
    }

    /// Probe which `(bit_depth, sample_rate_hz)` PCM formats are accepted in Exclusive mode
    /// for the current active endpoint channel count and speaker mask.
    pub fn supported_audio_qualities(&self, channels: u16, channel_mask: u32) -> Vec<AudioQuality> {
        let Ok(client) = (unsafe { self.device.Activate::<IAudioClient>(CLSCTX_ALL, None) }) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for bits in AudioQuality::CANDIDATE_BITS {
            for rate in AudioQuality::CANDIDATE_RATES {
                let Ok(wfe) = build_pcm_extensible(channels, rate, bits, channel_mask) else {
                    continue;
                };
                let wf_ptr = core::ptr::addr_of!(wfe.0) as *const WAVEFORMATEX;
                let hr = unsafe {
                    client.IsFormatSupported(AUDCLNT_SHAREMODE_EXCLUSIVE, wf_ptr, None)
                };
                if hr.0 == 0 {
                    out.push(AudioQuality::new(bits, rate));
                }
            }
        }
        out
    }

    /// Change the endpoint's shared/device format (`Audio Quality`) via `IPolicyConfig::SetDeviceFormat`.
    pub fn set_audio_quality(
        &self,
        quality: AudioQuality,
        channels: u16,
        channel_mask: u32,
    ) -> BackendResult<()> {
        let client: IAudioClient =
            unsafe { self.device.Activate(CLSCTX_ALL, None) }.map_err(|e| {
                BackendError::ComFailure {
                    context: "IMMDevice::Activate(IAudioClient)",
                    hresult: e.code().0,
                    detail: e.message(),
                }
            })?;
        let pcm_fmt =
            build_pcm_extensible(channels, quality.sample_rate_hz, quality.bit_depth, channel_mask)?;
        let pcm_ptr = core::ptr::addr_of!(pcm_fmt.0) as *const WAVEFORMATEX;
        let hr_sup = unsafe {
            client.IsFormatSupported(AUDCLNT_SHAREMODE_EXCLUSIVE, pcm_ptr, None)
        };
        if hr_sup.0 != 0 {
            return Err(BackendError::InvalidArgument(format!(
                "Format {quality} ({channels}ch, 0x{channel_mask:X}) is not supported in the active mode (hr=0x{:08X})",
                hr_sup.0 as u32
            )));
        }

        let mix_fmt = build_float_extensible(channels, quality.sample_rate_hz, channel_mask)?;
        let mix_ptr = core::ptr::addr_of!(mix_fmt.0) as *const WAVEFORMATEX;
        let unk: windows_core::IUnknown =
            unsafe { CoCreateInstance(&CLSID_POLICY_CONFIG_CLIENT, None, CLSCTX_ALL) }.map_err(
                |e| BackendError::ComFailure {
                    context: "CoCreateInstance(CPolicyConfigClient)",
                    hresult: e.code().0,
                    detail: e.message(),
                },
            )?;
        let mut policy_raw: *mut c_void = core::ptr::null_mut();
        let hr_qi = unsafe {
            (unk.vtable().QueryInterface)(unk.as_raw(), &IID_IPOLICY_CONFIG, &mut policy_raw)
        };
        if hr_qi.is_err() || policy_raw.is_null() {
            return Err(BackendError::ComFailure {
                context: "QueryInterface(IPolicyConfig)",
                hresult: hr_qi.0,
                detail: hr_qi.message(),
            });
        }

        let id_wide: Vec<u16> = self.id.encode_utf16().chain(std::iter::once(0)).collect();
        let vtbl = unsafe { &*(*(policy_raw as *const *const IPolicyConfig_Vtbl)) };
        let hr_set = unsafe {
            (vtbl.SetDeviceFormat)(
                policy_raw,
                PCWSTR(id_wide.as_ptr()),
                pcm_ptr,
                mix_ptr,
            )
        };
        unsafe {
            let _ = (vtbl.base__.Release)(policy_raw);
        }
        if hr_set.is_err() {
            return Err(BackendError::ComFailure {
                context: "IPolicyConfig::SetDeviceFormat",
                hresult: hr_set.0,
                detail: hr_set.message(),
            });
        }
        Ok(())
    }

    pub fn read_peak(&self) -> BackendResult<f32> {
        let meter: IAudioMeterInformation =
            unsafe { self.device.Activate(CLSCTX_ALL, None) }.map_err(|e| BackendError::ComFailure {
                context: "IMMDevice::Activate(IAudioMeterInformation)",
                hresult: e.code().0,
                detail: e.message(),
            })?;
        unsafe { meter.GetPeakValue() }.map_err(|e| BackendError::ComFailure {
            context: "IAudioMeterInformation::GetPeakValue",
            hresult: e.code().0,
            detail: e.message(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::compute_pcm_layout;

    #[test]
    fn compute_pcm_layout_rejects_zero_and_overflow() {
        assert_eq!(compute_pcm_layout(2, 384_000, 32).unwrap(), (8, 3_072_000));
        assert_eq!(compute_pcm_layout(6, 96_000, 16).unwrap(), (12, 1_152_000));
        assert!(compute_pcm_layout(0, 48_000, 16).is_err());
        assert!(compute_pcm_layout(2, 0, 16).is_err());
        assert!(compute_pcm_layout(2, 48_000, 4).is_err());
        assert!(compute_pcm_layout(u16::MAX, 48_000, 32).is_err());
        assert!(compute_pcm_layout(3_000, 384_000, 32).is_err());
    }
}
