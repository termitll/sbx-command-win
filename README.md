<div align="center">

# Unofficial Windows 11 Control Center for Creative Sound Blaster

**Lightweight pure-Rust `sbx-command-win` (`iced 0.14` + `tiny-skia`, static MSVC CRT, zero .NET / WebView2 / OpenGL dependencies) for Creative Sound Blaster AE-7, AE-5 / AE-5 Plus, AE-3, AE-9, and AE-9PE (`x86_64-pc-windows-msvc`)**

[![Rust](https://img.shields.io/badge/Rust-2024%20Edition%20(100%25%20Pure%20Rust)-orange?logo=rust)](https://www.rust-lang.org/)
[![UI](https://img.shields.io/badge/UI-iced%200.14%20%2B%20tiny--skia-e63242)](https://iced.rs/)
[![Audio](https://img.shields.io/badge/Windows%2011-Core%20Audio%20%2B%20CtxHdC64-red)](#architecture)
[![License: MIT / Apache-2.0](https://img.shields.io/badge/License-MIT%20%2F%20Apache--2.0-blue.svg)](#license)
[![Discord](https://img.shields.io/discord/1586744026235801793?logo=discord&logoColor=white&label=Discord&color=5865F2)](https://discord.gg/YYwXqnzYE4)

<br/>

<img src="docs/screenshot.png" alt="sbx-command-win pure-Rust iced UI showing Sound Blaster AE-7 Playback view" width="860" />
<br/>
<sub><b>Native Pure-Rust Windows 11 UI (<code>sbx-command-win</code> on <code>iced 0.14</code> + <code>tiny-skia</code>, connected to live AE-7 via <code>ISoundCore</code>)</b></sub>

</div>

---

## Architecture

```mermaid
flowchart LR
    UI["iced 0.14 UI (tiny-skia CPU, tray & hotkeys)"] --> Core["sbx-win-core (Ae7Backend trait, DeviceCapabilities)"]
    Profiles["sbx-win-profiles (AE JSON presets & atomic writes)"] --> UI
    Core -->|"WASAPI / IPropertyStore / IPolicyConfig"| CoreAudio["Windows Core Audio (Volume, Mute, Peak, Format)"]
    Core -->|"In-process DllGetClassObject (Authenticode-checked)"| SoundCore["CtxHdC64.dll ISoundCore + IEventNotify"]
    SoundCore --> Driver["Signed Creative Driver (oem92.inf / CtxHda.sys)"]
    Core -->|"Offline Simulation (--mock / --mock-model)"| Mock["MockBackend"]
```

---

## Overview
**`sbx-command-win`** is a lightweight companion / replacement for Creative Sound Blaster Command on **Windows 11 (`x86_64-pc-windows-msvc`)** that operates directly on top of the **official signed Creative driver stack** (`CtxHda.sys` + `CtxHdC64.dll`):
- **No custom kernel driver required.**
- **No .NET Runtime, no WebView2 / Electron, no OpenGL, and no VC++ Redistributable** (static MSVC CRT via `+crt-static`).
- **In-process 64-bit `ISoundCore` COM binding:** loads `C:\WINDOWS\System32\CtxHdC64.dll` directly via `LoadLibraryExW` + `WinVerifyTrust` + `DllGetClassObject` (`CLSID_CtHdaMgr`), bypassing the 32-bit-only `WOW6432Node` registration in `oem92.inf`.
- **Clean repository hygiene:** no proprietary Creative binaries or raw registry dumps are stored or bundled.

## Supported Cards (Creative `oem92.inf` `6.0.105.65` AE-Series)
| Card Model | PCI / HDA Subsystem | Status | Notes & Adaptive Controls |
| :--- | :--- | :--- | :--- |
| **Sound Blaster AE-7** | `0x0081` | **Verified** | Verified live on Windows 11 26H2: `Direct Mode`, `Output`, `Xamp` gain, `ESS SABRE` DAC filter, `Audio Quality` (`384 kHz`), `SBX`, `Scout Mode`, `10-band EQ`, `IEventNotify` |
| **Sound BlasterX AE-5 Plus** | `0x0191` | Experimental | Shares `oem92.inf` (`SoundCore3D.NTAMD64`); controls gated dynamically via `ISoundCore` capability probing |
| **Sound BlasterX AE-5** | `0x0051` | Experimental | Shares `oem92.inf`; controls gated dynamically via `ISoundCore` capability probing |
| **Sound BlasterX AE-3** | `0x0061` | Experimental | Shares `oem92.inf`; controls gated dynamically via `ISoundCore` capability probing |
| **Sound Blaster AE-9** | `0x0071` | Experimental | Shares `oem92.inf`; `MSHDAudio` daughter codec `AE-9s` (`0x0072`) is excluded |
| **Sound Blaster AE-9PE** | `0x0073` | Experimental | Shares `oem92.inf`; `MSHDAudio` daughter codec `AE-9PEs` (`0x0074`) is excluded |
| **Sound Blaster (Generic)** | Name fallback | Experimental | Ranked after explicit AE-series models; read-only Core Audio fallback if `ISoundCore` is unavailable |

> Offline UI/profile simulation works for any supported model via `--mock-model ae7|ae5plus|ae5|ae3|ae9|ae9pe|sbz|sbzse|sbzx|sbzxr|recon3d|generic`. Level 2 Z-series / Recon3D detection is included as experimental pending live `--probe-file` reports.

## Key Features
- **Native Pure-Rust UI (`iced 0.14` + `tiny-skia`)**:
  - **Theme Switcher & Dark Tray Menu:** `System` (follows Windows `AppsUseLightTheme` with live change detection), `Dark`, and `Light` modes — synced to the 10-band EQ curve and the native Win32 tray popup menu (`uxtheme.dll`).
  - **Full 13-Language Localization:** all tabs, banners, footer, and tray menu items translated across **System** plus **English**, **Deutsch**, **Español**, **Français**, **Italiano**, **简体中文**, **繁體中文**, **日本語**, **한국어**, **Polski**, **Русский**, **Nederlands**, and **Português**.
  - **Dynamic Capability Gating & Multi-Device Switching:** probes `EnumFeatures`, `EnumParams`, and `EnumSpeakerConfig` (`0x90000000`) at attach time; disables unsupported controls gracefully and displays an inline device switcher in `Playback` when multiple supported endpoints are active.
  - **Inline Searchable Drawers:** avoids `pick_list` overlay scrolling artifacts under `tiny-skia`.
- **SBX Acoustic Engine & Scout Mode:** `THXEfx Master OnOff` (single-param delta-safe toggle with `250 ms` `IEventNotify` debounce), `Scout Mode`, `Surround`, `Crystalizer`, `X-Bass` (+ `XOver`), `Smart Volume` (`Normal` / `Loud` / `Night`), `Dialog+`.
- **10-Band Graphic Equalizer:** live smooth `tiny-skia` response curve, preamp (`±12 dB`), 10 vertical sliders (`±24 dB`), read-only Creative EQ presets, user EQ preset save/delete (`%AppData%\sbx-command-win\eq-presets\`), and JSON Import/Export.
- **Playback, Device Control & Encoders:** active render endpoint status, live peak meter, `SpeakerConfig`, `Direct Mode` ↔ `DSP Mode`, `Speakers` ↔ `Headphones`, `Headphone Gain (Xamp)`, `ESS SABRE DAC Filter`, `Audio Quality` (`IPolicyConfig::SetDeviceFormat`), `Device Control` (`LED`, `HPJackMuteSpeaker`, `HPJackOptimizeHP`, `RetainHPLoadSetting`, `SpdifOutSourceSelect`, read-only `JackStatus`), `DTS Interactive` (`Neo:PC`), and `Dolby Digital Live`.
- **Recording (`CrystalVoice`) & Calibration:** `CrystalVoice Master`, `Noise Reduction`, `AEC`, `Mic Smart Volume`, `VoiceFX`, 8-band `Mic EQ`, 6-input `Direct Monitor`, `Bass Management`, and 8-channel `Speaker Calibrator` (`Level`, `Invert`, `Delay`).
- **Profiles, Auto-Rules & Tray:** Creative JSON profile loader/saver with user delete + Import/Export, per-app `.exe` auto-profile rules, customizable global hotkeys (`Ctrl`/`Alt`/`Shift`/`Win` + `A–Z`/`0–9`/`F1–F12`), `HKCU\...\Run` autostart, single-instance guard, and live `IEventNotify` push sync.
- **About, Update Check & Diagnostic Log Collector:** manual click-only `WinHTTP` GitHub Releases check (no background telemetry) and redacted diagnostic collector with clipboard copy and native save dialog.

## Quick Start (Prebuilt Releases)
Download the latest Windows 11 `x64` artifacts from [GitHub Releases](https://github.com/termitll/sbx-command-win/releases/latest):
- **`sbx-command-win-v0.3.4-win64-setup.exe`** — Inno Setup 6 installer (EN/RU, per-user default with optional all-users dialog, Start Menu / optional Desktop shortcut, optional autostart, clean uninstall).
- **`sbx-command-win-v0.3.4-win64-portable.zip`** — portable `.exe` + `README.md` + `LICENSE-MIT` + `LICENSE-APACHE` + `THIRD_PARTY_LICENSES.txt` (static CRT, no installation required).
- **`SHA256SUMS.txt`** — SHA-256 checksums for the installer, portable ZIP, and unpacked executable.

### CLI Flags & Diagnostics
Release builds use `windows_subsystem = "windows"` (no console flash), so use `--probe-file <path>` when running hardware probes:
```powershell
# List discovered Sound Blaster render endpoints
Start-Process -Wait .\sbx-command-win.exe -ArgumentList '--list-devices'

# Write a read-only Core Audio + CtxHdC64 ISoundCore probe report
Start-Process -Wait .\sbx-command-win.exe -ArgumentList '--probe-file','.\ae7-sc-probe.txt'

# Target a specific card or preview an experimental model offline
.\sbx-command-win.exe --device ae7
.\sbx-command-win.exe --mock-model ae5plus
.\sbx-command-win.exe --minimized
```

Available flags: `--mock`, `--mock-model <code>`, `--list-devices`, `--device <id|model>`, `--minimized`, `--probe`, `--probe-file <path>`, `--probe-mock`, `--help`.

## Build & Package (Windows 11)
Requires Rust with `x86_64-pc-windows-msvc`, Visual Studio Build Tools, and Windows 11 SDK (plus Inno Setup 6 for the installer):
```powershell
rustup target add x86_64-pc-windows-msvc
cargo test --workspace --locked

# Portable ZIP (static MSVC CRT via .cargo/config.toml, PE import & hygiene checks):
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\package-portable.ps1

# Installer EXE (winget install --id JRSoftware.InnoSetup -e):
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\package-installer.ps1
```

Linux / hardware-free checks:
```bash
cargo test --workspace --locked
cargo run -p sbx-command-win -- --mock
cargo run -p sbx-command-win -- --mock-model ae5plus
cargo run -p sbx-command-win -- --list-devices
cargo run -p sbx-command-win -- --probe-mock
```

## Repository Structure
- `core/` (`sbx-win-core`) — state model, `CardModel` & `DeviceCapabilities`, verified GUIDs/`FxProperties` keys, `Ae7Backend` trait, `MockBackend`, and Windows `Core Audio` + `CtxHdC64.dll` (`ISoundCore`) backend
- `profiles/` (`sbx-win-profiles`) — serde schema, bounded reads, atomic writes, and product-aware loader/saver for Creative `Profiles\*.json` and `Presets\EQ\*.json`
- `app/` (`sbx-command-win`) — `iced 0.14` + `tiny-skia` GUI, 13-language catalog, Win32 tray/hotkeys/autostart, log collector, PE icon/`VERSIONINFO` (`build.rs`), and CLI entrypoint
- `docs/` — UI screenshot ([`docs/screenshot.png`](docs/screenshot.png)) and verified driver/COM notes ([`docs/win11-ae7-findings.md`](docs/win11-ae7-findings.md))
- `installer/` & `scripts/` — Inno Setup 6 installer script (`sbx-command-win.iss`), `package-portable.ps1`, and `package-installer.ps1`
- `.cargo/` & `.github/` — static MSVC CRT config and SHA-pinned GitHub Actions CI

See [CHANGELOG.md](CHANGELOG.md) for release history.

## License
Licensed under `MIT OR Apache-2.0` (see [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE)). Third-party crate, font, and icon notices are listed in [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt).

---

**Disclaimer:** Unofficial, independent open-source project (`sbx-command-win`). Not affiliated with, endorsed by, or sponsored by Creative Technology Ltd., Dolby Laboratories, Inc., DTS, Inc. (Xperi), ESS Technology, Inc., or Microsoft Corporation. Sound Blaster, SBX, Scout Mode, CrystalVoice, Crystalizer, Smart Volume, and Dialog+ are trademarks or registered trademarks of Creative Technology Ltd. Dolby Digital Live is a trademark of Dolby Laboratories. DTS, DTS Interactive, and Neo:PC are trademarks of DTS, Inc. ESS SABRE is a trademark of ESS Technology, Inc. Windows is a trademark of Microsoft Corporation. All product names are used solely for compatibility identification.
