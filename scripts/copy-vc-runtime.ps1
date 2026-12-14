# Copies the Visual C++ runtime DLLs that lime-server.exe loads (the C++ standard library for
# llama.cpp, and OpenMP for ggml's threads) from the Visual Studio that built it. Shipped next to
# the exe, they let it start on a PC that never installed the Visual C++ Redistributable.
# They must come from the same Visual Studio as the build: an older msvcp140.dll can crash.
#
# Usage: scripts\copy-vc-runtime.ps1 -Destination <folder>

param([Parameter(Mandatory)][string] $Destination)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'limee-install-lib.ps1')

$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
if (-not (Test-Path $vswhere)) { throw 'vswhere.exe not found. Install Visual Studio Build Tools.' }
$vsRoot = & $vswhere -latest -products '*' -property installationPath
if (-not $vsRoot) { throw 'No Visual Studio installation found.' }

$redistRoot = Join-Path $vsRoot 'VC\Redist\MSVC'
$x64Dirs = @(Get-ChildItem -LiteralPath $redistRoot -Directory |
    Where-Object { Test-Path (Join-Path $_.FullName 'x64') })
if ($x64Dirs.Count -eq 0) { throw "No x64 redistributable folder under $redistRoot." }
$x64 = Join-Path ($x64Dirs | Sort-Object { [version]($_.Name -replace '[^\d.]', '') } | Select-Object -Last 1).FullName 'x64'

New-Item -ItemType Directory -Force -Path $Destination | Out-Null
foreach ($name in $ServerRuntimeDlls) {
    $found = Get-ChildItem -LiteralPath $x64 -Recurse -File -Filter $name | Select-Object -First 1
    if (-not $found) { throw "$name not found under $x64." }
    Copy-Item -LiteralPath $found.FullName -Destination $Destination -Force
    Write-Host "Copied $name from $($found.DirectoryName)"
}
