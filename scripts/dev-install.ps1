# Installs the locally built LIMEE into C:\Program Files\LIMEE and registers it.
# Run from the repository root after `cargo build -p lime-tsf --release` and
# `cargo xtask dict`. Asks for administrator rights through UAC.

$ErrorActionPreference = 'Stop'

$InstallDir = Join-Path $env:ProgramFiles 'LIMEE'
$RepoRoot = Split-Path -Parent $PSScriptRoot
$Dll = Join-Path $RepoRoot 'target\release\lime_tsf.dll'
$Dict = Join-Path $RepoRoot 'data\build\lime.dict'

$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    $proc = Start-Process pwsh -Verb RunAs -Wait -PassThru -ArgumentList @(
        '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $PSCommandPath)
    exit $proc.ExitCode
}

foreach ($file in @($Dll, $Dict)) {
    if (-not (Test-Path $file)) {
        Write-Error "Not found: $file. Build it first (see README)."
    }
}

New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
try {
    Copy-Item $Dll, $Dict -Destination $InstallDir -Force
} catch {
    Write-Error "Copy failed. If LIMEE is already installed, run scripts\dev-uninstall.ps1, sign out, then retry. $_"
}

$target = Join-Path $InstallDir 'lime_tsf.dll'
$reg = Start-Process regsvr32.exe -ArgumentList @('/s', "`"$target`"") -Wait -PassThru
if ($reg.ExitCode -ne 0) {
    Write-Error "regsvr32 failed with exit code $($reg.ExitCode)."
}

Write-Host "LIMEE installed to $InstallDir and registered."
Read-Host 'Press Enter to close'
