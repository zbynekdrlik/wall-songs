# What install.ps1 and uninstall.ps1 do, in functions, so that Pester can test them on the
# Windows runner. Written for Windows PowerShell 5.1.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$script:TaskPath = '\wall-songs\'
$script:EngineTask = 'wall-songs engine'
$script:WatchdogTask = 'wall-songs watchdog'
$script:TrayTask = 'wall-songs tray'
$script:FirewallRule = 'wall-songs'
$script:DefaultPort = 8940

function Write-InstallLog([string]$Root, [string]$Message) {
    $line = '{0:yyyy-MM-ddTHH:mm:ss} {1}' -f (Get-Date), $Message
    Write-Host $line
    New-Item -ItemType Directory -Force (Join-Path $Root 'logs') | Out-Null
    Add-Content -Path (Join-Path $Root 'logs\install.log') -Value $line
}

# The programs have no console: '& exe --version' would return before they print, so the output
# goes through a file.
function Get-ExeVersion([string]$Exe) {
    $out = [IO.Path]::GetTempFileName()
    try {
        $p = Start-Process -FilePath $Exe -ArgumentList '--version' -NoNewWindow -Wait -PassThru -RedirectStandardOutput $out
        if ($p.ExitCode -ne 0) { throw "$Exe --version ended with $($p.ExitCode)" }
        $version = "$(Get-Content $out -Raw)".Trim()
    } finally {
        Remove-Item $out -ErrorAction SilentlyContinue
    }
    if ($version -notmatch '^\d+\.\d+\.\d+$') { throw "unexpected version '$version' from $Exe" }
    $version
}

# The port is a key of the first, nameless part of config.toml.
function Get-ServicePort([string]$Root) {
    $config = Join-Path $Root 'config.toml'
    if (Test-Path $config) {
        foreach ($line in Get-Content $config) {
            if ($line -match '^\s*\[') { break }
            if ($line -match '^\s*port\s*=\s*(\d+)') { return [int]$Matches[1] }
        }
    }
    $script:DefaultPort
}

function Get-DefaultConfig {
@'
# wall-songs. Every key is optional; these are the values used without it.
# port = 8940
# width = 1920
# height = 1080
# fps = 60

# Every file in the folder songs is loaded. decks.toml says which deck of Ableton is which song,
# one line a deck: 6 = 900. Changed songs, themes and decks are taken over without a restart.

# This song plays by itself until the first note. Without it the picture is empty until then;
# only while the folder songs is empty, the built-in sample plays.
# song = "songs/900.toml"

# The style of the event; without it that of the sample. Paths are seen from this folder.
# theme = "themes/sample.toml"

# [ndi]
# name = "TXT"

# How the name of the MIDI port begins on which the notes of Ableton come.
# [midi]
# port = "Ableton-FOH"

# Where AbleSet answers: the page then says how ready the songs of the nearest event are.
# [ableset]
# url = "http://ableset"

# Where Presenter answers, and its library with the songs of the band. Its slides are shown for
# the songs that have no animated text, and compared with the animated texts of the others.
# [presenter]
# url = "http://presenter"
# library = "NEW LEVEL"
'@
}

function Get-CurrentVersion([string]$Root) {
    $file = Join-Path $Root 'current.txt'
    if (Test-Path $file) { "$(Get-Content $file -Raw)".Trim() } else { '' }
}

# Versions to delete: all but the current one and the one to go back to.
function Get-PrunableVersions([string[]]$Versions, [string]$Current, [string]$Previous) {
    @($Versions | Where-Object { $_ -ne $Current -and $_ -ne $Previous })
}

# Every version has a folder of its own, so the one before stays whole for a way back.
function Install-AppFiles([string]$Source, [string]$Root, [string]$Version) {
    $dir = Join-Path $Root "app\$Version"
    New-Item -ItemType Directory -Force $dir | Out-Null
    # Going back installs from app\<version> itself; then there is nothing to copy.
    if ((Resolve-Path $Source).Path.TrimEnd('\') -ne (Resolve-Path $dir).Path.TrimEnd('\')) {
        Copy-Item (Join-Path $Source '*') $dir -Recurse -Force
    }
    $config = Join-Path $Root 'config.toml'
    if (-not (Test-Path $config)) { Set-Content -Path $config -Value (Get-DefaultConfig) }
    $dir
}

# After a successful start: this version is the current one, older ones go.
function Complete-Install([string]$Root, [string]$Version) {
    $previous = Get-CurrentVersion $Root
    if ($previous -eq $Version) {
        # The same version again: keep the newest other one as the way back.
        $others = @(Get-ChildItem (Join-Path $Root 'app') -Directory | ForEach-Object Name | Where-Object { $_ -ne $Version })
        $previous = "$($others | Sort-Object { [version]$_ } | Select-Object -Last 1)"
    }
    Set-Content -Path (Join-Path $Root 'current.txt') -Value $Version -NoNewline
    $versions = @(Get-ChildItem (Join-Path $Root 'app') -Directory | ForEach-Object Name)
    foreach ($old in Get-PrunableVersions -Versions $versions -Current $Version -Previous $previous) {
        Remove-Item (Join-Path $Root "app\$old") -Recurse -Force
        Write-InstallLog $Root "removed the old version $old"
    }
}

# The engine runs as the desktop user without administrator rights, but the installer makes the
# folders as one, and an administrator may have copied songs there. The engine writes its logs, and
# the songs that an AI gives it. The files that are there already inherit the right.
# S-1-5-32-545 is the group Users in every language of Windows.
function Grant-WriteAccess([string]$Root) {
    foreach ($name in 'logs', 'songs') {
        $dir = Join-Path $Root $name
        New-Item -ItemType Directory -Force $dir | Out-Null
        & icacls.exe $dir /grant '*S-1-5-32-545:(OI)(CI)M' /Q | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "icacls ended with $LASTEXITCODE for $dir" }
    }
}

