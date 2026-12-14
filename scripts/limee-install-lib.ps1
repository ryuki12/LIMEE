# Shared by dev-install.ps1 and dev-uninstall.ps1. Dot-source it; it runs nothing by itself.
# Keep this file ASCII: Windows PowerShell 5.1 reads a BOM-less file as the ANSI code page.

$ServerExeName = 'lime-server.exe'
$ServerProcessName = 'lime-server'
# lime-server finds its model by looking for this path under its own folder and the folders above it.
$ModelSubdir = 'data\models\jinen-v2-xsmall'
# Shipped in the zip next to the exe so a PC without the Visual C++ Redistributable can run it.
# A checkout build has none beside the exe; a developer's machine already has them system-wide.
$ServerRuntimeDlls = @('vcruntime140.dll', 'vcruntime140_1.dll', 'msvcp140.dll', 'vcomp140.dll')
$ModelFileNames = @('jinen-v2-xsmall-Q8_0.gguf', 'tokenizer.json')
# HKLM, not HKCU: the installer may run as a different account than the person signing in.
# Each user still gets their own server, because the pipe name contains the user's SID.
$RunKeyPath = 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Run'
$RunValueName = 'LIMEE'
$StopTimeoutMilliseconds = 10000

function Test-IsAdministrator {
    ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
        [Security.Principal.WindowsBuiltInRole]::Administrator)
}

function Remove-AsideLeftovers([string] $InstallDir) {
    Get-ChildItem -LiteralPath $InstallDir -Recurse -Filter '*.old-*' -File -ErrorAction SilentlyContinue |
        Remove-Item -Force -ErrorAction SilentlyContinue
}

# Running apps keep the DLL and dict loaded; Windows allows renaming them but not overwriting.
# Returns $true when the file was copied, $false when the installed copy already matched.
function Copy-WithAside([string] $Source, [string] $Destination, [string] $Stamp) {
    if (Test-Path -LiteralPath $Destination) {
        $same = (Get-FileHash -LiteralPath $Source -Algorithm SHA256).Hash -eq
            (Get-FileHash -LiteralPath $Destination -Algorithm SHA256).Hash
        if ($same) { return $false }
        Rename-Item -LiteralPath $Destination -NewName "$(Split-Path -Leaf $Destination).old-$Stamp"
    }
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $Destination) | Out-Null
    Copy-Item -LiteralPath $Source -Destination $Destination -Force
    return $true
}

function Get-ModelSourceFiles([string] $ModelDir) {
    foreach ($name in $ModelFileNames) { Join-Path $ModelDir $name }
}

# $true when both the server exe and every model file exist, so the install can include the server.
function Test-ServerPayload([string] $ServerExe, [string] $ModelDir) {
    if (-not (Test-Path -LiteralPath $ServerExe)) { return $false }
    foreach ($file in Get-ModelSourceFiles $ModelDir) {
        if (-not (Test-Path -LiteralPath $file)) { return $false }
    }
    return $true
}

function Copy-ServerPayload([string] $ServerExe, [string] $ModelDir, [string] $InstallDir, [string] $Stamp) {
    $pairs = @(, @($ServerExe, (Join-Path $InstallDir $ServerExeName)))
    foreach ($dll in $ServerRuntimeDlls) {
        $beside = Join-Path (Split-Path -Parent $ServerExe) $dll
        if (Test-Path -LiteralPath $beside) { $pairs += , @($beside, (Join-Path $InstallDir $dll)) }
    }
    foreach ($file in Get-ModelSourceFiles $ModelDir) {
        $pairs += , @($file, (Join-Path (Join-Path $InstallDir $ModelSubdir) (Split-Path -Leaf $file)))
    }
    foreach ($pair in $pairs) {
        $name = Split-Path -Leaf $pair[1]
        if (Copy-WithAside $pair[0] $pair[1] $Stamp) { Write-Host "Installed $name." }
        else { Write-Host "$name is unchanged; skipping copy." }
    }
}

# Only processes running the exe inside $InstallDir: a developer's own build elsewhere is left alone.
function Get-InstalledServerProcesses([string] $InstallDir) {
    $exe = [IO.Path]::GetFullPath((Join-Path $InstallDir $ServerExeName))
    foreach ($process in @(Get-Process -Name $ServerProcessName -ErrorAction SilentlyContinue)) {
        $path = $null
        try { $path = $process.Path } catch { continue }  # access denied or already gone
        if ($path -and [string]::Equals([IO.Path]::GetFullPath($path), $exe, [StringComparison]::OrdinalIgnoreCase)) {
            $process
        }
    }
}

function Stop-InstalledServer([string] $InstallDir) {
    $servers = @(Get-InstalledServerProcesses $InstallDir)
    foreach ($process in $servers) {
        Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
        if (-not $process.WaitForExit($StopTimeoutMilliseconds)) {
            throw "lime-server (PID $($process.Id)) did not stop."
        }
    }
    if ($servers.Count -gt 0) { Write-Host "Stopped $($servers.Count) running lime-server." }
}

# Start-Process joins -ArgumentList items with spaces and quotes nothing, so a script path under
# a folder like "C:\Users\Taro Yamada\Downloads" would be split in two.
function Get-RelaunchArguments([string] $ScriptPath, [string[]] $ScriptArguments = @()) {
    @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', ('"' + $ScriptPath + '"')) + $ScriptArguments
}

function Get-RunCommand([string] $InstallDir) {
    '"' + (Join-Path $InstallDir $ServerExeName) + '"'
}

function Set-ServerAutostart([string] $InstallDir) {
    Set-ItemProperty -Path $RunKeyPath -Name $RunValueName -Value (Get-RunCommand $InstallDir) -Type String
}

function Remove-ServerAutostart {
    if ($null -ne (Get-ItemProperty -Path $RunKeyPath -Name $RunValueName -ErrorAction SilentlyContinue)) {
        Remove-ItemProperty -Path $RunKeyPath -Name $RunValueName
    }
}

# Started from a non-elevated process on purpose: a server running elevated creates a pipe that
# ordinary applications cannot open.
function Start-InstalledServer([string] $InstallDir, [string[]] $Arguments = @()) {
    $exe = Join-Path $InstallDir $ServerExeName
    $start = @{ FilePath = $exe; WorkingDirectory = $InstallDir }
    if ($Arguments.Count -gt 0) { $start.ArgumentList = $Arguments }
    Start-Process @start | Out-Null
}
