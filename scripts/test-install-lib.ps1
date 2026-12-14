# Exercises limee-install-lib.ps1 against a temporary folder. Needs neither administrator
# rights nor the registry. Run with pwsh or powershell.exe: scripts\test-install-lib.ps1

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'limee-install-lib.ps1')

$failures = 0
function Assert-That([bool] $Condition, [string] $What) {
    if ($Condition) { Write-Host "ok   $What" }
    else { Write-Host "FAIL $What"; $script:failures++ }
}

# ping -t runs until killed and, copied under another name, stands in for the server.
$fakeServerSource = Join-Path $env:SystemRoot 'System32\ping.exe'
$root = Join-Path ([IO.Path]::GetTempPath()) "limee-test-$PID"
New-Item -ItemType Directory -Force -Path $root | Out-Null

function Start-Fake([string] $Exe) {
    Start-Process -FilePath $Exe -ArgumentList @('-t', '127.0.0.1') -WindowStyle Hidden -PassThru
}

try {
    $src = Join-Path $root 'src'
    $install = Join-Path $root 'Program Files\LIMEE'
    $modelSrc = Join-Path $src $ModelSubdir
    New-Item -ItemType Directory -Force -Path $modelSrc | Out-Null
    Copy-Item $fakeServerSource (Join-Path $src $ServerExeName)
    foreach ($name in $ModelFileNames) { Set-Content -Path (Join-Path $modelSrc $name) -Value "model $name" }
    $serverSrc = Join-Path $src $ServerExeName

    Assert-That (Test-ServerPayload $serverSrc $modelSrc) 'payload is complete'
    Remove-Item (Join-Path $modelSrc $ModelFileNames[1])
    Assert-That (-not (Test-ServerPayload $serverSrc $modelSrc)) 'a missing model file means no server install'
    Set-Content -Path (Join-Path $modelSrc $ModelFileNames[1]) -Value 'tokenizer'
    Assert-That (-not (Test-ServerPayload (Join-Path $src 'absent.exe') $modelSrc)) 'a missing exe means no server install'

    Set-Content -Path (Join-Path $src $ServerRuntimeDlls[0]) -Value 'runtime'
    Copy-ServerPayload $serverSrc $modelSrc $install '20260101000000' | Out-Null
    Assert-That (Test-Path (Join-Path $install $ServerRuntimeDlls[0])) 'a runtime DLL beside the exe is installed with it'
    Assert-That (-not (Test-Path (Join-Path $install $ServerRuntimeDlls[1]))) 'a runtime DLL that is not there is skipped'
    Assert-That (Test-Path (Join-Path $install $ServerExeName)) 'exe is installed next to the folder root'
    $installedModel = Join-Path $install $ModelSubdir
    Assert-That ((Get-ChildItem $installedModel).Count -eq 2) 'model files land where find_model_dir looks'

    $copied = Copy-WithAside $serverSrc (Join-Path $install $ServerExeName) '20260102000000'
    Assert-That (-not $copied) 'an identical file is not copied again'
    Set-Content -Path (Join-Path $modelSrc $ModelFileNames[1]) -Value 'tokenizer v2'
    Copy-ServerPayload $serverSrc $modelSrc $install '20260103000000' | Out-Null
    Assert-That (@(Get-ChildItem $installedModel -Filter '*.old-20260103000000').Count -eq 1) 'a changed file is renamed aside'
    Assert-That ((Get-Content (Join-Path $installedModel $ModelFileNames[1])) -eq 'tokenizer v2') 'the new file replaced it'
    Remove-AsideLeftovers $install
    Assert-That (@(Get-ChildItem $install -Recurse -Filter '*.old-*').Count -eq 0) 'leftovers are removed recursively'

    $decoyDir = Join-Path $root 'elsewhere'
    New-Item -ItemType Directory -Force -Path $decoyDir | Out-Null
    $decoyExe = Join-Path $decoyDir $ServerExeName
    Copy-Item $fakeServerSource $decoyExe
    $decoy = Start-Fake $decoyExe
    Start-InstalledServer $install @('-t', '127.0.0.1')
    $found = @()
    for ($i = 0; $i -lt 50 -and $found.Count -eq 0; $i++) {
        Start-Sleep -Milliseconds 100
        $found = @(Get-InstalledServerProcesses $install)
    }
    Assert-That ($found.Count -eq 1) 'only the process in the install folder is found'
    Stop-InstalledServer $install
    Assert-That (@(Get-InstalledServerProcesses $install).Count -eq 0) 'the installed server is stopped'
    Assert-That (-not $decoy.HasExited) 'a server running from another folder is left alone'
    Stop-InstalledServer $install
    Assert-That $true 'stopping when none is running does not fail'

    # A real child, started the way the scripts relaunch themselves, from a folder with a space and Japanese.
    $spaced = Join-Path $root (-join ([char[]](0x5C71, 0x7530, 0x20, 0x592A, 0x90CE, 0x20, 0x74, 0x65, 0x73, 0x74)))
    New-Item -ItemType Directory -Force -Path $spaced | Out-Null
    $child = Join-Path $spaced 'child.ps1'
    $marker = Join-Path $root 'child-ran.txt'
    Set-Content -Path $child -Value 'param([string]$Out, [switch]$Flag); Set-Content -Path $Out -Value "ran flag=$Flag"'
    $shell = (Get-Process -Id $PID).Path
    $childArgs = Get-RelaunchArguments $child @('-Out', ('"' + $marker + '"'), '-Flag')
    $proc = Start-Process $shell -ArgumentList $childArgs -Wait -PassThru -WindowStyle Hidden
    Assert-That ($proc.ExitCode -eq 0 -and (Test-Path $marker)) 'a script under a folder with a space and Japanese relaunches'
    Assert-That ((Get-Content $marker) -eq 'ran flag=True') 'its switch arrives'

    Assert-That ((Get-RunCommand $install) -eq ('"' + $install + '\lime-server.exe"')) 'the Run value is a quoted path'
} finally {
    Get-Process -Name $ServerProcessName -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -and $_.Path.StartsWith($root, [StringComparison]::OrdinalIgnoreCase) } |
        Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 300
    Remove-Item -Recurse -Force $root -ErrorAction SilentlyContinue
}

if ($failures -gt 0) { Write-Host "$failures check(s) failed."; exit 1 }
Write-Host 'All checks passed.'
