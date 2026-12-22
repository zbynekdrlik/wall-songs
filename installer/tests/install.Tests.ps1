BeforeAll {
    # The tests register and delete the real tasks: never on a machine that runs wall-songs.
    if (Test-Path (Join-Path $env:ProgramData 'wall-songs')) { throw 'wall-songs is installed here' }
    Import-Module (Join-Path $PSScriptRoot '..\WallSongs.Install.psm1') -Force
}

AfterAll {
    foreach ($task in 'wall-songs engine', 'wall-songs ears', 'wall-songs watchdog', 'wall-songs tray') {
        Unregister-ScheduledTask -TaskPath '\wall-songs\' -TaskName $task -Confirm:$false -ErrorAction SilentlyContinue
    }
    Remove-NetFirewallRule -Name 'wall-songs', 'wall-songs ears' -ErrorAction SilentlyContinue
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

Describe 'Install-Ears' {
    BeforeEach {
        $root = Join-Path $TestDrive ([guid]::NewGuid())
        $source = Join-Path $TestDrive ([guid]::NewGuid())
        New-Item -ItemType Directory $source | Out-Null
        $exe = Join-Path $root 'ears\wall-songs-ears.exe'
    }
    It 'puts every version at the same path and leaves the state of the device' {
        foreach ($text in 'one', 'two') {
            Set-Content (Join-Path $source 'wall-songs-ears.exe') $text
            Install-Ears -Source $source -Root $root
            Get-Content $exe | Should -Be $text
            Add-Content (Join-Path $root 'ears\state\dante.toml') $text
        }
        Get-Content (Join-Path $root 'ears\state\dante.toml') | Should -Be @('one', 'two')
    }
    It 'keeps those that are there when a version has none' {
        Set-Content (Join-Path $source 'wall-songs-ears.exe') 'one'
        Install-Ears -Source $source -Root $root
        Remove-Item (Join-Path $source 'wall-songs-ears.exe')
        Install-Ears -Source $source -Root $root
        Get-Content $exe | Should -Be 'one'
    }
    It 'lets the users write only the state, not the program' {
        Set-Content (Join-Path $source 'wall-songs-ears.exe') 'one'
        Install-Ears -Source $source -Root $root
        $users = [Security.Principal.SecurityIdentifier]'S-1-5-32-545'
        function Get-Granted([string]$Path) {
            $rules = (Get-Acl $Path).GetAccessRules($true, $false, [Security.Principal.SecurityIdentifier])
            @($rules | Where-Object IdentityReference -eq $users)
        }
        (Get-Granted (Join-Path $root 'ears\state')).Count | Should -Be 1
        (Get-Granted (Join-Path $root 'ears')).Count | Should -Be 0
        (Get-Granted $exe).Count | Should -Be 0
    }
}

Describe 'Grant-UserAccess' {
    It 'lets every user of the machine write into the folder' {
        $root = Join-Path $TestDrive 'acl'
        Grant-UserAccess (Join-Path $root 'logs')
        $users = [Security.Principal.SecurityIdentifier]'S-1-5-32-545'
        $rules = (Get-Acl (Join-Path $root 'logs')).GetAccessRules($true, $false, [Security.Principal.SecurityIdentifier])
        $rule = $rules | Where-Object IdentityReference -eq $users
        $rule.FileSystemRights.ToString() | Should -Match 'Modify'
        $rule.InheritanceFlags.ToString() | Should -Be 'ContainerInherit, ObjectInherit'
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
    It 'gives the engine and the ears the normal priority' {
        foreach ($name in 'wall-songs engine', 'wall-songs ears') {
            (Get-Task $name).Settings.Priority | Should -Be 4
        }
    }
    It 'runs the ears the same way, but from a path without a version' {
        $task = Get-Task 'wall-songs ears'
        $task.Actions[0].Execute | Should -Be (Join-Path $root 'ears\wall-songs-ears.exe')
        $task.Actions[0].Arguments | Should -Be "--root `"$root`""
        $task.Triggers[0].CimClass.CimClassName | Should -Be 'MSFT_TaskLogonTrigger'
        "$($task.Principal.RunLevel)" | Should -Be 'Limited'
        $task.Settings.ExecutionTimeLimit | Should -Be 'PT0S'
    }
    It 'shows the icon at the logon and does not bring it back after Exit' {
        $task = Get-Task 'wall-songs tray'
        $task.Actions[0].Execute | Should -Be (Join-Path $root 'app\1.2.3\wall-songs-tray.exe')
        $task.Triggers[0].CimClass.CimClassName | Should -Be 'MSFT_TaskLogonTrigger'
        $task.Settings.RestartCount | Should -Be 0
    }
    It 'looks every minute whether the engine and the ears run' {
        $task = Get-Task 'wall-songs watchdog'
        $task.Principal.UserId | Should -BeIn 'SYSTEM', 'S-1-5-18'
        $task.Triggers[0].Repetition.Interval | Should -Be 'PT1M'
        $watchdog = Join-Path $root 'watchdog.ps1'
        $task.Actions[0].Arguments | Should -Match ([regex]::Escape($watchdog))
        $errors = $null
        [Management.Automation.Language.Parser]::ParseFile($watchdog, [ref]$null, [ref]$errors) | Out-Null
        $errors | Should -BeNullOrEmpty
        $text = Get-Content $watchdog -Raw
        $text | Should -Match "'wall-songs' = 'wall-songs engine'"
        $text | Should -Match "'wall-songs-ears' = 'wall-songs ears'"
    }
    It 'lets the local network speak to the Dante device' {
        $rule = @(Get-NetFirewallRule -Name 'wall-songs ears')
        $rule.Count | Should -Be 1
        ($rule | Get-NetFirewallAddressFilter).RemoteAddress | Should -Be 'LocalSubnet'
        ($rule | Get-NetFirewallApplicationFilter).Program | Should -Be (Join-Path $root 'ears\wall-songs-ears.exe')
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
        foreach ($exe in 'wall-songs.exe', 'wall-songs-ears.exe', 'wall-songs-tray.exe') {
            Set-Content (Join-Path $source $exe) 'new'
            Set-Content (Join-Path $root "app\0.1.0\$exe") 'old'
        }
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
        Get-Content (Join-Path $root 'ears\wall-songs-ears.exe') | Should -Be 'old'
        Get-Content (Join-Path $root 'logs\install.log') -Raw | Should -Match 'going back to 0\.1\.0'
    }
}
