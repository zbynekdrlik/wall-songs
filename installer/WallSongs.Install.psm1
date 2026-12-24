# What install.ps1 and uninstall.ps1 do, in functions, so that Pester can test them on the
# Windows runner. Written for Windows PowerShell 5.1.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$script:TaskPath = '\wall-songs\'
$script:EngineTask = 'wall-songs engine'
$script:WatchdogTask = 'wall-songs watchdog'
$script:TrayTask = 'wall-songs tray'
$script:EarsTask = 'wall-songs ears'
$script:SwitchTask = 'wall-songs switch'
$script:FirewallRule = 'wall-songs'
$script:EarsFirewallRule = 'wall-songs ears'
$script:SwitchFirewallRule = 'wall-songs switch'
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

# Every file in the folder songs is loaded. The note of a deck asks for the song one below it;
# decks.toml has the decks with another song, one line a deck: 6 = 900. Changed songs, themes and
# decks are taken over without a restart.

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
# The computer that sends them, and the port of its connection with this one (Bome Network has
# 37000). With it the page and the check of the rig say when that computer is not connected.
# from = "foh:37000"

# The Dante device that receives the band for the motions: its name in the Dante network and the
# network card, by its name in Windows or by its address. Without this part there is no sound.
# What it receives is patched in Dante Controller. A change is taken over without a restart.
# [sound]
# device = "wall-songs"
# interface = "Dante"
# channels = ["L", "R"]
# rate = 96000

# Where AbleSet answers: the page then says how ready the songs of the nearest event are.
# [ableset]
# url = "http://ableset"

# Where Presenter answers, and its library with the songs of the band. Its slides are shown for
# the songs that have no animated text, and compared with the animated texts of the others.
# [presenter]
# url = "http://presenter"
# library = "NEW LEVEL"

# With it one tap on the page changes what the wall shows: Resolume on this PC, or wall-songs. The
# first two are the names that the wall takes already. Resolume has to send under the other two:
# in its Advanced Output the screens TXT and BG get the names Resolume TXT and Resolume BG.
# [wall]
# texts = "Arena - TXT"
# background = "Arena - BG"
# resolume_texts = "Arena - Resolume TXT"
# resolume_background = "Arena - Resolume BG"

# The name of this PC in the rig and its addresses there, for the check of the rig.
# [machine]
# name = "songs"
# addresses = ["10.0.0.7"]

# The name of the page in the internet. Under it the page is served over HTTPS too, on port 443,
# with a certificate that renews itself. It needs a token of Cloudflare: docs/https.md.
# [tls]
# name = "songs.example.org"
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
    # The settings can be changed over the network, and then the engine replaces the file.
    Set-Access $config '/grant', '*S-1-5-32-545:M'
    $dir
}

# The ears stay at one path in every version, because the Dante network lets a program in by its
# whole path. Their folder "state" keeps what Dante Controller has told the device. A version
# from before them has none; then those that are there stay.
function Install-Ears([string]$Source, [string]$Root) {
    $ears = Join-Path $Root 'ears'
    # A folder in ProgramData inherits that every user may add files. A library beside this
    # program would come into the Dante network with it, so only SYSTEM (18) and administrators
    # (544) write here; the users (545) run it.
    Set-Access $ears '/inheritance:r', '/grant:r', '*S-1-5-18:(OI)(CI)F', '*S-1-5-32-544:(OI)(CI)F', '*S-1-5-32-545:(OI)(CI)RX'
    Grant-UserAccess (Join-Path $ears 'state')
    $exe = Join-Path $Source 'wall-songs-ears.exe'
    if (Test-Path $exe) { Copy-Item $exe $ears -Force }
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

# Of a file, or of a folder, which is made when it is not there.
function Set-Access([string]$Path, [string[]]$Change) {
    if (-not (Test-Path $Path)) { New-Item -ItemType Directory $Path | Out-Null }
    & icacls.exe $Path $Change /Q | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "icacls ended with $LASTEXITCODE for $Path" }
}

# The programs run as the desktop user without administrator rights, but the installer makes the
# folders as one. S-1-5-32-545 is the group Users in every language of Windows.
function Grant-UserAccess([string]$Folder) {
    Set-Access $Folder '/grant', '*S-1-5-32-545:(OI)(CI)M'
}

