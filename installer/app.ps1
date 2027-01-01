# What there is to install: read by the scripts of wstack-install, which the bundle has beside it.
# Its keys are explained in the README of wstack. ASCII only.
@{
    Name = 'wall-songs'
    # The names of the tasks are those of up to 1.10.6: its installer, for a way back, knows no others.
    Programs = @(
        @{ Task = 'wall-songs engine'; Exe = 'wall-songs.exe'; Arguments = '--root "{root}"'; Listens = 'LocalSubnet' }
        # The Dante network lets a program in by its whole path, so the ears have one for all versions.
        @{ Task = 'wall-songs ears'; Exe = 'wall-songs-ears.exe'; Arguments = '--root "{root}"'; Listens = 'LocalSubnet'; Place = 'ears' }
        @{ Task = 'wall-songs switch'; Exe = 'wall-songs-switch.exe'; Arguments = '--root "{root}"'; Listens = 'LocalSubnet' }
        # Exit in the menu of the icon is a decision of the user.
        @{ Task = 'wall-songs tray'; Exe = 'wall-songs-tray.exe'; Always = $false }
    )
    Port = @{ File = 'config.toml'; Default = 8940 }
    Folders = @{
        'logs' = 'Users'
        'songs' = 'Users'
        # What Dante Controller has told the device.
        'ears\state' = 'Users'
        # The certificate with its key, and the tokens, sealed for the user who runs the engine.
        'tls' = 'User'
        # The engine replaces it when the settings are changed over the network.
        'config.toml' = 'Users'
    }
    Files = @{ 'config.toml' = 'config.default.toml' }
    # The wall gets Resolume, if there is one, before the programs are killed.
    BeforeStop = { param($App) Invoke-RestMethod (Get-Address $App '/api/wall/leave') -Method Post -TimeoutSec 3 }
    Prepare = {
        param($App)
        # Those of up to 1.10.6 have no group, by which they would go.
        Get-NetFirewallRule -Name 'wall-songs', 'wall-songs ears', 'wall-songs switch' -ErrorAction SilentlyContinue | Remove-NetFirewallRule
        # Lies beside a config.toml that somebody has changed. The engine writes a file of this name
        # too, each time the settings change, and it may not replace one of an administrator.
        $new = Join-Path $App.Root 'config.toml.new'
        if (Test-Path $new) { Invoke-Icacls $new '/grant', '*S-1-5-32-545:M' }
    }
    # It draws and knows whether the ears run; while it is off, it does neither. The switch of the wall
    # has said what it shows or why it cannot, unless there is none to wait for.
    Works = {
        param($App, $Status)
        $wall = $Status.wall
        if ($wall -and -not ($wall.shows -or $wall.error -or $wall.direct -or $wall.resolume -eq $false)) {
            'the switch of the wall has not answered'
        } elseif ($Status.state -eq 'off') {
            return
        } elseif ($Status.engine.state -ne 'drawing') {
            "the engine is $($Status.engine.state) $($Status.engine.error)"
        } elseif ($Status.sound.state -eq 'starting') {
            'the ears have not answered'
        }
    }
}
