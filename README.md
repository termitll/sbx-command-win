# sbx-command-win

Lightweight pure-Rust control app for the **official signed Creative Sound Blaster AE-series driver** (`oem92.inf` `6.0.105.65`, `CtxHda.sys` + `CtxHdC64.dll`) on **Windows 11 (`x86_64-pc-windows-msvc`)**.

- **Supported devices (Level 1):** **AE-7** (hardware-verified); **AE-5 Plus**, **AE-5**, **AE-3**, **AE-9**, **AE-9PE**, and generic `Sound Blaster` fallback (experimental; `AE-9s`/`AE-9PEs` `MSHDAudio` codecs excluded). Dynamic `ISoundCore` capability probing gates UI controls automatically.
- No custom kernel driver required.
- No .NET Runtime, no WebView2 / Electron, no OpenGL (`iced 0.14` + `tiny-skia`).
- Loads `C:\WINDOWS\System32\CtxHdC64.dll` directly in-process via `DllGetClassObject` (`CLSID_CtHdaMgr` / `ISoundCore`) because `oem92.inf` registers `CtHdaMgr` only in 32-bit `WOW6432Node`.
- No proprietary Creative binaries or raw registry dumps are stored in this repository.

## Workspace Layout
- `core/` (`sbx-win-core`) — state model, verified GUIDs/`FxProperties` keys, `Ae7Backend` trait, `MockBackend`, and Windows `Core Audio` + `CtxHdC64.dll` (`ISoundCore`) backend.
- `profiles/` (`sbx-win-profiles`) — serde schema & loader/saver compatible with AE-7 `Profiles\*.json` and `Presets\EQ\*.json` (reads Creative's installed presets read-only from `%ProgramData%` / `%LocalAppData%`).
- `app/` (`sbx-command-win`) — MVP GUI (`iced 0.14` + `tiny-skia`) and `--probe` CLI.

## Commands
Run unit tests / Linux mock check:
```bash
cargo test --workspace
cargo run -p sbx-command-win -- --mock
cargo run -p sbx-command-win -- --mock-model ae5plus
cargo run -p sbx-command-win -- --list-devices
cargo run -p sbx-command-win -- --probe-mock
```

Build, probe, and package on Windows 11 (`x86_64-pc-windows-msvc` with VS Build Tools + Windows 11 SDK):
```powershell
rustup target add x86_64-pc-windows-msvc
# Portable ZIP (static MSVC CRT via .cargo/config.toml, PE import check included):
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\package-portable.ps1
# Installer EXE (requires Inno Setup 6: winget install --id JRSoftware.InnoSetup -e):
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\package-installer.ps1
```
Run the probe report from the GUI release executable:
```powershell
Start-Process -Wait .\target\x86_64-pc-windows-msvc\release\sbx-command-win.exe -ArgumentList '--probe-file','.\ae7-sc-probe.txt'
```
Additional CLI flags: `--list-devices`, `--device <id|model>`, `--mock-model <code>` (`ae7`, `ae5plus`, `ae5`, `ae3`, `ae9`, `ae9pe`, `generic`).

## Features
- **SBX & Scout Mode:** `THXEfx Master OnOff`, `Scout Mode`, `Surround`, `Crystalizer`, `X-Bass` (+ `XOver`), `Smart Volume` (`Normal`/`Loud`/`Night`), `Dialog+`.
- **10-Band Graphic EQ:** live smooth `tiny-skia` canvas curve, preamp (`±12 dB`), 10 vertical sliders (`±24 dB`), read-only loading of Creative AE-7 EQ presets (`%ProgramData%` / `%LocalAppData%`).
- **Profiles & Audio Quality:** reads Creative AE-7 JSON profiles (`%ProgramData%` / `%LocalAppData%`), saves custom profiles to `%AppData%\sbx-command-win\profiles\*.json`, inline searchable selectors (no `pick_list` overlay clipping bugs), `Bit Depth` / `Sample Rate` switching via `IPolicyConfig::SetDeviceFormat`.
- **System Tray, Autostart & Global Hotkeys:** zero-extra-crate Win32 `Shell_NotifyIconW`, `HKCU\...\Run` (no admin required), `RegisterHotKey` (`Ctrl+Alt+D/O/S/M/P/W`), `--minimized`, live `IEventNotify` push sync.
- **Portable Windows Release & Installer:**
  - `windows_subsystem = "windows"` in release builds (no console window flash; use `--probe-file <path>` for CLI probes).
  - Single-instance guard (`Local\sbx-command-win-single-instance` mutex; bypassed for `--probe` / `--probe-file` / `--probe-mock` / `--help`); launching again without `--minimized` brings the existing tray window to the front.
  - Embedded window, tray, and PE executable icon (`app/assets/sbx-command-win.ico`, `icon32.rgba`, `icon32.png`, derived from `app/assets/sbx-command.svg`) plus PE `VERSIONINFO` compiled via `app/build.rs` when `rc.exe` is available.
  - Release optimization (`opt-level = 3`, `lto = "thin"`, `codegen-units = 1`, `strip = "symbols"`).
  - Static MSVC CRT (`-C target-feature=+crt-static` in `.cargo/config.toml`): no `VCRUNTIME140.dll` / VC++ Redistributable required on clean Windows 11 machines.
  - `scripts/package-portable.ps1` produces `dist\sbx-command-win-v<ver>-win64-portable.zip` (`.exe`, `README.md`, `LICENSE-MIT`) with PE import & hygiene checks.
  - `scripts/package-installer.ps1` + `installer/sbx-command-win.iss` (Inno Setup 6, EN/RU, per-user by default with optional all-users dialog, Start Menu / optional Desktop shortcut, optional autostart matching `HKCU\...\Run`, uninstall cleanup) produces `dist\sbx-command-win-v<ver>-win64-setup.exe`.
  - `dist\SHA256SUMS.txt` tracks SHA-256 hashes for all generated artifacts.

See [docs/win11-ae7-findings.md](docs/win11-ae7-findings.md) for verified driver/COM notes and [CHANGELOG.md](CHANGELOG.md) for release history.
