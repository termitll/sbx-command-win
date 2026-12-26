# Stage 0 Findings — Creative Sound Blaster AE-7 on Windows 11

Sanitized technical notes gathered via read-only inspection (no proprietary Creative binaries or raw registry dumps are stored in this repository).

## 1. Platform & Driver Baseline
- **OS tested:** Windows 11 `26H2` (`26300.10253`), Sound Blaster Command `3.5.10.00`
- **PCI Controller:** `PCI\VEN_1102&DEV_0010&SUBSYS_00811102&REV_01` (`HDAudBus` + LowerFilter `CtxHdb.sys`)
- **HDA Codec:** `HDAUDIO\FUNC_01&VEN_1102&DEV_0011&SUBSYS_11020081&REV_1009` (`CtxHda.sys`)
- **Driver package:** `oem92.inf` (`ctxhda.inf`), version `6.0.105.65` (`11/24/2022`)
- **Active services:** `CtxHda`, `CtxHdb`, `CtxSvc32` (`SysWOW64\CtxSvc32.exe`), `CTAudSvcService`
- **Shared Render endpoint** (Speakers & Headphones): `Speakers (Sound Blaster AE-7)` (`{9b238073-d4a9-4235-a30e-0a2865078a3f}`)

## 2. COM Registration & In-Process `CtxHdC64.dll` Discovery
- `CtHdaMgr` CLSID `{3C0E7BA7-F9C3-460F-BCBE-FC91A06EF3F3}` (`ProgID = CtHdaCtl.CtHdaMgr.1`) is **NOT** registered in 64-bit `Registry64` (`CoCreateInstance` from x64 returns `REGDB_E_CLASSNOTREG`).
- It is registered **only** in `Registry32` (`WOW6432Node`) pointing to `C:\WINDOWS\SysWow64\CtxHdC32.dll` (`ThreadingModel = Both`).
- However, `C:\WINDOWS\System32\CtxHdC64.dll` (`AMD64`, `682 488 B`, `6.0.105.0065-1.05.0000`) **is installed**, exports `DllGetClassObject`, and embeds the identical 98-entry `CtHdaCtlLib` TypeLib (`{6712A0A7-C487-4A22-BB44-8A57D03265D8}`).
- Therefore, 64-bit `sbx-command-win` loads `CtxHdC64.dll` directly in-process via `LoadLibraryExW` + `GetProcAddress("DllGetClassObject")` -> `IClassFactory::CreateInstance(NULL, &IID_ISoundCore, ...)`, with no 32-bit broker and no registry changes.

## 3. Verified `CtHdaCtlLib` Interfaces
| Interface | IID | Methods / Purpose |
|---|---|---|
| `ISoundCore` | `{6111E7C4-3EA4-47ED-B074-C638875282C4}` | 18 methods (`BindHardware`, `EnumContexts`, `EnumFeatures`, `EnumParams`, `GetParamValue`/`SetParamValue`, `*Ex`, `ValidateParamValue*`) |
| `IEventNotify` | `{F6CB394A-A680-45C0-ACD2-F0595626A3FD}` | `RegisterEventCallback(eventMask, ICallback*)`, `UnregisterEventCallback()` |
| `ICallback` | `{B353C442-C49D-4532-9E3A-1B20A182FD00}` | `EventCallback(_stEventInfo)` |

### Verified `ISoundCore` Feature & Param IDs
- `eFeature_System_MalcolmDeviceControl` = `0x01000001`
  - `MultiplexOutput` = `15` (`0x0F`) — Speakers ↔ Headphones (to confirm exact enum values via `--probe`)
  - `HeadphoneLoadSelect` = `16` (`0x10`) — `0 = Low`, `1 = Normal`, `2 = High`
  - `RetainHeadphoneLoadSetting` = `17` (`0x11`)
  - `HeadphoneOutputSelect` = `19` (`0x13`)
  - `DACFilterTypeSelect` = `21` (`0x15`) — `0 = Fast Roll Off`, `1 = Slow Roll Off`, `2 = Minimum Phase`
  - `JackInfo` = `8`, `JackStatus` = `9`, `InternalLEDControl` = `29`
