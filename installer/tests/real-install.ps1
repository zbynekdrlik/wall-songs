<#
.SYNOPSIS
  Installs a real bundle on a machine that has no wall-songs, checks that it draws and that the
  watchdog brings it back, installs over it and removes it. For the CI runner.
#>
param([Parameter(Mandatory)] [string]$Bundle)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if (Test-Path (Join-Path $env:ProgramData 'wall-songs')) { throw 'wall-songs is installed here' }
$Bundle = (Resolve-Path $Bundle).Path
Import-Module (Join-Path $Bundle 'WallSongs.Install.psm1') -Force
$root = Join-Path $env:RUNNER_TEMP 'wall-songs root'
$version = Get-ExeVersion (Join-Path $Bundle 'wall-songs.exe')
$user = "$env:COMPUTERNAME\$env:USERNAME"

function Assert([bool]$Holds, [string]$What) {
    if (-not $Holds) { throw "not true: $What" }
    Write-Host "ok: $What"
}

try {
    $status = & (Join-Path $Bundle 'install.ps1') -Root $root -User $user | Out-String | ConvertFrom-Json
    Assert ($status.version -eq $version) "version $version answers"
    Assert ($status.engine.state -eq 'drawing') "it draws on $($status.engine.adapter)"
    Assert ($status.output.state -eq 'unavailable' -and $status.output.error -match 'NDI') 'without NDI it says so'
    Assert ((Get-CurrentVersion $root) -eq $version) 'the version is the current one'
    Assert (@(Get-ChildItem (Join-Path $root 'logs') -Filter 'wall-songs.*.log').Count -eq 1) 'there is a log'
    $priority = (Get-Process -Name 'wall-songs').PriorityClass
    Assert ("$priority" -eq 'Normal') "the priority of the engine is $priority"

    Stop-Process -Name 'wall-songs' -Force
    Wait-WallSongs -Root $root -Version $version -WaitS 150 | Out-Null
    Assert $true 'the watchdog started the engine again'

    & (Join-Path $Bundle 'install.ps1') -Root $root -User $user | Out-Null
    Assert (@(Get-Process -Name 'wall-songs').Count -eq 1) 'installed over a running engine, one engine runs'
} finally {
    Get-ChildItem (Join-Path $root 'logs') -File -ErrorAction SilentlyContinue | ForEach-Object {
        Write-Host "--- $($_.Name)"
        Get-Content $_.FullName | Write-Host
    }
}
& (Join-Path $Bundle 'uninstall.ps1') -Root $root
Assert (-not (Get-Process -Name 'wall-songs', 'wall-songs-tray' -ErrorAction SilentlyContinue)) 'nothing runs any more'
Assert (-not (Get-ScheduledTask -TaskPath '\wall-songs\' -ErrorAction SilentlyContinue)) 'the tasks are gone'
Assert (Test-Path (Join-Path $root 'config.toml')) 'the configuration stays'
