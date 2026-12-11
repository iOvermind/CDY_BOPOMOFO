# CDY_BOPOMOFO
# Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
# Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)
#
# Installs CDY_BOPOMOFO for all users of this PC: copies cdy_bopomofo.dll (64-bit
# applications), x86\cdy_bopomofo.dll (32-bit applications) and their data\cdy_bopomofo.cin
# to %ProgramFiles%\CDY_BOPOMOFO and registers each DLL with its own regsvr32. Run it from the folder build.ps1 staged:
#
#   powershell -ExecutionPolicy Bypass -File install.ps1
#
# It asks for administrator rights. Before elevating it copies itself and the files to
# %TEMP%, because mapped network drives are not visible to the elevated process.
# Running it again upgrades in place.

param(
    [string] $Source = $PSScriptRoot,
    # The user's roaming AppData, passed through elevation (an elevated admin may differ).
    [string] $UserAppData = $env:APPDATA,
    [switch] $Elevated
)

$ErrorActionPreference = 'Stop'
$name = 'CDY_BOPOMOFO'
$files = @('cdy_bopomofo.dll', 'cdy_bopomofo.ico', 'data\cdy_bopomofo.cin',
    'x86\cdy_bopomofo.dll', 'x86\data\cdy_bopomofo.cin')

if (-not [Environment]::Is64BitProcess) {
    throw 'Please run this script from 64-bit PowerShell.'
}
foreach ($f in $files) {
    if (-not (Test-Path (Join-Path $Source $f))) {
        throw "Missing $f in $Source. Run install\build.ps1 first, then run install.ps1 from the folder it prints."
    }
}

$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $admin) {
    $temp = Join-Path $env:TEMP "$name-install"
    if (Test-Path $temp) { Remove-Item -Recurse -Force $temp }
    New-Item -ItemType Directory -Force (Join-Path $temp 'data'), (Join-Path $temp 'x86\data') | Out-Null
    foreach ($f in $files) { Copy-Item (Join-Path $Source $f) (Join-Path $temp $f) }
    Copy-Item $PSCommandPath (Join-Path $temp 'install.ps1')
    $shell = (Get-Process -Id $PID).Path
    $arguments = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$(Join-Path $temp 'install.ps1')`"",
        '-Source', "`"$temp`"", '-UserAppData', "`"$UserAppData`"", '-Elevated')
    $p = Start-Process -FilePath $shell -ArgumentList $arguments -Verb RunAs -Wait -PassThru
    exit $p.ExitCode
}

try {
    $dest = Join-Path $env:ProgramFiles $name
    $dll = Join-Path $dest 'cdy_bopomofo.dll'
    $dll32 = Join-Path $dest 'x86\cdy_bopomofo.dll'
    New-Item -ItemType Directory -Force (Join-Path $dest 'data'), (Join-Path $dest 'x86\data') | Out-Null

    # Leftovers from earlier upgrades whose DLL was still loaded somewhere.
    Get-ChildItem $dest, (Join-Path $dest 'x86') -Filter '*.old' -ErrorAction SilentlyContinue | Remove-Item -ErrorAction SilentlyContinue

    # A DLL that applications still have loaded cannot be overwritten, but it can be renamed.
    foreach ($d in $dll, $dll32) {
        if (Test-Path $d) {
            try { Remove-Item $d } catch { Rename-Item $d "cdy_bopomofo.$([DateTime]::Now.Ticks).old" }
        }
    }
    foreach ($f in $files) { Copy-Item (Join-Path $Source $f) (Join-Path $dest $f) -Force }

    # Each DLL registers through the regsvr32 of its own bitness: System32 for 64-bit,
    # SysWOW64 for 32-bit (which writes the 32-bit view of the registry).
    foreach ($r in @(@('System32', $dll), @('SysWOW64', $dll32))) {
        $regsvr32 = Join-Path $env:SystemRoot "$($r[0])\regsvr32.exe"
        $p = Start-Process -FilePath $regsvr32 -ArgumentList @('/s', "`"$($r[1])`"") -Wait -PassThru
        if ($p.ExitCode -ne 0) { throw "$($r[0])\regsvr32 failed with exit code $($p.ExitCode)" }
    }

    # Optional per-user order overrides live here. Store apps run sandboxed and can only
    # read it if "ALL APPLICATION PACKAGES" may.
    if ($UserAppData) {
        $userDir = Join-Path $UserAppData $name
        New-Item -ItemType Directory -Force $userDir | Out-Null
        & icacls $userDir /grant '*S-1-15-2-1:(OI)(CI)RX' | Out-Null
    }

    Write-Host ''
    Write-Host "CDY_BOPOMOFO is installed in $dest."
    Write-Host ''
    Write-Host 'Add it as a keyboard:'
    Write-Host '  Settings > Time & language > Language & region > 中文(台灣) > ... > Language options'
    Write-Host '  > Keyboards > Add a keyboard > 注音輸入法 (CDY_BOPOMOFO)'
    Write-Host '  (設定 > 時間與語言 > 語言與地區 > 中文(台灣) > 語言選項 > 鍵盤 > 新增鍵盤)'
    Write-Host 'Then switch to it with Win+Space. Applications that were already running pick up an'
    Write-Host 'upgrade only after they restart.'
    if ($UserAppData) {
        Write-Host ''
        Write-Host "Your own character order goes in $(Join-Path $UserAppData "$name\order-overrides.txt")"
        Write-Host '(the settings window edits it: right-click the 中/英 taskbar icon > 設定…;'
        Write-Host ' changes apply from the next syllable you type).'
    }
    $code = 0
} catch {
    Write-Host "Install failed: $_" -ForegroundColor Red
    $code = 1
}
if ($Elevated) { Read-Host 'Press Enter to close' | Out-Null }
exit $code
