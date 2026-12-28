# Changelog

All notable changes to `sbx-command-win` are documented in this file.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.3.7] - 2026-12-29

### Changed
- Set **`SBX Command`** as the user-facing display name in the window title, Start Menu / Desktop shortcuts, installer metadata, uninstall entry, `VERSIONINFO` (`FileDescription`, `ProductName`), tray tooltip, and winget `PackageName` (while keeping `sbx-command-win.exe`, `AppId`, install path, config directory, autostart key, and mutex unchanged for seamless upgrades).
- Added `[InstallDelete]` rules to `installer/sbx-command-win.iss` to remove old `sbx-command-win.lnk` shortcuts on upgrade.

## [0.3.6] - 2026-12-29

### Changed
- Moved the speaker icon in the bottom bar to the right of the **`Sound`** toggle, right beside the volume slider.

## [0.3.5] - 2026-12-29

### Fixed
- Fixed close button (`×`) exiting the app instead of minimizing to the system tray: `.window(win)` was previously chained after `.exit_on_close_request(false)` in `app/src/app.rs`, overwriting `exit_on_close_request` back to `true` even when `minimize_to_tray` was enabled and the tray was active. Explicitly set `exit_on_close_request: false` inside `build_window_settings()`, moved `.window(win)` before `.exit_on_close_request(false)`, and added a regression test.

## [0.3.4] - 2026-12-29

### Added
- **Full Open-Source Licensing & Compliance:**
  - Added full **`LICENSE-APACHE`** (`Apache-2.0`) alongside `LICENSE-MIT` to complete the `MIT OR Apache-2.0` dual license.
  - Added **`THIRD_PARTY_LICENSES.txt`** covering all Windows `x86_64-pc-windows-msvc` dependencies, manual notices (`dpi` `LICENSE-LIBM-MIT`, `harfrust`/`rustybuzz` Microsoft notice, `Unicode-3.0`, Feather/Lucide SVG icon attribution, `Iced-Icons.ttf` provenance note), and explicit `Apache-2.0` selection for `self_cell`.
  - Automated license verification and notice generation in CI/Release via `cargo-deny 0.22.3` (`deny.toml`) and `cargo-about 0.9.3 --features cli` (`about.toml`, `about.hbs`).
  - Updated `package-portable.ps1`, `package-installer.ps1`, and `installer/sbx-command-win.iss` to require and bundle `LICENSE-MIT`, `LICENSE-APACHE`, and `THIRD_PARTY_LICENSES.txt`.
- **About & Governance:**
  - Added a clickable **Third-Party Licenses** link and a 13-language non-affiliation & trademark disclaimer (Creative, Dolby, DTS/Xperi, ESS, Microsoft) to the **About** tab and expanded the disclaimer in `README.md`.
  - Added `CONTRIBUTING.md` (DCO v1.1 + GPL boundary policy with `termitll/sbx-command`), `SECURITY.md`, `CODE_OF_CONDUCT.md`, PR/issue templates, `SPDX-License-Identifier: MIT OR Apache-2.0` headers across all `.rs` files, and expanded `.gitignore`.

### Changed
- Populated `CompanyName`, `LegalCopyright`, and `VersionInfoCopyright` with neutral compatibility descriptions in `app/build.rs` and `installer/sbx-command-win.iss`.
- Replaced unit-test profile/EQ fixtures in `profiles/src/store.rs` and the fallback `Gaming` curve in `app/src/presets.rs` with synthetic data.
- Added attribution comments for Feather Icons (`MIT`) / Lucide (`ISC`) in `app/src/icons.rs`.

## [0.3.3] - 2026-12-28

### Added
- **No Supported Audio Card Dialog:** On Windows startup (without `--mock`), when no active supported Sound Blaster Render endpoint is found, a themed modal overlay (`stack` + `opaque`) now appears over the workspace while keeping the top header live for **Theme** and **Language** switching across all 13 locales.
  - Shows supported models, active `--device` filter (if set), and a scrollable list of detected Windows playback devices (`WinAe7Backend::list_unmatched_render_names`).
  - Provides **Retry** (re-probes and seamlessly attaches live hardware if found, with attempt counter on miss), **Demo Mode** (dismisses into the simulator without error clutter; footer **Refresh** still tries to attach real hardware), **Copy Diagnostics** (redacted report copied to clipboard), and **Exit**.
