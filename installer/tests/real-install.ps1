<#
.SYNOPSIS
  Installs a real bundle on a machine that has no wall-songs, checks that it draws and that its
  tasks bring it back, installs over it and removes it. For the CI runner.
#>
param([Parameter(Mandatory)] [string]$Bundle)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if (Test-Path (Join-Path $env:ProgramData 'wall-songs')) { throw 'wall-songs is installed here' }
$Bundle = (Resolve-Path $Bundle).Path
Import-Module (Join-Path $Bundle 'Wstack.Install.psm1') -Force
# What the installer does not protect has the rights of the folder above, and where it is installed
# for real that is ProgramData. The folder for temporary files of a runner has not always the same.
$root = Join-Path $env:ProgramData 'wall-songs root'
$user = "$env:COMPUTERNAME\$env:USERNAME"
$version = Get-BundleVersion $Bundle
$app = Read-App $Bundle $root $user

function Wait-Until([scriptblock]$Holds, [string]$What, [int]$WaitS = 30) {
    $end = (Get-Date).AddSeconds($WaitS)
    while (-not (& $Holds)) {
        if ((Get-Date) -gt $end) { throw "not true after $WaitS s: $What" }
        Start-Sleep -Milliseconds 500
    }
    Write-Host "ok: $What"
}

function Get-Api([string]$Name) { Get-Address $app "/api/$Name" }

function Get-Status { Invoke-RestMethod (Get-Api 'status') -TimeoutSec 3 }

function Get-SoundState { (Get-Status).sound.state }

# The icon belongs to the user, and so does its log.
function Get-IconLog {
    Get-ChildItem (Join-Path $env:LOCALAPPDATA 'wall-songs\logs') -Filter 'tray.*.log' -ErrorAction SilentlyContinue
}

function Set-State([string]$State) {
    $body = @{ state = $State } | ConvertTo-Json
    Invoke-RestMethod (Get-Api 'state') -Method Put -ContentType 'application/json' -Body $body -TimeoutSec 10
}

function Assert([bool]$Holds, [string]$What) {
    if (-not $Holds) { throw "not true: $What" }
    Write-Host "ok: $What"
}

# What every user of the computer may do with a file or a folder of ours; 2 is to write. The groups
# are Users, the users who have logged on, and everyone.
function Get-UserRights([string]$Name) {
    $sid = [Security.Principal.SecurityIdentifier]
    $rights = 0
    foreach ($rule in (Get-Acl (Join-Path $root $Name)).GetAccessRules($true, $true, $sid)) {
        if ($rule.IdentityReference.Value -in 'S-1-5-32-545', 'S-1-5-11', 'S-1-1-0') { $rights = $rights -bor [int]$rule.FileSystemRights }
    }
    $rights
}

