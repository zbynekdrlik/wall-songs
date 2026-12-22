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

function Wait-Until([scriptblock]$Holds, [string]$What, [int]$WaitS = 30) {
    $end = (Get-Date).AddSeconds($WaitS)
    while (-not (& $Holds)) {
        if ((Get-Date) -gt $end) { throw "not true after $WaitS s: $What" }
        Start-Sleep -Milliseconds 500
    }
    Write-Host "ok: $What"
}

function Get-SoundState {
    (Invoke-RestMethod "http://127.0.0.1:$(Get-ServicePort $root)/api/status" -TimeoutSec 3).sound.state
}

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

    $ears = Join-Path $root 'ears\wall-songs-ears.exe'
    Assert ((Get-Process -Name 'wall-songs-ears').Path -eq $ears) 'the ears run at their own path'
    Assert ((Get-ExeVersion $ears) -eq $version) 'the ears are of this version'
    Assert ($status.sound.state -eq 'unset') 'without [sound] the state says so'
    $log = Get-Content (Join-Path $root 'logs\install.log') -Raw
    Assert ($log -match 'sound: unset') 'the log of the installer says it as well'
    # A network card that is not there: the state can only come from the ears.
    Add-Content (Join-Path $root 'config.toml') "`n[sound]`ndevice = `"test`"`ninterface = `"no such card`""
    Wait-Until { (Get-SoundState) -eq 'waiting' } 'the ears take the configuration over and tell the service'

    Stop-Process -Name 'wall-songs-ears' -Force
    Stop-Process -Name 'wall-songs' -Force
    Wait-WallSongs -Root $root -Version $version -WaitS 150 | Out-Null
    Assert $true 'the watchdog started the engine again'
    Wait-Until { (Get-SoundState) -eq 'waiting' } 'and the ears'

    & (Join-Path $Bundle 'install.ps1') -Root $root -User $user | Out-Null
    Assert (@(Get-Process -Name 'wall-songs').Count -eq 1) 'installed over a running engine, one engine runs'
    Assert (@(Get-Process -Name 'wall-songs-ears').Count -eq 1) 'and one pair of ears'
} finally {
    Get-ChildItem (Join-Path $root 'logs') -File -ErrorAction SilentlyContinue | ForEach-Object {
        Write-Host "--- $($_.Name)"
        Get-Content $_.FullName | Write-Host
    }
}
& (Join-Path $Bundle 'uninstall.ps1') -Root $root
Assert (-not (Get-Process -Name 'wall-songs', 'wall-songs-ears', 'wall-songs-tray' -ErrorAction SilentlyContinue)) 'nothing runs any more'
Assert (-not (Get-ScheduledTask -TaskPath '\wall-songs\' -ErrorAction SilentlyContinue)) 'the tasks are gone'
Assert (Test-Path (Join-Path $root 'config.toml')) 'the configuration stays'