- Generalized `BackendError::DeviceNotFound` and `find_ae_endpoint` wording beyond `AE-7`.

### Fixed
- Prevented long header notices/errors from wrapping onto multiple lines (`Wrapping::None` + clipped left slot) and kept the header clean when the no-device dialog is visible.

## [0.3.2] - 2026-12-28

### Security
- **`REA-01` (High):** Eliminated script injection risk in `.github/workflows/release.yml` by passing `github.ref_name` through `env: TAG_NAME` with strict semver regex validation, and disabled `persist-credentials` in `actions/checkout` across both workflows.
- **`REA-02` (Medium):** Cached `uxtheme.dll` dark menu ordinals (`#135`/`#136`) once in `OnceLock` (eliminating repeated `LoadLibraryExW` calls) and gated them on Windows build `>= 19041`.
- **`REA-03` (Low):** Tightened URL allowlist to require an exact path boundary (`/`) with no control/whitespace chars; validated release tags and built release URLs locally instead of trusting `html_url`; handled prerelease semver ordering; moved the manual `WinHTTP` update check onto a background thread (`UpdateStatus::Checking`).
- **`REA-04` (Low):** Verified `CtxHdC64.dll` Authenticode signer subject (`Creative Technology` or `Microsoft Windows Hardware Compatibility` / WHQL) via `WTHelperProvDataFromStateData` + `CertGetNameStringW` (enabled `Win32_Security_Cryptography_Catalog` and `Win32_Security_Cryptography_Sip`).
- **`REA-05` (Low):** Added filename collision checks to `ImportProfile`, `SaveCustomEqPreset`, and `ImportEqPreset`; rejected `-` and switched `--probe-file` writes to `atomic_write` (eliminating TOCTOU).
- **`REA-06` (Low):** Pinned `innosetup` package version (`6.7.3`) in CI and release workflows.
- **`REA-07` (Info):** Removed unused `CTX_HDC64_SYSTEM_PATH` and stale example GUID comment; added `USERDOMAIN` and `>= 3` char threshold to `redact_sensitive`; checked top-level `"theme"` key via `serde_json::Value` during legacy migration; disallowed `/` and `\` in app rule exe names.

### Fixed
- Gated **`Bass Management`** to **`DSP Mode` + `Speakers`** with a 13-language notice on `Headphones` (replacing the live `0x80070005` driver error) and replaced the disabled crossover slider with a non-interactive `progress_bar`.
- Added state rollback (`committed_bm`, `committed_cal`, `committed_dm`) when the driver rejects `Bass Management`, `Speaker Calibrator`, or `Direct Monitor` writes.

## [0.3.1] - 2026-12-28

### Changed
- Moved **`Playback`** to the top of the sidebar navigation and made it the default landing tab.

### Fixed
- Centered the **`SBX Command`** header title symmetrically (`FillPortion(1)` / `Shrink` / `FillPortion(1)` with clipped left slot) so it stays dead-center at every window width and language.

## [0.3.0] - 2026-12-28

### Added
- **Dark/Light native Win32 tray context menu:** dynamically follows app/system theme (`System` / `Dark` / `Light`) via `uxtheme.dll` (`System32`, ordinals `#135`/`#136`, `WM_SET_THEME`) with localized menu items.
- **Extended `ISoundCore` hardware controls (all capability-gated):**
  - `Playback`: `SpeakerConfig` selector (`EnumSpeakerConfig`), **Device Control** card (`InternalLEDControl`, `HPJackMuteSpeaker`, `HPJackOptimizeHP`, `RetainHPLoadSetting`, `SpdifOutSourceSelect`, read-only `JackStatus`), and **SPDIF Encoders** (`DTS Interactive`, `Neo:PC`, `Dolby Digital Live`).
  - **`Recording` tab:** `CrystalVoice Master`, `Noise Reduction`, `AEC` (Auto Delay + ms), `Mic Smart Volume`, `VoiceFX`, 8-band `Mic EQ`, and `Direct Monitor` (6 inputs).
  - **`Calibration` tab:** `Bass Management` (crossover, Small Front/Center/Rear/Side, Sub Boost; locked in Direct Mode) and 8-channel `Speaker Calibrator` (`Level` ±20 dB, `Invert`, `Delay` 0–15 ms).
