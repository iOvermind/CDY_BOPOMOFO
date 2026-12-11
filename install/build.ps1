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

# Windows PowerShell 5.1 reads a script without a BOM in the ANSI code page, so any
# non-ASCII text (the Chinese menu names) comes out garbled unless the file has one.
Get-ChildItem $PSScriptRoot -Filter *.ps1 | ForEach-Object {
    $bytes = [IO.File]::ReadAllBytes($_.FullName)
    $bom = $bytes.Length -ge 3 -and $bytes[0] -eq 0xEF -and $bytes[1] -eq 0xBB -and $bytes[2] -eq 0xBF
    if (-not $bom -and ($bytes | Where-Object { $_ -ge 0x80 } | Select-Object -First 1)) {
        throw "$($_.Name) has non-ASCII text but no UTF-8 BOM; Windows PowerShell would garble it"
    }
}

Invoke-Cargo build --release --manifest-path $manifest -p cdy-bopomofo-tsf

# The 32-bit DLL, for 32-bit programs (old games and tools): Windows loads only an input method
# of the program's own bitness. Rust no longer ships a 32-bit GNU toolchain, and the i686 target
# needs a linker whose unwinder is DWARF; llvm-mingw (pinned, checked against its SHA-256) has
# one. Its libunwind stands in for libgcc_eh, and gcc_stub.c for libgcc.
$llvmVersion = '20261202'
$llvmSha256 = '89853ceeae5863c9e69b13576d0da910b586aff5b250a3a4c2951cd71b497158'
$tools = Join-Path $env:LOCALAPPDATA 'CDY_BOPOMOFO\tools'
$llvm = Join-Path $tools "llvm-mingw-$llvmVersion-ucrt-x86_64"
$clang = Join-Path $llvm 'bin\i686-w64-mingw32-clang.exe'
if (-not (Test-Path $clang)) {
    New-Item -ItemType Directory -Force $tools | Out-Null
    $zip = Join-Path $tools "llvm-mingw-$llvmVersion-ucrt-x86_64.zip"
    Invoke-WebRequest "https://github.com/mstorsjo/llvm-mingw/releases/download/$llvmVersion/llvm-mingw-$llvmVersion-ucrt-x86_64.zip" -OutFile $zip -UseBasicParsing
    $sha = [Security.Cryptography.SHA256]::Create()
    $stream = [IO.File]::OpenRead($zip)
    try { $hash = -join ($sha.ComputeHash($stream) | ForEach-Object { $_.ToString('x2') }) }
    finally { $stream.Dispose(); $sha.Dispose() }
    if ($hash -ne $llvmSha256) { throw "llvm-mingw $llvmVersion has SHA-256 $hash, expected $llvmSha256" }
    if (Test-Path $llvm) { Remove-Item -Recurse -Force $llvm }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [IO.Compression.ZipFile]::ExtractToDirectory($zip, $tools)
    Remove-Item $zip
}
$gcc = Join-Path $tools "gcc-stub-$llvmVersion"
New-Item -ItemType Directory -Force $gcc | Out-Null
Copy-Item (Join-Path $llvm 'i686-w64-mingw32\lib\libunwind.a') (Join-Path $gcc 'libgcc_eh.a') -Force
& $clang -O2 -c (Join-Path $PSScriptRoot 'gcc_stub.c') -o (Join-Path $gcc 'gcc_stub.o')
if ($LASTEXITCODE -ne 0) { throw "clang gcc_stub.c failed ($LASTEXITCODE)" }
Remove-Item (Join-Path $gcc 'libgcc.a') -ErrorAction SilentlyContinue
& (Join-Path $llvm 'bin\llvm-ar.exe') rcs (Join-Path $gcc 'libgcc.a') (Join-Path $gcc 'gcc_stub.o')
if ($LASTEXITCODE -ne 0) { throw "llvm-ar failed ($LASTEXITCODE)" }
& rustup target add i686-pc-windows-gnu
if ($LASTEXITCODE -ne 0) { throw "rustup target add i686-pc-windows-gnu failed ($LASTEXITCODE)" }
$env:CARGO_TARGET_I686_PC_WINDOWS_GNU_LINKER = $clang
$env:CARGO_TARGET_I686_PC_WINDOWS_GNU_RUSTFLAGS = "-L `"$gcc`""
Invoke-Cargo build --release --manifest-path $manifest -p cdy-bopomofo-tsf --target i686-pc-windows-gnu

$dll = Join-Path $env:CARGO_TARGET_DIR 'release\cdy_bopomofo.dll'
$table = Join-Path $repo 'data\cdy_bopomofo.cin'
New-Item -ItemType Directory -Force (Join-Path $OutDir 'data') | Out-Null
Copy-Item $dll (Join-Path $OutDir 'cdy_bopomofo.dll') -Force
Copy-Item $table (Join-Path $OutDir 'data\cdy_bopomofo.cin') -Force
# The 32-bit DLL looks for its table beside itself, like the 64-bit one.
$dll32 = Join-Path $env:CARGO_TARGET_DIR 'i686-pc-windows-gnu\release\cdy_bopomofo.dll'
New-Item -ItemType Directory -Force (Join-Path $OutDir 'x86\data') | Out-Null
Copy-Item $dll32 (Join-Path $OutDir 'x86\cdy_bopomofo.dll') -Force
Copy-Item $table (Join-Path $OutDir 'x86\data\cdy_bopomofo.cin') -Force
Copy-Item (Join-Path $PSScriptRoot 'install.ps1'), (Join-Path $PSScriptRoot 'uninstall.ps1') $OutDir -Force
# The input method icon, drawn by the DLL itself (langbar.rs): the uninstall list and the keyboard list.
$icon = Join-Path $OutDir 'cdy_bopomofo.ico'
Remove-Item $icon -ErrorAction SilentlyContinue
Start-Process rundll32.exe -ArgumentList "`"$(Join-Path $OutDir 'cdy_bopomofo.dll')`",WriteIcon $OutDir" -Wait
if (-not (Test-Path $icon)) { throw "WriteIcon did not write $icon" }

# A 64-bit test cannot load the 32-bit DLL; check that it is one and exports what regsvr32 calls.
$bytes = [IO.File]::ReadAllBytes((Join-Path $OutDir 'x86\cdy_bopomofo.dll'))
$machine = [BitConverter]::ToUInt16($bytes, [BitConverter]::ToInt32($bytes, 0x3C) + 4)
if ($machine -ne 0x14C) { throw "x86\cdy_bopomofo.dll is not a 32-bit DLL (machine 0x$($machine.ToString('X')))" }
foreach ($export in 'DllRegisterServer', 'DllUnregisterServer', 'DllGetClassObject') {
    if (-not ([Text.Encoding]::ASCII.GetString($bytes)).Contains($export)) { throw "x86\cdy_bopomofo.dll does not export $export" }
}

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
