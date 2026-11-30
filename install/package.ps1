# CDY_BOPOMOFO
# Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
# Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)
#
# Builds the release artifacts named per docs/rules/RELEASE_RULES.md:
#
#   release\cdy_bopomofo_v<version>.msi
#   release\cdy_bopomofo_v<version>_sha256sums.txt
#
#   powershell -ExecutionPolicy Bypass -File install\package.ps1
#
# The version comes from Cargo.toml (workspace.package.version). It runs build.ps1 first,
# then WiX 5 on install\cdy_bopomofo.wxs. WiX is the `wix` NuGet package, downloaded once
# into %LOCALAPPDATA%\CDY_BOPOMOFO\tools and checked against a pinned SHA-256; it runs on
# any installed .NET runtime 6 or later (no .NET SDK needed).

$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot

# Lowercase hex SHA-256 of a file. Get-FileHash is not used: Windows PowerShell started from
# PowerShell 7 inherits a module path where it cannot be found.
function Get-Sha256([string] $path) {
    $sha = [Security.Cryptography.SHA256]::Create()
    $stream = [IO.File]::OpenRead($path)
    try { (-join ($sha.ComputeHash($stream) | ForEach-Object { $_.ToString('x2') })) }
    finally { $stream.Dispose(); $sha.Dispose() }
}

$cargo = Get-Content (Join-Path $repo 'Cargo.toml') -Raw
if ($cargo -notmatch '(?ms)^\[workspace\.package\].*?^version\s*=\s*"(\d+\.\d+\.\d+)"') {
    throw 'Cannot find workspace.package.version in Cargo.toml'
}
$version = $Matches[1]

$stage = Join-Path $env:LOCALAPPDATA 'CDY_BOPOMOFO\stage'
& (Join-Path $PSScriptRoot 'build.ps1') -OutDir $stage

$wixVersion = '5.0.2'
$wixSha256 = 'f30ef0c74e2a986126539c5780be93ac24e8136eaf723b1937b26272703ae173'
$tools = Join-Path $env:LOCALAPPDATA 'CDY_BOPOMOFO\tools'
$wixDir = Join-Path $tools "wix-$wixVersion"
$wixDll = Join-Path $wixDir 'tools\net6.0\any\wix.dll'
if (-not (Test-Path $wixDll)) {
    New-Item -ItemType Directory -Force $tools | Out-Null
    $nupkg = Join-Path $tools "wix.$wixVersion.nupkg"
    Invoke-WebRequest "https://www.nuget.org/api/v2/package/wix/$wixVersion" -OutFile $nupkg -UseBasicParsing
    $hash = Get-Sha256 $nupkg
    if ($hash -ne $wixSha256) { throw "wix.$wixVersion.nupkg has SHA-256 $hash, expected $wixSha256" }
    if (Test-Path $wixDir) { Remove-Item -Recurse -Force $wixDir }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [IO.Compression.ZipFile]::ExtractToDirectory($nupkg, $wixDir)
}

$out = Join-Path $repo 'release'
New-Item -ItemType Directory -Force $out | Out-Null
$base = "cdy_bopomofo_v$version"
$msi = Join-Path $out "$base.msi"
$sums = Join-Path $out "${base}_sha256sums.txt"
Remove-Item $msi, $sums -ErrorAction SilentlyContinue

# WiX 5 targets .NET 6; let it run on whatever newer runtime is installed.
$env:DOTNET_ROLL_FORWARD = 'Major'
& dotnet $wixDll build (Join-Path $PSScriptRoot 'cdy_bopomofo.wxs') -arch x64 `
    -d "Version=$version" -d "Stage=$stage" -d "Repo=$repo" -o $msi
if ($LASTEXITCODE -ne 0) { throw "wix build failed ($LASTEXITCODE)" }
Remove-Item (Join-Path $out "$base.wixpdb") -ErrorAction SilentlyContinue

# One line per artifact, "<sha256>  <file name>", UTF-8 without BOM, LF.
$line = "$(Get-Sha256 $msi)  $base.msi`n"
[IO.File]::WriteAllText($sums, $line, (New-Object Text.UTF8Encoding $false))

Write-Host ''
Write-Host "Packaged CDY_BOPOMOFO ${version}:"
Write-Host "  $msi"
Write-Host "  $sums"