- **User EQ presets & Import/Export IO:** save/delete user EQ presets (`%AppData%\sbx-command-win\eq-presets\`), delete user SBX profiles, and Import/Export JSON via native Win32 Open/Save dialogs with symlink checks and atomic writes.
- **Customizable global hotkeys & per-app auto-profile rules:** edit all 6 shortcuts in UI (`Ctrl`/`Alt`/`Shift`/`Win` + `A–Z`/`0–9`/`F1–F12`), plus `game.exe → profile` foreground auto-switching (polled only when rules are active, restoring base profile on exit).
- **Manual update check (`About`):** zero-extra-crate native `WinHTTP` HTTPS check against GitHub Releases (click-only, no background telemetry).
- **Level 2 experimental card detection:** `Sound Blaster Z / Z SE / Zx / ZxR / Recon3D` (`--mock-model sbz|sbzse|sbzx|sbzxr|recon3d`).
- **Automation & packaging manifests:** `.github/workflows/release.yml` (automated `v*` tag release build & upload), `packaging/scoop/sbx-command-win.json`, and `packaging/winget/termitll.sbx-command-win.yaml`.

### Changed
- **Full 13-language localization (`i18n.rs`):** translated all tabs, banners, tray menu labels, and controls across `EN`, `DE`, `ES`, `FR`, `IT`, `ZH-CN`, `ZH-TW`, `JA`, `KO`, `PL`, `RU`, `NL`, and `PT-BR`.
- Replaced the ambiguous `Master` footer label with localized `Sound` / `Звук` and a speaker mute icon.

## [0.2.0] - 2026-12-27

### Added
- **Level 1 AE-series device support (`oem92.inf` `6.0.105.65`):** `CardModel` detection for **Sound Blaster AE-7** (hardware-verified) plus **AE-5 Plus**, **AE-5**, **AE-3**, **AE-9**, **AE-9PE**, and a generic `Sound Blaster` fallback (marked **experimental**), explicitly excluding `MSHDAudio` daughter codecs (`AE-9s`, `AE-9PEs`).
- **Dynamic `ISoundCore` capability probing (`DeviceCapabilities`):** probes `EnumFeatures`, `EnumParams`, and `EnumSpeakerConfig` (`0x90000000` for Direct Mode) at attach time; gates reads/writes and UI controls (footer, Playback, SBX, EQ) to match exposed hardware features; reports `Model:` and `Capabilities:` in `--probe` / `--probe-file`.
- **Multi-device enumeration & switching:** `enumerate_ae_endpoints()` / `list_ae_devices()` / `find_ae_endpoint(selector)` plus an inline card switcher in `Playback` when multiple supported endpoints are active.
- **New CLI flags:** `--list-devices`, `--device <id|model>`, and `--mock-model <code>` (`ae7`, `ae5plus`, `ae5`, `ae3`, `ae9`, `ae9pe`, `generic`).
- **Product-aware Creative preset discovery:** parameterized `creative_product_profile_dirs` / `creative_product_eq_dirs` using `CardModel::product_dirs()` with `AE7` fallback.
- **Dynamic sidebar device card:** shows active `model_name`, `ISoundCore` / `ISoundCore • Exp.` / `Read-only` / `Simulator` badge, and live `mode • CtxHdC64|Core Audio` line.

### Changed
- Updated `about_desc` across all 13 languages (and EN/RU `logs_desc`) from AE-7-only wording to the Sound Blaster AE-series.

## [0.1.2] - 2026-12-27

### Added
- **Unified `sbx-command` UI shell & styling:** `1120×740` window, dark/light palette tokens, branded `SOUND BLASTER AE-7` sidebar device card with live status badge, monochrome SVG navigation icons with `3 px` crimson active indicator, `2 px` crimson hero card accent strips, crimson sliders/togglers/buttons, and persistent bottom control bar (`Speakers`/`Headphones`, `Direct Mode`, `Master` mute, volume slider, `Refresh`).
- **`sbx-command`-style About & Log Collector tab:** metadata card (`Version`, `Interface`, `License`, clickable GitHub link via `ShellExecuteW`), interactive diagnostic collector (`Collect Logs`, native `GetSaveFileNameW` save dialog with atomic write & symlink protection, `Copy` via clipboard), and automatic redaction of `USERPROFILE`/`HOME`/`COMPUTERNAME`/`USERNAME`.
- **Full Theme & 13-language selectors:** `ThemePreference` (`System`/`Dark`/`Light` with Windows `AppsUseLightTheme` detection + live `theme_changes()`) and `LangPreference` (`System` via `LocaleName`/POSIX locale + all 13 `sbx-command` languages: `EN`, `DE`, `ES`, `FR`, `IT`, `ZH-CN`, `ZH-TW`, `JA`, `KO`, `PL`, `RU`, `NL`, `PT-BR`) using clipped inline drawers (no `pick_list` overlay glitches) and automatic migration from legacy `settings.json`.

### Changed
- Removed static `Ready` / `Готово` text from the left header slot (shown only for active notices or errors) and refined header right-side padding.
- Reordered navigation to match `sbx-command` (`SBX Acoustic Engine` default landing tab, `Equalizer`, `Playback`, `Tray & Hotkeys`, `About`).

## [0.1.1] - 2026-12-27

### Security
- `SEC-01`: Eliminated re-entrant `&mut TrayContext` aliasing UB in `tray_wnd_proc` (shared `&TrayContext`, `Cell<bool>`, cloned `Sender`/`Arc` across `TrackPopupMenu`).
- `SEC-02`: Hardened `CtxHdC64.dll` loading (`SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32)`, `GetSystemDirectoryW`, sorted DriverStore fallback skipping symlinks, `WinVerifyTrust` offline Authenticode verification, and `LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32`).
- `SEC-03`: Added `null` pointer check, `read_unaligned()`, and `cbSize >= 22` validation in `read_mix_format`; added `checked_mul` and zero-value checks in `compute_pcm_layout`/`build_extensible`.
- `SEC-04`: Ignored unauthenticated external `WM_CLOSE` in `tray_wnd_proc` (guarded by `shutdown_requested`), added `TrayController::is_alive()` recovery to show hidden windows if the tray exits unexpectedly, distinguished `CreateMutexW` errors from `ERROR_ALREADY_EXISTS` (`SingleInstanceResult`), and switched wakeup IPC to `RegisterWindowMessageW`.
- `SEC-05`: Added null checks and overflow/underflow-safe `try_update` (`checked_add`/`checked_sub` + `abort()`) in `CallbackObject` COM `IUnknown` methods.
- `SEC-06`: Bounded JSON reads (`read_json_bounded`, 1 MiB, regular non-symlink files only) and directory scans (`MAX_FILES_PER_DIR = 256`) across profiles, EQ presets, and settings.
- `SEC-07`: Rejected `NaN`/`Inf` floats in `set_param_float_in_ctx` and normalized profile/EQ/driver numeric fields with `finite_clamp`.
- `SEC-08`: Fixed `GetMessageW` error handling (`ret <= 0`), eliminated `HICON` leaks on tray shutdown (`DestroyIcon`), and added a 5 s timeout on `WinTrayHandle::spawn` readiness wait.
- `SEC-09`: Added Windows reserved-name/length/collision checks in `SaveCustomProfile`, atomic config/profile writes (`atomic_write`), strict `--probe-file` argument parsing, and symlink overwrite refusal.
- `SEC-10`: Marked `ComGuard` explicitly `!Send + !Sync` via `PhantomData<*const ()>`.
- `SEC-11`: Removed `where.exe` lookup from `app/build.rs`, added `--locked` to `scripts/package-portable.ps1`, and pinned `actions/checkout` (`v4.2.2`) and `actions/upload-artifact` (`v4.6.2`) to commit SHAs in CI.
- `SEC-12`: Removed hardcoded machine endpoint GUID from `core_audio.rs` and `model.rs` and documented `IPolicyConfig` assumptions. (Note: `Win32_Security` in `Cargo.toml` is **retained** because `CreateMutexW` in `windows 0.62.2` requires it.)
- Resolved all `cargo clippy --workspace --all-targets --locked -- -D warnings` lints.

## [0.1.0] - 2026-12-27

### Added
- **Pure-Rust workspace** (`core/` `sbx-win-core`, `profiles/` `sbx-win-profiles`, `app/` `sbx-command-win`) targeting `x86_64-pc-windows-msvc` with no .NET, WebView2/Electron, OpenGL, or custom kernel driver.
- **In-process Creative `ISoundCore` backend** loading `C:\WINDOWS\System32\CtxHdC64.dll` via `LoadLibraryExW` + `DllGetClassObject` (`CLSID_CtHdaMgr`) alongside Core Audio (`WASAPI`), bypassing the 32-bit-only `WOW6432Node` registration in `oem92.inf`.
- **Stage 2 hardware control & status:** active render endpoint display, `GetMixFormat` (`Hz` / `bit` / `ch`), true bit depth from `PKEY_AudioEngine_DeviceFormat`, volume, mute, live peak meter, safe `Direct Mode` ↔ `DSP Mode` switching (`SpeakerConfig` `0x90000000` / `0x80000000`), shared `Output` switching (`0 = Headphones`, `1 = Speakers`), `Headphone Gain (Xamp)` (`Low` / `Normal` / `High`), and `ESS SABRE DAC Filter` (`Fast` / `Slow` / `Minimum Phase`).
- **Audio Quality selector:** exclusive-mode probe (`IsFormatSupported`) and switching via `IPolicyConfig::SetDeviceFormat` (`16/24-in-32/32-bit` PCM; `44.1/48/88.2/96 kHz` in DSP, up to `192/384 kHz` in Direct Mode).
- **Stage 3 DSP, profiles, tray & hotkeys:**
  - `SBX Acoustic Engine` (`THXEfx Master OnOff`, `Surround`, `Crystalizer`, `X-Bass` + `XOver`, `Smart Volume` + mode, `Dialog+`) and `Scout Mode`.
  - `10-Band Graphic EQ` with smooth `tiny-skia` canvas curve (`-24..+24 dB`), preamp (`-12..+12 dB`), and read-only loading of Creative AE-7 EQ presets (`%ProgramData%` / `%LocalAppData%`).
  - Profile loader/saver compatible with AE-7 `Profiles\*.json` (nullable/empty name fallback to prettified ID) storing custom profiles under `%AppData%\sbx-command-win\profiles\`.
  - Live `IEventNotify` / `ICallback` push synchronization.
  - Native Win32 system tray (`Shell_NotifyIconW`), per-user autostart (`HKCU\...\Run`, no admin required, `--minimized`), global hotkeys (`Ctrl+Alt+D/O/S/M/P/W`), RU/EN localization, dark/light theme, and `--probe` / `--probe-file` / `--probe-mock` / `--mock` CLI flags.
- **Stage 4 portable & installer packaging:**
  - Static MSVC CRT (`-C target-feature=+crt-static` in `.cargo/config.toml`) with zero `VCRUNTIME140.dll` / UCRT runtime imports.
  - GUI subsystem (`windows_subsystem = "windows"`) in release builds, single-instance guard (`Local\sbx-command-win-single-instance`), embedded PE icon & `VERSIONINFO` (`app/build.rs`), and icon assets derived from `sbx-command.svg`.
  - `scripts/package-portable.ps1` (PE import + hygiene checks, portable ZIP, `SHA256SUMS.txt`).
  - `scripts/package-installer.ps1` + `installer/sbx-command-win.iss` (Inno Setup 6, EN/RU, per-user default with optional all-users dialog, Start Menu / optional Desktop shortcut, optional autostart, uninstall cleanup of `HKCU\...\Run`).

### Fixed
- Replaced `iced::widget::pick_list` overlays with inline `.clip(true)` searchable drawers and pill rows to eliminate `tiny-skia` scroll/text overlap glitches.
- `SBX Master (THX)` toggle now writes only `THXEfx Master OnOff` (`feat=0x60000001, param=2`) instead of rewriting all 13 SBX parameters; delta writes (`apply_sbx_settings_delta`) write `THXEfx Master OnOff` last; added `250 ms` `IEventNotify` debounce after local writes and cached `supported_qualities()` across SBX-only refreshes.
- Manual shortcut launches always open the window visibly even when `start_minimized` is enabled for autostart (`--minimized`), and launching a second instance wakes up the existing hidden tray window via `WM_SHOW_EXISTING`.