- `eFeature_System_ProcessingControl` = `0x01000002`
  - `SpeakerConfig` = `0`, `MasterSampleRate` = `5`, `DirectMode` = `7`, `StereoDirectMode` = `8`
- `eFeature_Effects_DialogPlus` = `0x10000002`
- `eFeature_Effects_SmartVolume` = `0x10000004`
- `eFeature_Effects_Crystalizer` = `0x10000008`
- `eFeature_Effects_GraphicEQ` = `0x10000010` (`Enable=0`, `PreampGain=1`, `Band0..9=2..11`, `ActivePreset=258`)
- `eFeature_Effects_XBass` = `0x10000020` (`Enable=0`, `Strength=1`, `Freq_Hz=2`)
- `eFeature_Effects_BassManagement` = `0x10000040`
- `eFeature_Effects_SimpleSurround` = `0x10000200`
- `eFeature_EfxMasterControl` = `0x60000001` (`SCOUTModeMasterOnOff=6`, `SBXMasterOnOff=7`, `SBXMasterOnOff_Features=8`)
- `eFeature_EffectsProfile` = `0x70000002`

## 4. Verified Live `ISoundCore` Probe Results (`ae7-sc-probe.txt`)
- In-process `CtxHdC64.dll` load + `BindHardware` succeeded on 64-bit Windows 11 (`Active Context: 1 [Standard]`, **20 features**).
- **`Processing Control` (`0x01000002`):** AE-7 does **not** expose params `7` (`DirectMode`) or `8` (`StereoDirectMode`). Instead, mode is encoded in `SpeakerConfig` (`param=0`):
  - `0x90000000` = `Direct Stereo` (`2ch 384 kHz`, `PhysicalSpeakerConfig=0x3`, `SizeSpeakerConfig=0x3`, `SBX/EQ/Scout` locked)
  - `0x80000000` = `DSP Mode` (`6ch 96 kHz`, `PhysicalSpeakerConfig=0x3F`, `SizeSpeakerConfig=0x08`, `SBX/EQ/Scout` unlocked)
- **`Device Control` (`0x01000001`):**
  - `SelectOutput` (`param=15`): `EnumMultiOutputs = [1, 0]`, `def=1`. **Verified on live hardware:** `0 = Headphones`, `1 = Speakers`!
  - `HPLoadSelect` (`param=16`, `0..4`, `cur=1`), `RetainHPLoadSetting` (`param=17`, `bool`, `cur=true`), `HPOutputSelect` (`param=19`, `0..1`), `DACFilterTypeSelect` (`param=21`, `0..10`, `cur=0`), `InternalLEDControl` (`param=29`, `bool`).
- **`EnumSpeakerConfig` (`0x01000002`, param `3`):** `0x0003F03F`, `0x00003003`, `0x10003003`, `0x80000000` (DSP Mode), `0x90000000` (Direct Stereo).
- **`Bass Management` (`0x10000040`):** returned `E_ACCESSDENIED (0x80070005)` while in `Direct Mode ON` (re-check in `DSP Mode`).
- **Stage 3 features confirmed present:** `CMSS3D Surround` (`0x10000001`), `Dialog Plus` (`0x10000002`), `Smart Volume` (`0x10000004`), `Crystalizer` (`0x10000008`), `GraphicEQ` (`0x10000010`, bands `-24..24 dB`, preamp `-12..12 dB`), `X-Bass` (`0x10000020`), `Speaker Enhancement` (`0x10000080`), `Speaker Calibrator` (`0x10000100`), `VIP` mic DSP (`0x20000001..0x20000040`), `DTSInteractive`/`DDLive`, `EfxMasterControl` (`0x60000001`, `SCOUT Mode Master OnOff = 6`).

## 5. `FxProperties` & Permissions
- `HKLM\...\MMDevices\Audio\Render\{9b238073-...}\FxProperties` and `Properties` both grant `BUILTIN\Users` inherited `QueryValues, SetValue`.
- Always prefer `ISoundCore` over raw registry writes so the Creative driver/APO executes the safe Win11 transition sequence.
