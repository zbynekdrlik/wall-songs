BeforeAll {
    # The tests register and delete the real tasks: never on a machine that runs wall-songs.
    if (Test-Path (Join-Path $env:ProgramData 'wall-songs')) { throw 'wall-songs is installed here' }
    Import-Module (Join-Path $PSScriptRoot '..\WallSongs.Install.psm1') -Force
}

AfterAll {
    foreach ($task in 'wall-songs engine', 'wall-songs watchdog', 'wall-songs tray') {
        Unregister-ScheduledTask -TaskPath '\wall-songs\' -TaskName $task -Confirm:$false -ErrorAction SilentlyContinue
    }
    Remove-NetFirewallRule -Name 'wall-songs' -ErrorAction SilentlyContinue
}

Describe 'Get-ServicePort' {
    BeforeEach {
        $root = Join-Path $TestDrive ([guid]::NewGuid())
        New-Item -ItemType Directory $root | Out-Null
        $config = Join-Path $root 'config.toml'
    }
    It 'is the usual one without a file and with the default file' {
        Get-ServicePort $root | Should -Be 8940
        Set-Content $config (Get-DefaultConfig)
        Get-ServicePort $root | Should -Be 8940
    }
    It 'is the one in the file' {
        Set-Content $config "fps = 50`nport = 9000 # ours"
        Get-ServicePort $root | Should -Be 9000
    }
    It 'is not a port of another part of the file' {
        Set-Content $config "[ndi]`nport = 9000"
        Get-ServicePort $root | Should -Be 8940
    }
}

Describe 'Versions side by side' {
    BeforeEach {
        $root = Join-Path $TestDrive ([guid]::NewGuid())
        $source = Join-Path $TestDrive 'source'
        New-Item -ItemType Directory -Force $source | Out-Null
        Set-Content (Join-Path $source 'wall-songs.exe') 'x'
        function Add-Version([string]$Version) {
            Install-AppFiles -Source $source -Root $root -Version $Version | Out-Null
            Complete-Install -Root $root -Version $Version
        }
        function Get-Versions { (Get-ChildItem (Join-Path $root 'app') -Directory).Name | Sort-Object }
    }
    It 'keeps the current and the one before it' {
        '0.1.9', '0.2.0', '0.10.0' | ForEach-Object { Add-Version $_ }
        Get-Versions | Should -Be @('0.10.0', '0.2.0')
        Get-CurrentVersion $root | Should -Be '0.10.0'
    }
    It 'keeps the one it came from after going back' {
        '0.1.0', '0.2.0' | ForEach-Object { Add-Version $_ }
        $own = Join-Path $root 'app\0.1.0'
        Install-AppFiles -Source $own -Root $root -Version '0.1.0' | Out-Null
        Complete-Install -Root $root -Version '0.1.0'
        Get-Versions | Should -Be @('0.1.0', '0.2.0')
        Get-CurrentVersion $root | Should -Be '0.1.0'
        Test-Path (Join-Path $own 'wall-songs.exe') | Should -BeTrue
    }
    It 'keeps the way back when the same version is installed again' {
        '0.1.0', '0.2.0', '0.2.0' | ForEach-Object { Add-Version $_ }
        Get-Versions | Should -Be @('0.1.0', '0.2.0')
    }
    It 'does not make a version current before it is known to work' {
        Add-Version '0.1.0'
        Install-AppFiles -Source $source -Root $root -Version '0.2.0' | Out-Null
        Get-CurrentVersion $root | Should -Be '0.1.0'
    }
    It 'never writes over the configuration' {
        Add-Version '0.1.0'
        Get-Content (Join-Path $root 'config.toml') -Raw | Should -Match '# name = "TXT"'
        Set-Content (Join-Path $root 'config.toml') 'port = 9000'
        Add-Version '0.2.0'
        Get-Content (Join-Path $root 'config.toml') -Raw | Should -Match '^port = 9000'
    }
}

Describe 'Grant-WriteAccess' {
    BeforeAll {
        $root = Join-Path $TestDrive 'acl'
        New-Item -ItemType Directory (Join-Path $root 'songs') | Out-Null
        $song = Join-Path $root 'songs\900.toml'
        Set-Content $song 'number = 900'
        Grant-WriteAccess $root

        # What the group Users may do, by a rule of its own or an inherited one.
        function Get-UserRule([string]$Path, [bool]$Inherited) {
            $users = [Security.Principal.SecurityIdentifier]'S-1-5-32-545'
            $rules = (Get-Acl $Path).GetAccessRules(-not $Inherited, $Inherited, [Security.Principal.SecurityIdentifier])
            $rules | Where-Object IdentityReference -eq $users
        }
    }
    It 'lets every user of the machine write the <_>' -ForEach 'logs', 'songs' {
        $rule = Get-UserRule (Join-Path $root $_) $false
        $rule.FileSystemRights.ToString() | Should -Match 'Modify'
        $rule.InheritanceFlags.ToString() | Should -Be 'ContainerInherit, ObjectInherit'
    }
    It 'lets them replace a song that was there before' {
        $rights = Get-UserRule $song $true | ForEach-Object { $_.FileSystemRights.ToString() }
        $rights -join ' ' | Should -Match 'Modify'
    }
}

