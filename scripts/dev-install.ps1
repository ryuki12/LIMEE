# Installs the locally built LIMEE into C:\Program Files\LIMEE and registers it.
# Run from the repository root after `cargo build -p lime-tsf --release` and
# `cargo xtask dict`. Asks for administrator rights through UAC.

$ErrorActionPreference = 'Stop'

$InstallDir = Join-Path $env:ProgramFiles 'LIMEE'
$RepoRoot = Split-Path -Parent $PSScriptRoot
# A release zip has the DLL and dict next to scripts\; a checkout has them in the build output.
if (Test-Path (Join-Path $RepoRoot 'lime_tsf.dll')) {
    $Dll = Join-Path $RepoRoot 'lime_tsf.dll'
    $Dict = Join-Path $RepoRoot 'lime.dict'
} else {
    $Dll = Join-Path $RepoRoot 'target\release\lime_tsf.dll'
    $Dict = Join-Path $RepoRoot 'data\build\lime.dict'
}

$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    $proc = Start-Process (Get-Process -Id $PID).Path -Verb RunAs -Wait -PassThru -ArgumentList @(
        '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $PSCommandPath)
    exit $proc.ExitCode
}

# Old copies are renamed aside instead of overwritten because running apps keep
# the DLL and dict loaded; Windows allows renaming them but not overwriting.
# Leftovers still in use fail to delete here and are removed on a later run.
Get-ChildItem -Path (Join-Path $InstallDir '*') -Include '*.old-*' -File -ErrorAction SilentlyContinue |
    Remove-Item -Force -ErrorAction SilentlyContinue

foreach ($file in @($Dll, $Dict)) {
    if (-not (Test-Path $file)) {
        Write-Error "Not found: $file. Build it first (see README)."
    }
}

New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
$stamp = Get-Date -Format 'yyyyMMddHHmmss'
try {
    foreach ($source in @($Dll, $Dict)) {
        $name = Split-Path -Leaf $source
        $installed = Join-Path $InstallDir $name
        if (Test-Path $installed) {
            $sourceHash = (Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash
            $installedHash = (Get-FileHash -LiteralPath $installed -Algorithm SHA256).Hash
            if ($sourceHash -eq $installedHash) {
                Write-Host "$name is unchanged; skipping copy."
                continue
            }
            Rename-Item -LiteralPath $installed -NewName "$name.old-$stamp"
        }
        Copy-Item -LiteralPath $source -Destination $installed -Force
    }
} catch {
    Write-Error "Copy failed. If LIMEE is already installed, run scripts\dev-uninstall.ps1, sign out, then retry. $_"
}

$target = Join-Path $InstallDir 'lime_tsf.dll'
$reg = Start-Process regsvr32.exe -ArgumentList @('/s', "`"$target`"") -Wait -PassThru
if ($reg.ExitCode -ne 0) {
    Write-Error "regsvr32 failed with exit code $($reg.ExitCode)."
}

Write-Host "LIMEE installed to $InstallDir and registered."
Write-Host 'Apps already open keep the old version until they are restarted.'
Read-Host 'Press Enter to close'
