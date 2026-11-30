# CDY_BOPOMOFO
# Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
# Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)
#
# Builds the release DLL, stages everything install.ps1 needs into one local folder,
# and checks the staged DLL by loading it (tsf/tests/dll.rs with CDY_DLL set).
#
#   powershell -ExecutionPolicy Bypass -File install\build.ps1 [-OutDir <folder>]
#
# Cargo's target folder must be on a local disk (programs on a network drive cannot run);
# it defaults to %LOCALAPPDATA%\CDY_BOPOMOFO\target unless CARGO_TARGET_DIR is set.

param(
    [string] $OutDir = (Join-Path $env:LOCALAPPDATA 'CDY_BOPOMOFO\stage')
)

$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$manifest = Join-Path $repo 'Cargo.toml'

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    $env:Path += ";$(Join-Path $env:USERPROFILE '.cargo\bin')"
}
if (-not $env:CARGO_TARGET_DIR) {
    $env:CARGO_TARGET_DIR = Join-Path $env:LOCALAPPDATA 'CDY_BOPOMOFO\target'
}

function Invoke-Cargo {
    & cargo @args
    if ($LASTEXITCODE -ne 0) { throw "cargo $args failed ($LASTEXITCODE)" }
}

Invoke-Cargo build --release --manifest-path $manifest -p cdy-bopomofo-tsf

$dll = Join-Path $env:CARGO_TARGET_DIR 'release\cdy_bopomofo.dll'
$table = Join-Path $repo 'data\cdy_bopomofo.cin'
New-Item -ItemType Directory -Force (Join-Path $OutDir 'data') | Out-Null
Copy-Item $dll (Join-Path $OutDir 'cdy_bopomofo.dll') -Force
Copy-Item $table (Join-Path $OutDir 'data\cdy_bopomofo.cin') -Force
Copy-Item (Join-Path $PSScriptRoot 'install.ps1'), (Join-Path $PSScriptRoot 'uninstall.ps1') $OutDir -Force

# Check the file that will be installed, not just the build output.
$env:CDY_DLL = Join-Path $OutDir 'cdy_bopomofo.dll'
try {
    Invoke-Cargo test --release --manifest-path $manifest -p cdy-bopomofo-tsf --test dll
} finally {
    Remove-Item Env:CDY_DLL
}

Write-Host ''
Write-Host "Staged in $OutDir :"
Get-ChildItem -Recurse -File $OutDir | ForEach-Object { Write-Host "  $($_.FullName.Substring($OutDir.Length + 1))  $($_.Length) bytes" }
Write-Host ''
Write-Host 'Install (asks for administrator rights):'
Write-Host "  powershell -ExecutionPolicy Bypass -File `"$(Join-Path $OutDir 'install.ps1')`""
