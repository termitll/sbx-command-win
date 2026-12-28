; Inno Setup 6 installer script for sbx-command-win (independent audio controller compatible with Sound Blaster AE-series).
; Packages ONLY sbx-command-win.exe (static CRT, no external runtimes), README.md, LICENSE-MIT, LICENSE-APACHE, and THIRD_PARTY_LICENSES.txt.
; NO proprietary Creative binaries are ever bundled.
;
; Build via:
;   powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\package-installer.ps1

#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif

#ifndef StageDir
  #define StageDir "..\dist\sbx-command-win-v" + AppVersion + "-win64-portable"
#endif

[Setup]
AppId={{8E5F4B2C-6F1A-4D7E-9A3B-5C1D2E4F6A7B}
AppName=SBX Command
AppVersion={#AppVersion}
AppVerName=SBX Command {#AppVersion}
AppPublisher=termitll / sbx-command-win contributors
DefaultDirName={autopf}\sbx-command-win
DefaultGroupName=SBX Command
DisableProgramGroupPage=yes
LicenseFile=..\LICENSE-MIT
OutputDir=..\dist
OutputBaseFilename=sbx-command-win-v{#AppVersion}-win64-setup
SetupIconFile=..\app\assets\sbx-command-win.ico
UninstallDisplayIcon={app}\sbx-command-win.exe
UninstallDisplayName=SBX Command {#AppVersion}
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
AppMutex=Local\sbx-command-win-single-instance
CloseApplications=yes
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
VersionInfoVersion={#AppVersion}.0
VersionInfoProductName=SBX Command
VersionInfoCopyright=Copyright (c) 2026 termitll and sbx-command-win contributors. MIT OR Apache-2.0.
VersionInfoDescription=SBX Command Setup (Independent audio controller compatible with Sound Blaster AE-series)

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"

[CustomMessages]
english.TaskAutostart=Start automatically with Windows (minimized to tray)
russian.TaskAutostart=Запускать автоматически вместе с Windows (свёрнутым в трей)
english.LaunchAfter=Launch SBX Command
russian.LaunchAfter=Запустить SBX Command

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "autostart"; Description: "{cm:TaskAutostart}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#StageDir}\sbx-command-win.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\LICENSE-MIT"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\LICENSE-APACHE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\THIRD_PARTY_LICENSES.txt"; DestDir: "{app}"; Flags: ignoreversion

[InstallDelete]
Type: files; Name: "{autoprograms}\sbx-command-win.lnk"
Type: files; Name: "{autodesktop}\sbx-command-win.lnk"

[Icons]
Name: "{autoprograms}\SBX Command"; Filename: "{app}\sbx-command-win.exe"; IconFilename: "{app}\sbx-command-win.exe"
Name: "{autodesktop}\SBX Command"; Filename: "{app}\sbx-command-win.exe"; IconFilename: "{app}\sbx-command-win.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "sbx-command-win"; ValueData: """{app}\sbx-command-win.exe"" --minimized"; Flags: uninsdeletevalue; Tasks: autostart

[Run]
Filename: "{app}\sbx-command-win.exe"; Description: "{cm:LaunchAfter}"; Flags: nowait postinstall skipifsilent

[Code]
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  // Also remove HKCU autostart if the user enabled it later from inside the app GUI.
  if CurUninstallStep = usUninstall then
  begin
    RegDeleteValue(HKEY_CURRENT_USER, 'Software\Microsoft\Windows\CurrentVersion\Run', 'sbx-command-win');
  end;
end;
