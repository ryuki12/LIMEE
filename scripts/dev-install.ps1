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

$DllName = 'lime_tsf.dll'

# After a rename Windows keeps reporting the module under its original path, so
# the path cannot tell an old copy from the new one. A process that started
# before the swap is the best signal left; one that started earlier but only
# loaded the DLL after the swap is listed too, hence "may" in the output.
function Get-StaleDllHolders([datetime] $SwappedAt) {
    foreach ($process in Get-Process) {
        try {
            if ($process.StartTime -ge $SwappedAt) { continue }
            $loaded = @($process.Modules | Where-Object { $_.ModuleName -like "$DllName*" })
        } catch {
            continue  # exited meanwhile, or access denied (protected processes)
        }
        if ($loaded.Count -gt 0) { $process }
    }
}

function Write-StaleDllHolders($Processes) {
    $holders = @($Processes | Where-Object { $_ })
    if ($holders.Count -eq 0) {
        Write-Host 'No running process has an old copy of the DLL loaded.'
        return
    }
    Write-Host 'These processes started before the install and may still have the old DLL loaded.'
    Write-Host 'Restart them to get the new version:'
    foreach ($group in $holders | Group-Object -Property ProcessName) {
        $ids = ($group.Group | ForEach-Object { $_.Id }) -join ', '
        Write-Host "  $($group.Name) (PID $ids)"
    }
    Write-Host 'explorer, SearchHost and other shell processes need a sign-out or a reboot instead.'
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
$dllSwappedAt = $null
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
        if ($source -eq $Dll) { $dllSwappedAt = Get-Date }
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
# Unchanged DLL: it was put in place by an earlier run, which is what processes are compared against.
if ($null -eq $dllSwappedAt) { $dllSwappedAt = (Get-Item -LiteralPath $target).CreationTime }
Write-StaleDllHolders (Get-StaleDllHolders $dllSwappedAt)
Read-Host 'Press Enter to close'