Describe 'Tasks and firewall' {
    BeforeAll {
        $root = Join-Path $TestDrive 'tasks'
        New-Item -ItemType Directory $root | Out-Null
        Register-Version -Root $root -Version '1.2.3' -User $env:USERNAME
        function Get-Task([string]$Name) { Get-ScheduledTask -TaskPath '\wall-songs\' -TaskName $Name }
    }
    It 'runs the engine at the logon of the user, without rights it does not need and without a time limit' {
        $task = Get-Task 'wall-songs engine'
        $task.Actions[0].Execute | Should -Be (Join-Path $root 'app\1.2.3\wall-songs.exe')
        $task.Actions[0].Arguments | Should -Be "--root `"$root`""
        $task.Triggers[0].CimClass.CimClassName | Should -Be 'MSFT_TaskLogonTrigger'
        "$($task.Principal.LogonType)" | Should -Be 'Interactive'
        "$($task.Principal.RunLevel)" | Should -Be 'Limited'
        $task.Settings.ExecutionTimeLimit | Should -Be 'PT0S'
        "$($task.Settings.MultipleInstances)" | Should -Be 'IgnoreNew'
    }
    It 'gives the engine the normal priority' {
        (Get-Task 'wall-songs engine').Settings.Priority | Should -Be 4
    }
    It 'shows the icon at the logon and does not bring it back after Exit' {
        $task = Get-Task 'wall-songs tray'
        $task.Actions[0].Execute | Should -Be (Join-Path $root 'app\1.2.3\wall-songs-tray.exe')
        $task.Triggers[0].CimClass.CimClassName | Should -Be 'MSFT_TaskLogonTrigger'
        $task.Settings.RestartCount | Should -Be 0
    }
    It 'looks every minute whether the engine runs' {
        $task = Get-Task 'wall-songs watchdog'
        $task.Principal.UserId | Should -BeIn 'SYSTEM', 'S-1-5-18'
        $task.Triggers[0].Repetition.Interval | Should -Be 'PT1M'
        $watchdog = Join-Path $root 'watchdog.ps1'
        $task.Actions[0].Arguments | Should -Match ([regex]::Escape($watchdog))
        $errors = $null
        [Management.Automation.Language.Parser]::ParseFile($watchdog, [ref]$null, [ref]$errors) | Out-Null
        $errors | Should -BeNullOrEmpty
    }
    It 'lets in only the local network, and only one version' {
        Register-Version -Root $root -Version '1.2.4' -User $env:USERNAME
        $rule = @(Get-NetFirewallRule -Name 'wall-songs')
        $rule.Count | Should -Be 1
        ($rule | Get-NetFirewallAddressFilter).RemoteAddress | Should -Be 'LocalSubnet'
        ($rule | Get-NetFirewallApplicationFilter).Program | Should -Be (Join-Path $root 'app\1.2.4\wall-songs.exe')
        "$($rule[0].Direction) $($rule[0].Action)" | Should -Be 'Inbound Allow'
    }
}

Describe 'Install-WallSongs' {
    It 'refuses a folder without the programs before it touches anything' {
        Mock -ModuleName WallSongs.Install Stop-WallSongs { throw 'must not be called' }
        $root = Join-Path $TestDrive 'empty'
        { Install-WallSongs -Source $TestDrive -Root $root -User 'x' } | Should -Throw '*has no wall-songs.exe*'
        Test-Path $root | Should -BeFalse
    }
    It 'goes back to the version before when the new one does not draw' {
        $root = Join-Path $TestDrive 'back'
        $source = Join-Path $TestDrive 'new'
        New-Item -ItemType Directory -Force $source, (Join-Path $root 'app\0.1.0') | Out-Null
        foreach ($exe in 'wall-songs.exe', 'wall-songs-tray.exe') { Set-Content (Join-Path $source $exe) 'x' }
        Set-Content (Join-Path $root 'app\0.1.0\wall-songs.exe') 'x'
        Set-Content (Join-Path $root 'current.txt') '0.1.0' -NoNewline
        Mock -ModuleName WallSongs.Install Get-ExeVersion { '0.2.0' }
        Mock -ModuleName WallSongs.Install Stop-WallSongs {}
        Mock -ModuleName WallSongs.Install Start-WallSongs {}
        Mock -ModuleName WallSongs.Install Register-Version {}
        Mock -ModuleName WallSongs.Install Wait-WallSongs { throw 'it does not draw' }
        { Install-WallSongs -Source $source -Root $root -User 'x' } | Should -Throw 'it does not draw'
        Should -Invoke -ModuleName WallSongs.Install Start-WallSongs -Times 2 -Exactly
        Should -Invoke -ModuleName WallSongs.Install Register-Version -Times 1 -Exactly -ParameterFilter { $Version -eq '0.1.0' }
        Get-CurrentVersion $root | Should -Be '0.1.0'
        Get-Content (Join-Path $root 'logs\install.log') -Raw | Should -Match 'going back to 0\.1\.0'
    }
}
