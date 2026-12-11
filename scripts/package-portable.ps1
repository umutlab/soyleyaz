# Builds dist-release\Soyleyaz_<version>_portable_x64.zip from a finished release build:
#   powershell -File scripts/dev.ps1 npx tauri build
#   powershell -File scripts/package-portable.ps1
$ErrorActionPreference = 'Stop'

$root = Split-Path $PSScriptRoot
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'C:\dk' }
$exe = Join-Path $target 'release\Soyleyaz.exe'
if (-not (Test-Path $exe)) { throw "build first: $exe not found" }

$version = (Get-Content (Join-Path $root 'src-tauri\tauri.conf.json') -Raw | ConvertFrom-Json).version
$out = Join-Path $root 'release'
$stage = Join-Path $out "Soyleyaz_portable_stage_$PID"
New-Item -ItemType Directory -Force $stage | Out-Null
try {
    Copy-Item $exe, (Join-Path $root 'LICENSE') $stage
    # Its presence switches the app to keep everything in .\data
    Set-Content (Join-Path $stage 'portable.flag') 'Settings and models are stored in the data folder next to this file.'
    $zip = Join-Path $out "Soyleyaz_${version}_portable_x64.zip"
    Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip -Force
    $setup = Join-Path $target "release\bundle\nsis\Soyleyaz_${version}_x64-setup.exe"
    if (-not (Test-Path $setup)) { throw "installer missing: $setup" }
    Copy-Item $setup $out -Force
    Write-Host "release files are in $out"
}
finally {
    Remove-Item $stage -Recurse -Force
}
