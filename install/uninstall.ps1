# CDY_BOPOMOFO
# Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
# Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)
#
# Removes CDY_BOPOMOFO: unregisters both DLLs (keyboard profile, TSF categories, COM classes)
# and deletes %ProgramFiles%\CDY_BOPOMOFO. Files still loaded by running applications are
# deleted at the next restart. Your %APPDATA%\CDY_BOPOMOFO folder (order overrides) is kept.
#
#   powershell -ExecutionPolicy Bypass -File uninstall.ps1
#
# Asks for administrator rights; copies itself to %TEMP% first because mapped network
# drives are not visible to the elevated process.

param([switch] $Elevated)

$ErrorActionPreference = 'Stop'
$name = 'CDY_BOPOMOFO'

if (-not [Environment]::Is64BitProcess) {
    throw 'Please run this script from 64-bit PowerShell.'
}

$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $admin) {
    $temp = Join-Path $env:TEMP "$name-uninstall.ps1"
    Copy-Item $PSCommandPath $temp -Force
    $shell = (Get-Process -Id $PID).Path
    $arguments = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$temp`"", '-Elevated')
    $p = Start-Process -FilePath $shell -ArgumentList $arguments -Verb RunAs -Wait -PassThru
    exit $p.ExitCode
}

Add-Type -Namespace CdyBopomofo -Name Native -MemberDefinition @'
[DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
public static extern bool MoveFileEx(string existing, string replacement, int flags);
'@
$MOVEFILE_DELAY_UNTIL_REBOOT = 4

try {
    $dest = Join-Path $env:ProgramFiles $name
    # The 32-bit DLL removes only its own COM class; the 64-bit one removes the rest.
    foreach ($r in @(@('SysWOW64', 'x86\cdy_bopomofo.dll'), @('System32', 'cdy_bopomofo.dll'))) {
        $dll = Join-Path $dest $r[1]
        if (-not (Test-Path $dll)) { continue }
        $regsvr32 = Join-Path $env:SystemRoot "$($r[0])\regsvr32.exe"
        $p = Start-Process -FilePath $regsvr32 -ArgumentList @('/u', '/s', "`"$dll`"") -Wait -PassThru
        if ($p.ExitCode -ne 0) { Write-Host "$($r[0])\regsvr32 /u returned $($p.ExitCode); removing the files anyway." }
    }
    $later = 0
    if (Test-Path $dest) {
        Get-ChildItem -Recurse -File $dest | ForEach-Object {
            try { Remove-Item $_.FullName } catch {
                [CdyBopomofo.Native]::MoveFileEx($_.FullName, $null, $MOVEFILE_DELAY_UNTIL_REBOOT) | Out-Null
                $later++
            }
        }
        if ($later -eq 0) {
            Remove-Item -Recurse -Force $dest
        } else {
            Get-ChildItem -Recurse -Directory $dest | Sort-Object { $_.FullName.Length } -Descending | ForEach-Object {
                [CdyBopomofo.Native]::MoveFileEx($_.FullName, $null, $MOVEFILE_DELAY_UNTIL_REBOOT) | Out-Null
            }
            [CdyBopomofo.Native]::MoveFileEx($dest, $null, $MOVEFILE_DELAY_UNTIL_REBOOT) | Out-Null
        }
    }
    Write-Host ''
    Write-Host 'CDY_BOPOMOFO is uninstalled.'
    if ($later -gt 0) {
        Write-Host "$later file(s) are still in use by running applications and will be deleted at the next restart."
    }
    Write-Host "Your $name folder in %APPDATA% (order overrides) was kept."
    $code = 0
} catch {
    Write-Host "Uninstall failed: $_" -ForegroundColor Red
    $code = 1
}
if ($Elevated) { Read-Host 'Press Enter to close' | Out-Null }
exit $code
