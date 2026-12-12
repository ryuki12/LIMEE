# Makes the GitHub labels of the repository match the table below. Safe to run again.
# Renames old labels first so the Issues that carry them move to the new names, then
# creates or updates every label in the table. Labels not in the table are left alone.
#
#   pwsh -NoProfile -File scripts/sync-labels.ps1            # apply
#   pwsh -NoProfile -File scripts/sync-labels.ps1 -WhatIf    # show what would run, change nothing
#
# Needs the GitHub CLI (`gh`) signed in with permission to edit labels.

[CmdletBinding(SupportsShouldProcess)]
param([string]$Repo = 'ryuki12/LIMEE')

$ErrorActionPreference = 'Stop'

# Old name -> new name.
$Renames = [ordered]@{
    'bug'           = 'type: bug'
    'enhancement'   = 'type: feature'
    'documentation' = 'type: docs'
    'accessibility' = 'area: accessibility'
}

$Labels = @(
    @{ Name = 'type: bug';     Color = 'd73a4a'; Description = '不具合' }
    @{ Name = 'type: feature'; Color = '1d76db'; Description = '新しい機能（議論で合意したもの）' }
    @{ Name = 'type: docs';    Color = '0075ca'; Description = '文書の追加・修正' }
    @{ Name = 'type: chore';   Color = 'c5def5'; Description = 'ビルド、CI、依存関係などの雑務' }

    @{ Name = 'state: needs triage'; Color = 'fbca04'; Description = 'メンテナーが未確認。フォームから来た Issue に自動で付く' }
    @{ Name = 'state: confirmed';    Color = '0e8a16'; Description = '再現できた' }
    @{ Name = 'state: needs design'; Color = 'd876e3'; Description = '方針が未決。PR を出さないでほしい' }
    @{ Name = 'state: blocked';      Color = 'b60205'; Description = '他の作業や外部の事情で止まっている' }

    @{ Name = 'area: romaji';         Color = 'bfd4f2'; Description = 'ローマ字からかなへの変換' }
    @{ Name = 'area: conversion';     Color = 'bfd4f2'; Description = '辞書と変換（かな漢字変換の結果）' }
    @{ Name = 'area: candidates';     Color = 'bfd4f2'; Description = '候補一覧と文節の操作' }
    @{ Name = 'area: learning';       Color = 'bfd4f2'; Description = '選んだ変換の学習' }
    @{ Name = 'area: english';        Color = 'bfd4f2'; Description = '英単語の入力' }
    @{ Name = 'area: tsf';            Color = 'bfd4f2'; Description = 'Windows TSF（lime-tsf、キー処理、候補ウィンドウ）' }
    @{ Name = 'area: server';         Color = 'bfd4f2'; Description = 'ニューラル変換のサーバーとクライアント' }
    @{ Name = 'area: install';        Color = 'bfd4f2'; Description = 'インストール、登録、配布' }
    @{ Name = 'area: ci';             Color = 'bfd4f2'; Description = 'CI、リリース、GitHub の設定' }
    @{ Name = 'area: accessibility';  Color = 'bfd4f2'; Description = 'アクセシビリティ' }

    @{ Name = 'priority: high'; Color = 'ff9f1c'; Description = '優先して直したい' }

    @{ Name = 'good first issue'; Color = '7057ff'; Description = '初めての貢献におすすめ。断りなく着手してよい' }
    @{ Name = 'help wanted';      Color = '008672'; Description = '手伝ってほしい。断りなく着手してよい' }

    @{ Name = 'duplicate'; Color = 'cfd3d7'; Description = '既にある Issue と同じ' }
    @{ Name = 'wontfix';   Color = 'ffffff'; Description = '対応しない（方針に合わない、など）' }
    @{ Name = 'invalid';   Color = 'e4e669'; Description = '内容が不正確、または Issue として扱えない' }
)

function Invoke-Gh {
    param([string[]]$GhArgs)
    & gh @GhArgs
    if ($LASTEXITCODE -ne 0) { throw "gh $($GhArgs -join ' ') failed with exit code $LASTEXITCODE" }
}

$existing = @(& gh label list --repo $Repo --limit 500 --json name --jq '.[].name')
if ($LASTEXITCODE -ne 0) { throw "gh label list failed with exit code $LASTEXITCODE" }

foreach ($old in $Renames.Keys) {
    $new = $Renames[$old]
    if ($existing -cnotcontains $old) {
        Write-Host "skip rename: '$old' does not exist"
        continue
    }
    if ($existing -ccontains $new) {
        Write-Warning "skip rename: both '$old' and '$new' exist; merge them by hand"
        continue
    }
    if ($PSCmdlet.ShouldProcess($Repo, "rename label '$old' -> '$new'")) {
        Invoke-Gh @('label', 'edit', $old, '--repo', $Repo, '--name', $new)
    }
}

foreach ($label in $Labels) {
    if ($PSCmdlet.ShouldProcess($Repo, "create or update label '$($label.Name)'")) {
        Invoke-Gh @('label', 'create', $label.Name, '--repo', $Repo, '--color', $label.Color,
            '--description', $label.Description, '--force')
    }
}