try {
    # As the installer of up to 1.10.6 has made them.
    $rules = 'wall-songs', 'wall-songs ears', 'wall-songs switch'
    $rules | ForEach-Object { New-NetFirewallRule -Name $_ -DisplayName $_ -Program 'C:\old.exe' | Out-Null }
    $status = & (Join-Path $Bundle 'install.ps1') -Root $root -User $user | Out-String | ConvertFrom-Json
    Assert ($status.version -eq $version) "version $version answers"
    Assert ($status.engine.state -eq 'drawing') "it draws on $($status.engine.adapter)"
    Assert ($status.output.state -eq 'unavailable' -and $status.output.error -match 'NDI') 'without NDI it says so'
    Assert ((Get-CurrentVersion $app) -eq $version) 'the version is the current one'
    Assert (-not (Get-NetFirewallRule -Name $rules -ErrorAction SilentlyContinue)) 'the firewall rules of the old installer are gone'
    $from = @(Get-NetFirewallRule -Group 'wall-songs' | Get-NetFirewallAddressFilter | ForEach-Object RemoteAddress)
    Assert ("$from" -eq 'LocalSubnet LocalSubnet LocalSubnet') "the engine, the ears and the switch are reached from: $from"
    foreach ($name in 'logs', 'songs', 'config.toml', 'ears\state') { Assert ((Get-UserRights $name) -band 2) "the programs can write $name" }
    foreach ($name in 'app', 'ears', 'ears\wall-songs-ears.exe', 'current.txt') {
        Assert (-not ((Get-UserRights $name) -band 2)) "only administrators write $name, $((Get-Acl (Join-Path $root $name)).Sddl)"
    }
    Assert ((Get-UserRights 'tls') -eq 0) 'nobody else looks into tls'
    Assert (@(Get-ChildItem (Join-Path $root 'logs') -Filter 'wall-songs.*.log').Count -eq 1) 'there is a log'
    Wait-Until { "$(Get-IconLog | Get-Content -Raw)" -match "the icon says .*wall-songs v$version" } 'the icon says how wall-songs is'
    Assert (@(Get-Process -Name 'wall-songs-tray').Count -eq 1) 'one icon runs'
    $priority = (Get-Process -Name 'wall-songs').PriorityClass
    Assert ("$priority" -eq 'Normal') "the priority of the engine is $priority"

    $ears = Join-Path $root 'ears\wall-songs-ears.exe'
    Assert ((Get-Process -Name 'wall-songs-ears').Path -eq $ears) 'the ears run at their own path'
    Assert ($status.sound.state -eq 'unset') 'without [sound] the state says so'
    # Sources for the wall, and a network card that is not there: the state can only come from the
    # programs beside the engine.
    Add-Content (Join-Path $root 'config.toml') "`n[wall]`n[sound]`ndevice = `"test`"`ninterface = `"no such card`""
    Wait-Until { (Get-SoundState) -eq 'waiting' } 'the ears take the configuration over and tell the service'

    Stop-Process -Name 'wall-songs-ears' -Force
    Stop-Process -Name 'wall-songs-switch' -Force
    Stop-Process -Name 'wall-songs-tray' -Force
    Stop-Process -Name 'wall-songs' -Force
    $app.WaitS = 150
    Wait-App $app $version | Out-Null
    Assert $true 'its task started the engine again'
    # Each has a task of its own, and each looks at its own second.
    Wait-Until { (Get-SoundState) -eq 'waiting' } 'and the ears' 90
    Wait-Until { (Get-Status).wall.error -match 'NDI' } 'and the switch, which says that there is no NDI here' 90
    # A second one would end at once, but it would have said that it starts.
    $starts = { @(Get-ChildItem (Join-Path $root 'logs') -Filter '*.log' | Select-String -Pattern 'wall-songs(-ears|-switch)? starting').Count }
    $before = & $starts
    Assert ($before -ge 6) "each of the three said twice that it starts: $before"
    Start-Sleep -Seconds 65
    Assert ((& $starts) -eq $before) 'while they run, the tasks start nothing'
    Assert (-not (Get-Process -Name 'wall-songs-tray' -ErrorAction SilentlyContinue)) 'who has ended the icon does not get it back'

    # The engine replaces the file that the installer made. The user here can have the rights of an
    # administrator; that it may do so without them is what Get-UserRights says.
    $read = Invoke-WebRequest (Get-Api 'config') -UseBasicParsing -TimeoutSec 3
    $changed = $read.Content -replace '"fps":60', '"fps":50'
    Assert ($changed -ne $read.Content) 'the settings can be read'
    $tag = @{ 'If-Match' = "$($read.Headers['ETag'])" }
    $now = Invoke-RestMethod (Get-Api 'config') -Method Put -ContentType 'application/json' -Headers $tag -Body $changed -TimeoutSec 10
    Assert ($now.fps -eq 50) 'and changed'
    $file = Get-Content (Join-Path $root 'config.toml') -Raw
    Assert ($file -match '(?m)^fps = 50' -and $file -match '# wall-songs. Every key is optional') 'the remarks in config.toml stay'
    Wait-Until { (Get-Status).engine.fps -eq 50 } 'the picture follows the settings' 60

    Assert ((Set-State 'off').state -eq 'off') 'it can be turned off'
    # After the old installer nobody knows either that somebody has changed config.toml.
    Remove-Item (Join-Path $root 'app\files.json')
    $status = & (Join-Path $Bundle 'install.ps1') -Root $root -User $user | Out-String | ConvertFrom-Json
    Assert ($status.version -eq $version -and $status.state -eq 'off') 'an update leaves it off'
    Assert ((Get-Status).engine.pictures -eq 0) 'and nothing is drawn'
    Assert ((Get-Content (Join-Path $root 'config.toml') -Raw) -eq $file) 'nor does it change config.toml'
    Assert ((Get-UserRights 'config.toml.new') -band 2) 'the engine can write over the one that lies beside it'
    Assert ((Set-State 'on').state -eq 'on') 'it can be turned on'
    Wait-Until { (Get-Status).engine.state -eq 'drawing' } 'it draws again' 60
    Wait-Until { (Get-SoundState) -eq 'waiting' } 'the ears listen again'

    & (Join-Path $Bundle 'install.ps1') -Root $root -User $user | Out-Null
    Assert (@(Get-Process -Name 'wall-songs').Count -eq 1) 'installed over a running engine, one engine runs'
    Assert (@(Get-Process -Name 'wall-songs-ears').Count -eq 1) 'and one pair of ears'
    Assert (@(Get-Process -Name 'wall-songs-switch').Count -eq 1) 'and one switch'
    Assert (@(Get-Process -Name 'wall-songs-tray').Count -eq 1) 'and one icon'
    $log = Get-ChildItem (Join-Path $root 'logs') -Filter 'wall-songs.*.log' | Get-Content -Raw
    Assert ("$log" -match 'somebody is about to end this program') 'the wall was left before'
    # This user has been logged on for long. That the page gets a window is told by the tests of ws-tray.
    $icon = "$(Get-IconLog | Get-Content -Raw)"
    Assert ($icon -match 'the user logged on so long ago logon=Ok') 'the icon knows when the user logged on'
    Assert ($icon -notmatch ' opened .*/live') 'an install opens no page over the work of somebody'
} finally {
    $logs = @(Get-ChildItem (Join-Path $root 'logs') -File -ErrorAction SilentlyContinue) + @(Get-IconLog)
    $logs | ForEach-Object {
        Write-Host "--- $($_.Name)"
        Get-Content $_.FullName | Write-Host
    }
}
& (Join-Path $Bundle 'uninstall.ps1') -Root $root
Assert (-not (Get-Process -Name 'wall-songs', 'wall-songs-ears', 'wall-songs-switch', 'wall-songs-tray' -ErrorAction SilentlyContinue)) 'nothing runs any more'
Assert (-not (Get-ScheduledTask -TaskPath '\wall-songs\' -ErrorAction SilentlyContinue)) 'the tasks are gone'
Assert (Test-Path (Join-Path $root 'config.toml')) 'the configuration stays'