# The engine writes its logs, and the songs that an AI gives it. An administrator may have copied
# songs there; the files that are there already inherit the right.
function Grant-WriteAccess([string]$Root) {
    foreach ($name in 'logs', 'songs') { Grant-UserAccess (Join-Path $Root $name) }
}

# The certificate of the public name with its key, and the token for it. They are sealed for the
# user who runs the engine; nobody but this user and administrators opens the folder. The installer
# makes it, because what an administrator puts there would belong to administrators, and the engine
# is none.
function Grant-OwnAccess([string]$Folder, [string]$User) {
    Set-Access $Folder '/inheritance:r', '/grant:r', '*S-1-5-18:(OI)(CI)F', '*S-1-5-32-544:(OI)(CI)F', "${User}:(OI)(CI)M"
}

# The programs that always run, by the names of their processes. A version from before the switch
# of the wall has none.
function Get-Programs([string]$Root, [string]$Version) {
    $app = Join-Path $Root "app\$Version"
    $programs = [ordered]@{
        'wall-songs' = @{ Task = $script:EngineTask; Rule = $script:FirewallRule; Exe = Join-Path $app 'wall-songs.exe' }
        'wall-songs-ears' = @{ Task = $script:EarsTask; Rule = $script:EarsFirewallRule; Exe = Join-Path $Root 'ears\wall-songs-ears.exe' }
    }
    $switch = Join-Path $app 'wall-songs-switch.exe'
    if (Test-Path $switch) {
        $programs['wall-songs-switch'] = @{ Task = $script:SwitchTask; Rule = $script:SwitchFirewallRule; Exe = $switch }
    }
    $programs
}

