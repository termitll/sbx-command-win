# Builds and packages a clean portable Windows x86-64 release archive for sbx-command-win.
# Built with static MSVC CRT (+crt-static via .cargo/config.toml), NO Creative binaries,
# NO debug symbols, and NO external runtimes.
# Usage:
#   powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\package-portable.ps1
#   powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\package-portable.ps1 -SkipBuild

param(
    [switch]$SkipBuild
)

$ErrorActionPreference = 'Stop'

function Get-PeMetadata {
    param([string]$Path)

    $bytes = [System.IO.File]::ReadAllBytes($Path)
    if ($bytes.Length -lt 0x40) { throw "Invalid PE file (too small): $Path" }
    $peOff = [BitConverter]::ToUInt32($bytes, 0x3C)
    if ($peOff + 24 + 128 -gt $bytes.Length) { throw "Invalid PE header offset in $Path" }
    if ($bytes[$peOff] -ne 0x50 -or $bytes[$peOff + 1] -ne 0x45 -or $bytes[$peOff + 2] -ne 0 -or $bytes[$peOff + 3] -ne 0) {
        throw "Missing PE signature in $Path"
    }

    $numSections = [BitConverter]::ToUInt16($bytes, $peOff + 6)
    $optSize = [BitConverter]::ToUInt16($bytes, $peOff + 20)
    $opt = $peOff + 24
    $magic = [BitConverter]::ToUInt16($bytes, $opt)
    if ($magic -ne 0x20B) { throw "Expected PE32+ (x86-64), got magic 0x$($magic.ToString('X'))" }

    $subsystem = [BitConverter]::ToUInt16($bytes, $opt + 68)
    $impRva = [BitConverter]::ToUInt32($bytes, $opt + 112 + 8)
    $rsrcSize = [BitConverter]::ToUInt32($bytes, $opt + 112 + 2 * 8 + 4)

    $sections = @()
    $secTable = $opt + $optSize
    for ($i = 0; $i -lt $numSections; $i++) {
        $so = $secTable + ($i * 40)
        $vs = [BitConverter]::ToUInt32($bytes, $so + 8)
        $vrva = [BitConverter]::ToUInt32($bytes, $so + 12)
        $rs = [BitConverter]::ToUInt32($bytes, $so + 16)
        $rptr = [BitConverter]::ToUInt32($bytes, $so + 20)
        $span = [Math]::Max($vs, $rs)
        $sections += [PSCustomObject]@{ Rva = $vrva; Span = $span; RawPtr = $rptr }
    }

    $rvaToOff = {
        param([uint32]$Rva)
        foreach ($s in $sections) {
            if ($Rva -ge $s.Rva -and $Rva -lt ($s.Rva + $s.Span)) {
                return [int]($s.RawPtr + ($Rva - $s.Rva))
            }
        }
        return -1
    }

    $imports = @()
    if ($impRva -ne 0) {
        $ioff = & $rvaToOff $impRva
        while ($ioff -ge 0 -and ($ioff + 20) -le $bytes.Length) {
            $nameRva = [BitConverter]::ToUInt32($bytes, $ioff + 12)
            if ($nameRva -eq 0) { break }
            $noff = & $rvaToOff $nameRva
            if ($noff -ge 0) {
                $end = $noff
                while ($end -lt $bytes.Length -and $bytes[$end] -ne 0) { $end++ }
                $imports += [System.Text.Encoding]::ASCII.GetString($bytes, $noff, $end - $noff)
            }
            $ioff += 20
        }
    }

    return [PSCustomObject]@{
        Subsystem = $subsystem
        RsrcSize  = $rsrcSize
        Imports   = $imports
    }
}

$Root = Resolve-Path (Join-Path $PSScriptRoot '..')
$CargoToml = Join-Path $Root 'Cargo.toml'
$VersionLine = Select-String -Path $CargoToml -Pattern '^\s*version\s*=\s*"([^"]+)"' | Select-Object -First 1
if (-not $VersionLine) {
    throw "Could not determine workspace version from $CargoToml"
}
$Version = $VersionLine.Matches[0].Groups[1].Value