# In the session of the desktop user, because the graphics card belongs to it. Priority 4 is the
# normal class: the default of a task is below normal, and high would take time from Arena.
function Register-EngineTask([string]$Exe, [string]$Root, [string]$User) {
    $action = New-ScheduledTaskAction -Execute $Exe -Argument "--root `"$Root`"" -WorkingDirectory (Split-Path $Exe)
    $trigger = New-ScheduledTaskTrigger -AtLogOn -User $User
    $principal = New-ScheduledTaskPrincipal -UserId $User -LogonType Interactive -RunLevel Limited
    $settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries `
        -StartWhenAvailable -ExecutionTimeLimit ([TimeSpan]::Zero) -MultipleInstances IgnoreNew -Priority 4
    Register-ScheduledTask -TaskPath $script:TaskPath -TaskName $script:EngineTask -Action $action `
        -Trigger $trigger -Principal $principal -Settings $settings -Force | Out-Null
}

# No restart: Exit in the menu of the icon is a decision of the user.
function Register-TrayTask([string]$Exe, [string]$User) {
    $action = New-ScheduledTaskAction -Execute $Exe -WorkingDirectory (Split-Path $Exe)
    $trigger = New-ScheduledTaskTrigger -AtLogOn -User $User
    $principal = New-ScheduledTaskPrincipal -UserId $User -LogonType Interactive -RunLevel Limited
    $settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries `
        -ExecutionTimeLimit ([TimeSpan]::Zero) -MultipleInstances IgnoreNew
    Register-ScheduledTask -TaskPath $script:TaskPath -TaskName $script:TrayTask -Action $action `
        -Trigger $trigger -Principal $principal -Settings $settings -Force | Out-Null
}

# Every minute, as SYSTEM: starts the engine when it does not run. The engine recovers from its
# own errors; this is for the case that the whole process is gone.
function Register-WatchdogTask([string]$Root) {
    $script = Join-Path $Root 'watchdog.ps1'
    Set-Content -Path $script -Value @"
`$ErrorActionPreference = 'Stop'
if (-not (Get-Process -Name 'wall-songs' -ErrorAction SilentlyContinue)) {
    Add-Content -Path '$Root\logs\watchdog.log' -Value ('{0:yyyy-MM-ddTHH:mm:ss} the engine does not run, starting it' -f (Get-Date))
    Start-ScheduledTask -TaskPath '$($script:TaskPath)' -TaskName '$($script:EngineTask)'
}
"@
    $action = New-ScheduledTaskAction -Execute 'powershell.exe' `
        -Argument "-NoProfile -NonInteractive -ExecutionPolicy Bypass -File `"$script`""
    $trigger = New-ScheduledTaskTrigger -Once -At (Get-Date).AddMinutes(1) -RepetitionInterval (New-TimeSpan -Minutes 1)
    $principal = New-ScheduledTaskPrincipal -UserId 'S-1-5-18' -LogonType ServiceAccount -RunLevel Highest
    $settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries `
        -StartWhenAvailable -ExecutionTimeLimit (New-TimeSpan -Minutes 1) -MultipleInstances IgnoreNew
    Register-ScheduledTask -TaskPath $script:TaskPath -TaskName $script:WatchdogTask -Action $action `
        -Trigger $trigger -Principal $principal -Settings $settings -Force | Out-Null
}