# The programs that always run. In the session of the desktop user, because the graphics card belongs
# to it. Priority 4 is the normal class: the default of a task is below normal, and high would
# take time from Arena.
function Register-ProgramTask([string]$Task, [string]$Exe, [string]$Root, [string]$User) {
    $action = New-ScheduledTaskAction -Execute $Exe -Argument "--root `"$Root`"" -WorkingDirectory (Split-Path $Exe)
    $trigger = New-ScheduledTaskTrigger -AtLogOn -User $User
    $principal = New-ScheduledTaskPrincipal -UserId $User -LogonType Interactive -RunLevel Limited
    $settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries `
        -StartWhenAvailable -ExecutionTimeLimit ([TimeSpan]::Zero) -MultipleInstances IgnoreNew -Priority 4
    Register-ScheduledTask -TaskPath $script:TaskPath -TaskName $Task -Action $action `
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

# Every minute, as SYSTEM: starts the programs that do not run. They recover from their own errors;
# this is for the case that the whole process is gone.
function Register-WatchdogTask([string]$Root, [Collections.IDictionary]$Programs) {
    $script = Join-Path $Root 'watchdog.ps1'
    $tasks = ($Programs.Keys | ForEach-Object { "'$_' = '$($Programs[$_].Task)'" }) -join '; '
    Set-Content -Path $script -Value @"
`$ErrorActionPreference = 'Stop'
`$programs = [ordered]@{ $tasks }
foreach (`$name in `$programs.Keys) {
    if (-not (Get-Process -Name `$name -ErrorAction SilentlyContinue)) {
        Add-Content -Path '$Root\logs\watchdog.log' -Value ('{0:yyyy-MM-ddTHH:mm:ss} {1} does not run, starting it' -f (Get-Date), `$name)
        Start-ScheduledTask -TaskPath '$($script:TaskPath)' -TaskName `$programs[`$name]
    }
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

# The page, the NDI stream and the Dante device for the local network only. A rule names the exe;
# the folder of the engine changes with the version.
function Set-FirewallRule([string]$Name, [string]$Exe) {
    Remove-NetFirewallRule -Name $Name -ErrorAction SilentlyContinue
    New-NetFirewallRule -Name $Name -DisplayName $Name -Direction Inbound `
        -Action Allow -Program $Exe -RemoteAddress LocalSubnet -Profile Any | Out-Null
}

# Points the tasks and the firewall at one version.
function Register-Version([string]$Root, [string]$Version, [string]$User) {
    # Its task stays from the version before when this one has no switch.
    Unregister-ScheduledTask -TaskPath $script:TaskPath -TaskName $script:SwitchTask -Confirm:$false -ErrorAction SilentlyContinue
    Remove-NetFirewallRule -Name $script:SwitchFirewallRule -ErrorAction SilentlyContinue
    $programs = Get-Programs $Root $Version
    foreach ($program in $programs.Values) {
        Set-FirewallRule -Name $program.Rule -Exe $program.Exe
        Register-ProgramTask -Task $program.Task -Exe $program.Exe -Root $Root -User $User
    }
    Register-TrayTask -Exe (Join-Path $Root "app\$Version\wall-songs-tray.exe") -User $User
    Register-WatchdogTask -Root $Root -Programs $programs
}

# Everything that is registered; the watchdog comes by itself within a minute.
# Stop-WallSongs has turned the tasks off, and only those that were registered anew are on again.
function Start-WallSongs {
    $tasks = Get-ScheduledTask -TaskPath $script:TaskPath -ErrorAction SilentlyContinue
    if (-not $tasks) { return }
    $tasks | Enable-ScheduledTask | Out-Null
    $tasks | Where-Object { $_.TaskName -ne $script:WatchdogTask } |
        ForEach-Object { Start-ScheduledTask -TaskPath $script:TaskPath -TaskName $_.TaskName }
}

# Stops all programs and waits until they are gone: until then their files are locked. The
# watchdog goes first, or it would start them again meanwhile. Before them the wall gets Resolume,
# which stays there without the switch.
function Stop-WallSongs([string]$Root, [int]$WaitS = 15) {
    foreach ($task in $script:WatchdogTask, $script:EngineTask, $script:EarsTask, $script:SwitchTask, $script:TrayTask) {
        Disable-ScheduledTask -TaskPath $script:TaskPath -TaskName $task -ErrorAction SilentlyContinue | Out-Null
    }
    try {
        $uri = "http://127.0.0.1:$(Get-ServicePort $Root)/api/wall/leave"
        Invoke-RestMethod -Uri $uri -Method Post -TimeoutSec 3 | Out-Null
    } catch {
        # Nothing runs, or it is a version from before the switch: then the wall never had it.
        Write-InstallLog $Root "nobody had to leave the wall: $($_.Exception.Message)"
    }
    $processes = 'wall-songs', 'wall-songs-ears', 'wall-songs-switch', 'wall-songs-tray' |
        ForEach-Object { Get-Process -Name $_ -ErrorAction SilentlyContinue }
    foreach ($p in $processes) {
        Write-InstallLog $Root "stopping $($p.ProcessName), process $($p.Id)"
        Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
        $end = (Get-Date).AddSeconds($WaitS)
        while (Get-Process -Id $p.Id -ErrorAction SilentlyContinue) {
            if ((Get-Date) -gt $end) { throw "process $($p.Id) did not end within $WaitS s" }
            Start-Sleep -Milliseconds 200
        }
    }
}

# What the service says about the sound; '' from a version that knows nothing about it.
function Get-SoundText($Status) {
    if (-not $Status.PSObject.Properties['sound']) { return '' }
    "$($Status.sound.state) $($Status.sound.error)".Trim()
}

# What the service says about the switch of the wall: what it shows, or why it cannot; 'missing'
# until it answers. '' without sources for the wall. There are none while Resolume does not run.
function Get-WallText($Status) {
    if (-not $Status.PSObject.Properties['wall'] -or -not $Status.wall) { return '' }
    foreach ($text in $Status.wall.shows, $Status.wall.error) {
        if ($text) { return "$text" }
    }
    if ($Status.wall.PSObject.Properties['direct'] -and $Status.wall.direct) { return 'takes Resolume itself' }
    if ($Status.wall.PSObject.Properties['resolume'] -and $Status.wall.resolume -eq $false) { return 'Resolume does not send' }
    'missing'
}

# Whether somebody has turned it off, which lasts over an update. Older versions are always on.
function Test-IsOff($Status) {
    [bool]$Status.PSObject.Properties['state'] -and $Status.state -eq 'off'
}

# Waits until the service answers with this version, has heard from the switch of the wall, draws
# and knows whether the ears run, which it does after two seconds; while it is off, it does not
# draw or listen. Returns its state.
function Wait-WallSongs([string]$Root, [string]$Version, [int]$WaitS = 60) {
    $uri = "http://127.0.0.1:$(Get-ServicePort $Root)/api/status"
    $end = (Get-Date).AddSeconds($WaitS)
    $last = 'no answer'
    while ((Get-Date) -lt $end) {
        try {
            $status = Invoke-RestMethod -Uri $uri -TimeoutSec 3
            $sound = Get-SoundText $status
            $wall = Get-WallText $status
            $works = $status.engine.state -eq 'drawing' -and $sound -ne 'starting'
            $works = $wall -ne 'missing' -and ($works -or (Test-IsOff $status))
            if ($status.version -eq $Version -and $works) { return $status }
            $last = "version $($status.version), engine $($status.engine.state) $($status.engine.error), sound $sound, wall $wall"
        } catch {
            $last = $_.Exception.Message
        }
        Start-Sleep -Milliseconds 500
    }
    throw "wall-songs $Version does not draw after $WaitS s: $last"
}

function Install-WallSongs([string]$Source, [string]$Root, [string]$User, [int]$WaitS = 60) {
    $needed = @('wall-songs.exe', 'wall-songs-tray.exe')
    # A version to go back to may be from before the ears or the switch.
    $installed = (Join-Path $Root 'app') + '\'
    if (-not $Source.StartsWith($installed, [StringComparison]::OrdinalIgnoreCase)) { $needed += 'wall-songs-ears.exe', 'wall-songs-switch.exe' }
    foreach ($exe in $needed) {
        if (-not (Test-Path (Join-Path $Source $exe))) { throw "$Source has no $exe" }
    }
    $version = Get-ExeVersion (Join-Path $Source 'wall-songs.exe')
    $previous = Get-CurrentVersion $Root
    Write-InstallLog $Root "installing $version for $User, before it: '$previous'"
    Grant-WriteAccess $Root
    Grant-OwnAccess (Join-Path $Root 'tls') $User
    try {
        Stop-WallSongs $Root
        Install-AppFiles -Source $Source -Root $Root -Version $version | Out-Null
        Install-Ears -Source $Source -Root $Root
        Register-Version -Root $Root -Version $version -User $User
        Start-WallSongs
        $status = Wait-WallSongs -Root $Root -Version $version -WaitS $WaitS
    } catch {
        $why = $_
        try {
            Write-InstallLog $Root "the installation of $version failed: $($why.Exception.Message)"
            if ($previous -and (Test-Path (Join-Path $Root "app\$previous\wall-songs.exe"))) {
                Write-InstallLog $Root "going back to $previous"
                Stop-WallSongs $Root
                Install-Ears -Source (Join-Path $Root "app\$previous") -Root $Root
                Register-Version -Root $Root -Version $previous -User $User
            }
        } finally {
            # Also with a full disk, where not even the log can be written.
            Start-WallSongs
        }
        throw $why
    }
    Complete-Install -Root $Root -Version $version
    if (Test-IsOff $status) {
        Write-InstallLog $Root "$version is off, as it was before"
    } else {
        Write-InstallLog $Root "$version draws on $($status.engine.adapter); NDI $($status.output.name): $($status.output.state) $($status.output.error); sound: $(Get-SoundText $status); wall: $(Get-WallText $status)"
    }
    $status
}

# Takes wall-songs out of the machine. The songs, the configuration and the logs stay.
function Uninstall-WallSongs([string]$Root) {
    Stop-WallSongs $Root
    foreach ($task in $script:WatchdogTask, $script:EngineTask, $script:EarsTask, $script:SwitchTask, $script:TrayTask) {
        Unregister-ScheduledTask -TaskPath $script:TaskPath -TaskName $task -Confirm:$false -ErrorAction SilentlyContinue
    }
    Remove-NetFirewallRule -Name $script:FirewallRule, $script:EarsFirewallRule, $script:SwitchFirewallRule -ErrorAction SilentlyContinue
    Write-InstallLog $Root "removed the tasks and the firewall rules; $Root stays"
}

Export-ModuleMember -Function *
