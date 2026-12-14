# Unregisters LIMEE and stops the neural conversion server. Sign out afterwards so apps
# release the DLL, then run this script again with -RemoveFiles to delete
# C:\Program Files\LIMEE. Asks for administrator rights through UAC.

param([switch]$RemoveFiles)

$ErrorActionPreference = 'Stop'

. (Join-Path $PSScriptRoot 'limee-install-lib.ps1')

$InstallDir = Join-Path $env:ProgramFiles 'LIMEE'
$Dll = Join-Path $InstallDir 'lime_tsf.dll'

if (-not (Test-IsAdministrator)) {
    $argList = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $PSCommandPath)
    if ($RemoveFiles) { $argList += '-RemoveFiles' }
    $proc = Start-Process (Get-Process -Id $PID).Path -Verb RunAs -Wait -PassThru -ArgumentList $argList
    exit $proc.ExitCode
}

# The server first: it holds lime-server.exe and the model open, and the Run value would restart it.
Remove-ServerAutostart
Stop-InstalledServer $InstallDir

if (Test-Path $Dll) {
    $reg = Start-Process regsvr32.exe -ArgumentList @('/u', '/s', "`"$Dll`"") -Wait -PassThru
    if ($reg.ExitCode -ne 0) {
        Write-Error "regsvr32 /u failed with exit code $($reg.ExitCode). See README for manual removal."
    }
    Write-Host 'LIMEE unregistered. Sign out or restart before deleting the files.'
}

if ($RemoveFiles) {
    Remove-Item -Recurse -Force $InstallDir
    Write-Host "Removed $InstallDir."
}
Read-Host 'Press Enter to close'