# The page and the NDI stream for the local network only. The rule names the exe, whose folder
# changes with the version.
function Set-FirewallRule([string]$Exe) {
    Remove-NetFirewallRule -Name $script:FirewallRule -ErrorAction SilentlyContinue
    New-NetFirewallRule -Name $script:FirewallRule -DisplayName 'wall-songs' -Direction Inbound `
        -Action Allow -Program $Exe -RemoteAddress LocalSubnet -Profile Any | Out-Null
}

# Points the tasks and the firewall at one version.
function Register-Version([string]$Root, [string]$Version, [string]$User) {
    $exe = Join-Path $Root "app\$Version\wall-songs.exe"
    Set-FirewallRule -Exe $exe
    Register-EngineTask -Exe $exe -Root $Root -User $User
    Register-TrayTask -Exe (Join-Path $Root "app\$Version\wall-songs-tray.exe") -User $User
    Register-WatchdogTask -Root $Root
}

function Start-WallSongs {
    foreach ($task in $script:EngineTask, $script:TrayTask) {
        Start-ScheduledTask -TaskPath $script:TaskPath -TaskName $task
    }
}

# Stops the engine and the icon and waits until they are gone: until then their files are locked.
# The watchdog goes first, or it would start the engine again meanwhile.
function Stop-WallSongs([string]$Root, [int]$WaitS = 15) {
    foreach ($task in $script:WatchdogTask, $script:EngineTask, $script:TrayTask) {
        Disable-ScheduledTask -TaskPath $script:TaskPath -TaskName $task -ErrorAction SilentlyContinue | Out-Null
    }
    foreach ($p in Get-Process -Name 'wall-songs', 'wall-songs-tray' -ErrorAction SilentlyContinue) {
        Write-InstallLog $Root "stopping $($p.ProcessName), process $($p.Id)"
        Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
        $end = (Get-Date).AddSeconds($WaitS)
        while (Get-Process -Id $p.Id -ErrorAction SilentlyContinue) {
            if ((Get-Date) -gt $end) { throw "process $($p.Id) did not end within $WaitS s" }
            Start-Sleep -Milliseconds 200
        }
    }
}

# Waits until the service answers with this version and draws. Returns its state.
function Wait-WallSongs([string]$Root, [string]$Version, [int]$WaitS = 60) {
    $uri = "http://127.0.0.1:$(Get-ServicePort $Root)/api/status"
    $end = (Get-Date).AddSeconds($WaitS)
    $last = 'no answer'
    while ((Get-Date) -lt $end) {
        try {
            $status = Invoke-RestMethod -Uri $uri -TimeoutSec 3
            if ($status.version -eq $Version -and $status.engine.state -eq 'drawing') { return $status }
            $last = "version $($status.version), engine $($status.engine.state) $($status.engine.error)"
        } catch {
            $last = $_.Exception.Message
        }
        Start-Sleep -Milliseconds 500
    }
    throw "wall-songs $Version does not draw after $WaitS s: $last"
}

function Install-WallSongs([string]$Source, [string]$Root, [string]$User, [int]$WaitS = 60) {
    foreach ($exe in 'wall-songs.exe', 'wall-songs-tray.exe') {
        if (-not (Test-Path (Join-Path $Source $exe))) { throw "$Source has no $exe" }
    }
    $version = Get-ExeVersion (Join-Path $Source 'wall-songs.exe')
    $previous = Get-CurrentVersion $Root
    Write-InstallLog $Root "installing $version for $User, before it: '$previous'"
    Grant-WriteAccess $Root
    try {
        Stop-WallSongs $Root
        Install-AppFiles -Source $Source -Root $Root -Version $version | Out-Null
        Register-Version -Root $Root -Version $version -User $User
        Start-WallSongs
        $status = Wait-WallSongs -Root $Root -Version $version -WaitS $WaitS
    } catch {
        Write-InstallLog $Root "the installation of $version failed: $($_.Exception.Message)"
        if ($previous -and (Test-Path (Join-Path $Root "app\$previous\wall-songs.exe"))) {
            Write-InstallLog $Root "going back to $previous"
            Stop-WallSongs $Root
            Register-Version -Root $Root -Version $previous -User $User
            Start-WallSongs
        }
        throw
    }
    Complete-Install -Root $Root -Version $version
    Write-InstallLog $Root "$version draws on $($status.engine.adapter); NDI $($status.output.name): $($status.output.state) $($status.output.error)"
    $status
}

# Takes wall-songs out of the machine. The songs, the configuration and the logs stay.
function Uninstall-WallSongs([string]$Root) {
    Stop-WallSongs $Root
    foreach ($task in $script:WatchdogTask, $script:EngineTask, $script:TrayTask) {
        Unregister-ScheduledTask -TaskPath $script:TaskPath -TaskName $task -Confirm:$false -ErrorAction SilentlyContinue
    }
    Remove-NetFirewallRule -Name $script:FirewallRule -ErrorAction SilentlyContinue
    Write-InstallLog $Root "removed the tasks and the firewall rule; $Root stays"
}

Export-ModuleMember -Function *
