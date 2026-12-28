# Builds the Inno Setup 6 Windows x86-64 installer for sbx-command-win.
# Packages the clean staged portable files (static CRT, NO Creative binaries, NO debug symbols).
# Usage:
#   powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\package-installer.ps1
#   powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\package-installer.ps1 -SkipBuild

param(
    [switch]$SkipBuild,
    [switch]$SkipPortable
)

$ErrorActionPreference = 'Stop'

function Find-Iscc {
    $cmd = Get-Command 'ISCC.exe' -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }

    $bases = @(${env:ProgramFiles(x86)}, $env:ProgramFiles)
    if ($env:LOCALAPPDATA) {
        $bases += (Join-Path $env:LOCALAPPDATA 'Programs')
    }
    $candidates = @()
    foreach ($base in $bases) {
        if (-not $base) { continue }
        $candidates += (Join-Path $base 'Inno Setup 6\ISCC.exe')
        $candidates += (Join-Path $base 'Inno Setup 7\ISCC.exe')
    }
    foreach ($p in $candidates) {
        if ($p -and (Test-Path -LiteralPath $p)) { return $p }
    }
    return $null
}

$Root = Resolve-Path (Join-Path $PSScriptRoot '..')
$CargoToml = Join-Path $Root 'Cargo.toml'
$VersionLine = Select-String -Path $CargoToml -Pattern '^\s*version\s*=\s*"([^"]+)"' | Select-Object -First 1
if (-not $VersionLine) {
    throw "Could not determine workspace version from $CargoToml"
}
$Version = $VersionLine.Matches[0].Groups[1].Value

$DistRoot = Join-Path $Root 'dist'
$PortableName = "sbx-command-win-v$Version-win64-portable"
$StageDir = Join-Path $DistRoot $PortableName
$IssPath = Join-Path $Root 'installer\sbx-command-win.iss'

Push-Location $Root
try {
    $Iscc = Find-Iscc
    if (-not $Iscc) {
        Write-Error "Inno Setup compiler (ISCC.exe) not found. Install Inno Setup 6 first:`n  winget install --id JRSoftware.InnoSetup -e`nThen re-run .\scripts\package-installer.ps1"
        exit 1
    }

    if (-not $SkipPortable) {
        $portableArgs = @()
        if ($SkipBuild) { $portableArgs += '-SkipBuild' }
        & (Join-Path $PSScriptRoot 'package-portable.ps1') @portableArgs
    }

    foreach ($req in @('sbx-command-win.exe', 'README.md', 'LICENSE-MIT', 'LICENSE-APACHE', 'THIRD_PARTY_LICENSES.txt')) {
        $p = Join-Path $StageDir $req
        if (-not (Test-Path -LiteralPath $p)) {
            throw "Required staged file missing: $p (run package-portable.ps1 first)"
        }
    }

    $SetupName = "sbx-command-win-v$Version-win64-setup.exe"
    $SetupPath = Join-Path $DistRoot $SetupName
    if (Test-Path -LiteralPath $SetupPath) { Remove-Item -LiteralPath $SetupPath -Force }

    Write-Host "==> Compiling installer with $Iscc..."
    & $Iscc "/DAppVersion=$Version" "/DStageDir=$StageDir" $IssPath
    if ($LASTEXITCODE -ne 0) {
        throw "ISCC.exe failed with exit code $LASTEXITCODE"
    }
    if (-not (Test-Path -LiteralPath $SetupPath)) {
        throw "Expected installer was not created: $SetupPath"
    }

    $ExeHash = (Get-FileHash -LiteralPath (Join-Path $StageDir 'sbx-command-win.exe') -Algorithm SHA256).Hash
    $ZipName = "$PortableName.zip"
    $ZipPath = Join-Path $DistRoot $ZipName
    $SetupHash = (Get-FileHash -LiteralPath $SetupPath -Algorithm SHA256).Hash

    $Sums = @("$ExeHash  sbx-command-win.exe")
    if (Test-Path -LiteralPath $ZipPath) {
        $ZipHash = (Get-FileHash -LiteralPath $ZipPath -Algorithm SHA256).Hash
        $Sums += "$ZipHash  $ZipName"
    }
    $Sums += "$SetupHash  $SetupName"
    $Sums | Set-Content -LiteralPath (Join-Path $DistRoot 'SHA256SUMS.txt') -Encoding ascii

    $SetupMB = [Math]::Round((Get-Item -LiteralPath $SetupPath).Length / 1MB, 2)
    Write-Host ""
    Write-Host "=== Installer Ready ==="
    Write-Host "SETUP: $SetupPath ($SetupMB MB)"
    Write-Host "SHA256 (SETUP): $SetupHash"
} finally {
    Pop-Location
}
