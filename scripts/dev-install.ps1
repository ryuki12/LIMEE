# Installs the locally built LIMEE into C:\Program Files\LIMEE, registers it, and starts the
# neural conversion server (lime-server.exe) at every sign-in.
# Run from the repository root after `cargo build --release -p lime-tsf -p lime-server`,
# `cargo xtask dict` and `cargo xtask model`. Asks for administrator rights through UAC.
# Without lime-server.exe or the model it still installs, with dictionary conversion only.

# Set by the elevated copy of this script, so it knows a non-elevated parent will start the server.
param([switch]$Relaunched)

$ErrorActionPreference = 'Stop'

. (Join-Path $PSScriptRoot 'limee-install-lib.ps1')

$InstallDir = Join-Path $env:ProgramFiles 'LIMEE'
$RepoRoot = Split-Path -Parent $PSScriptRoot
# A release zip has the files next to scripts\; a checkout has them in the build output.
if (Test-Path (Join-Path $RepoRoot 'lime_tsf.dll')) {
    $Dll = Join-Path $RepoRoot 'lime_tsf.dll'
    $Dict = Join-Path $RepoRoot 'lime.dict'
    $ServerExe = Join-Path $RepoRoot $ServerExeName
} else {
    $Dll = Join-Path $RepoRoot 'target\release\lime_tsf.dll'
    $Dict = Join-Path $RepoRoot 'data\build\lime.dict'
    $ServerExe = Join-Path $RepoRoot "target\release\$ServerExeName"
}
# The model sits at the same relative path in a zip and in a checkout.
$ModelDir = Join-Path $RepoRoot $ModelSubdir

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

if (-not (Test-IsAdministrator)) {
    $proc = Start-Process (Get-Process -Id $PID).Path -Verb RunAs -Wait -PassThru -ArgumentList (
        Get-RelaunchArguments $PSCommandPath @('-Relaunched'))
    if ($proc.ExitCode -eq 0 -and (Test-Path (Join-Path $InstallDir $ServerExeName))) {
        # This process is not elevated; the one that did the install was.
        try {
            Start-InstalledServer $InstallDir
            Write-Host 'lime-server started. It starts by itself at every sign-in.'
        } catch {
            Write-Warning "Installed, but lime-server could not be started now: $_ It will start at the next sign-in."
        }
    }
    exit $proc.ExitCode
}

# Leftovers still in use fail to delete here and are removed on a later run.
Remove-AsideLeftovers $InstallDir

foreach ($file in @($Dll, $Dict)) {
    if (-not (Test-Path $file)) {
        Write-Error "Not found: $file. Build it first (see README)."
    }
}

$withServer = Test-ServerPayload $ServerExe $ModelDir
if (-not $withServer) {
    Write-Warning "lime-server.exe or the model was not found ($ServerExe, $ModelDir)."
    Write-Warning 'Installing with dictionary conversion only. Build the server (cargo build --release -p lime-server) and fetch the model (cargo xtask model), then run this again.'
}

New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
$stamp = Get-Date -Format 'yyyyMMddHHmmss'
$dllSwappedAt = $null
try {
    # The server's exe and model are replaced while it is stopped, so nothing is left running old files.
    Stop-InstalledServer $InstallDir
    foreach ($source in @($Dll, $Dict)) {
        $installed = Join-Path $InstallDir (Split-Path -Leaf $source)
        if (Copy-WithAside $source $installed $stamp) {
            if ($source -eq $Dll) { $dllSwappedAt = Get-Date }
        } else {
            Write-Host "$(Split-Path -Leaf $source) is unchanged; skipping copy."
        }
    }
    if ($withServer) { Copy-ServerPayload $ServerExe $ModelDir $InstallDir $stamp }
} catch {
    Write-Error "Copy failed. If LIMEE is already installed, run scripts\dev-uninstall.ps1, sign out, then retry. $_"
}

$target = Join-Path $InstallDir 'lime_tsf.dll'
$reg = Start-Process regsvr32.exe -ArgumentList @('/s', "`"$target`"") -Wait -PassThru
if ($reg.ExitCode -ne 0) {
    Write-Error "regsvr32 failed with exit code $($reg.ExitCode)."
}
if ($withServer) { Set-ServerAutostart $InstallDir }

Write-Host "LIMEE installed to $InstallDir and registered."
if ($withServer) {
    # A server started from this elevated process would create a pipe ordinary apps cannot open.
    if ($Relaunched) {
        Write-Host 'lime-server will start, without administrator rights, when you close this window.'
    } else {
        Write-Host 'lime-server will start at the next sign-in. Sign out and in once to start it now.'
    }
}
# Unchanged DLL: it was put in place by an earlier run, which is what processes are compared against.
if ($null -eq $dllSwappedAt) { $dllSwappedAt = (Get-Item -LiteralPath $target).CreationTime }
Write-StaleDllHolders (Get-StaleDllHolders $dllSwappedAt)
Read-Host 'Press Enter to close'