Push-Location $Root
try {
    if (-not $SkipBuild) {
        Write-Host "==> Building release binary (x86_64-pc-windows-msvc, static CRT)..."
        cargo build --release --target x86_64-pc-windows-msvc --locked
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build failed with exit code $LASTEXITCODE"
        }
    }

    $ExePath = Join-Path $Root 'target\x86_64-pc-windows-msvc\release\sbx-command-win.exe'
    if (-not (Test-Path -LiteralPath $ExePath)) {
        throw "Release executable not found: $ExePath"
    }

    $pe = Get-PeMetadata -Path $ExePath
    Write-Host "==> PE check: subsystem=$($pe.Subsystem) (2=GUI), rsrc=$($pe.RsrcSize) B"
    Write-Host "==> Imports: $($pe.Imports -join ', ')"
    $dynamicCrt = $pe.Imports | Where-Object { $_ -match '^(vcruntime|msvcp)' }
    if ($dynamicCrt) {
        throw "Dynamic MSVC runtime import(s) found despite +crt-static: $($dynamicCrt -join ', ')"
    }
    $dynamicUcrt = $pe.Imports | Where-Object { $_ -match '^(ucrtbase|api-ms-win-crt)' }
    if ($dynamicUcrt) {
        Write-Warning "Dynamic UCRT import(s) present: $($dynamicUcrt -join ', ')"
    }

    $PkgName = "sbx-command-win-v$Version-win64-portable"
    $DistRoot = Join-Path $Root 'dist'
    $StageDir = Join-Path $DistRoot $PkgName
    $ZipPath = Join-Path $DistRoot "$PkgName.zip"

    if (Test-Path -LiteralPath $StageDir) { Remove-Item -LiteralPath $StageDir -Recurse -Force }
    if (Test-Path -LiteralPath $ZipPath) { Remove-Item -LiteralPath $ZipPath -Force }
    New-Item -ItemType Directory -Path $StageDir -Force | Out-Null

    Copy-Item -LiteralPath $ExePath -Destination (Join-Path $StageDir 'sbx-command-win.exe')
    Copy-Item -LiteralPath (Join-Path $Root 'README.md') -Destination (Join-Path $StageDir 'README.md')
    foreach ($legalFile in @('LICENSE-MIT', 'LICENSE-APACHE', 'THIRD_PARTY_LICENSES.txt')) {
        $legalPath = Join-Path $Root $legalFile
        if (-not (Test-Path -LiteralPath $legalPath)) {
            throw "Required legal notice file missing: $legalPath"
        }
        Copy-Item -LiteralPath $legalPath -Destination (Join-Path $StageDir $legalFile)
    }

    # Hygiene check: ensure no proprietary Creative files or debug artifacts leaked into dist/.
    $Forbidden = Get-ChildItem -LiteralPath $StageDir -Recurse -File | Where-Object {
        $_.Extension -in @('.sys', '.dll', '.hda', '.pdb', '.cat', '.pnf', '.reg', '.dmp')
    }
    if ($Forbidden) {
        throw "Forbidden file(s) detected in staging directory: $($Forbidden.FullName -join ', ')"
    }

    $ExeHash = (Get-FileHash -LiteralPath (Join-Path $StageDir 'sbx-command-win.exe') -Algorithm SHA256).Hash
    Compress-Archive -Path $StageDir -DestinationPath $ZipPath -CompressionLevel Optimal
    $ZipHash = (Get-FileHash -LiteralPath $ZipPath -Algorithm SHA256).Hash

    $Sums = @(
        "$ExeHash  sbx-command-win.exe"
        "$ZipHash  $PkgName.zip"
    )
    $SetupName = "sbx-command-win-v$Version-win64-setup.exe"
    $SetupPath = Join-Path $DistRoot $SetupName
    if (Test-Path -LiteralPath $SetupPath) {
        $SetupHash = (Get-FileHash -LiteralPath $SetupPath -Algorithm SHA256).Hash
        $Sums += "$SetupHash  $SetupName"
    }
    $Sums | Set-Content -LiteralPath (Join-Path $DistRoot 'SHA256SUMS.txt') -Encoding ascii

    $ExeMB = [Math]::Round((Get-Item -LiteralPath $ExePath).Length / 1MB, 2)
    $ZipMB = [Math]::Round((Get-Item -LiteralPath $ZipPath).Length / 1MB, 2)

    Write-Host ""
    Write-Host "=== Portable Release Ready (Static CRT) ==="
    Write-Host "EXE : $StageDir\sbx-command-win.exe ($ExeMB MB)"
    Write-Host "ZIP : $ZipPath ($ZipMB MB)"
    Write-Host "SHA256 (EXE): $ExeHash"
    Write-Host "SHA256 (ZIP): $ZipHash"
} finally {
    Pop-Location
}
