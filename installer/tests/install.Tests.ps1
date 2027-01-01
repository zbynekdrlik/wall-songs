BeforeAll {
    # The tests register and delete the real tasks: never on a machine that runs wall-songs.
    if (Test-Path (Join-Path $env:ProgramData 'wall-songs')) { throw 'wall-songs is installed here' }
    Import-Module (Join-Path $PSScriptRoot '..\WallSongs.Install.psm1') -Force
}

AfterAll {
    foreach ($task in 'wall-songs engine', 'wall-songs ears', 'wall-songs switch', 'wall-songs watchdog', 'wall-songs tray') {
        Unregister-ScheduledTask -TaskPath '\wall-songs\' -TaskName $task -Confirm:$false -ErrorAction SilentlyContinue
    }
    Remove-NetFirewallRule -Name 'wall-songs', 'wall-songs ears', 'wall-songs switch' -ErrorAction SilentlyContinue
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
    It 'lets the engine replace the configuration, which has no administrator rights' {
        Add-Version '0.1.0'
        $rules = (Get-Acl (Join-Path $root 'config.toml')).GetAccessRules($true, $false, [Security.Principal.SecurityIdentifier])
        $users = $rules | Where-Object { $_.IdentityReference.Value -eq 'S-1-5-32-545' }
        "$($users.FileSystemRights)" | Should -Match 'Modify'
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
    It 'lets the users write only the state, not beside the program' {
        # As a folder in ProgramData is: its rights go on to everything in it.
        Grant-UserAccess $root
        Set-Content (Join-Path $source 'wall-songs-ears.exe') 'one'
        Install-Ears -Source $source -Root $root
        function Get-Rights([string]$Path) {
            $rules = (Get-Acl $Path).GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier])
            $rules | ForEach-Object { "$($_.IdentityReference) $($_.FileSystemRights)" } | Sort-Object -Unique
        }
        $closed = @(
            'S-1-5-18 FullControl'
            'S-1-5-32-544 FullControl'
            'S-1-5-32-545 ReadAndExecute, Synchronize'
        )
        Get-Rights (Join-Path $root 'ears') | Should -Be $closed
        Get-Rights $exe | Should -Be $closed
        Get-Rights (Join-Path $root 'ears\state') | Should -Contain 'S-1-5-32-545 Modify, Synchronize'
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

Describe 'Grant-OwnAccess' {
    It 'leaves the certificate and the token to one user' {
        $root = Join-Path $TestDrive 'own'
        # As a folder in ProgramData is: its rights go on to everything in it.
        Grant-UserAccess $root
        $folder = Join-Path $root 'tls'
        New-Item -ItemType Directory $folder | Out-Null
        $token = Join-Path $folder 'cloudflare-token.sealed'
        Set-Content $token 'sealed'
        Grant-OwnAccess $folder $env:USERNAME
        $user = [Security.Principal.NTAccount]::new($env:USERNAME).Translate([Security.Principal.SecurityIdentifier])
        $expected = @(
            'S-1-5-18 FullControl'
            'S-1-5-32-544 FullControl'
            "$user Modify, Synchronize"
        )
        foreach ($path in $folder, $token) {
            $rules = (Get-Acl $path).GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier])
            $rights = $rules | ForEach-Object { "$($_.IdentityReference) $($_.FileSystemRights)" } | Sort-Object -Unique
            $rights | Should -Be ($expected | Sort-Object -Unique)
        }
    }
}

Describe 'Tasks and firewall' {
    BeforeAll {
        $root = Join-Path $TestDrive 'tasks'
        foreach ($version in '1.2.3', '1.2.4') {
            $app = New-Item -ItemType Directory (Join-Path $root "app\$version")
            Set-Content (Join-Path $app 'wall-songs-switch.exe') 'x'
        }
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
    It 'gives the programs that always run the normal priority' {
        foreach ($name in 'wall-songs engine', 'wall-songs ears', 'wall-songs switch') {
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
    It 'runs the switch of the wall, and lets the local network speak to it' {
        $exe = Join-Path $root 'app\1.2.3\wall-songs-switch.exe'
        $task = Get-Task 'wall-songs switch'
        $task.Actions[0].Execute | Should -Be $exe
        $task.Actions[0].Arguments | Should -Be "--root `"$root`""
        $task.Triggers[0].CimClass.CimClassName | Should -Be 'MSFT_TaskLogonTrigger'
        $rule = @(Get-NetFirewallRule -Name 'wall-songs switch')
        $rule.Count | Should -Be 1
        ($rule | Get-NetFirewallApplicationFilter).Program | Should -Be $exe
    }
    It 'shows the icon at the logon and does not bring it back after Exit' {
        $task = Get-Task 'wall-songs tray'
        $task.Actions[0].Execute | Should -Be (Join-Path $root 'app\1.2.3\wall-songs-tray.exe')
        $task.Triggers[0].CimClass.CimClassName | Should -Be 'MSFT_TaskLogonTrigger'
        $task.Settings.RestartCount | Should -Be 0
    }
    It 'brings each program back within a minute, and starts nothing while it runs' {
        foreach ($name in 'wall-songs engine', 'wall-songs ears', 'wall-songs switch') {
            $task = Get-Task $name
            @($task.Triggers).Count | Should -Be 2
            $task.Triggers[1].Repetition.Interval | Should -Be 'PT1M'
            $task.Triggers[1].Repetition.Duration | Should -BeNullOrEmpty
            "$($task.Settings.MultipleInstances)" | Should -Be 'IgnoreNew'
        }
        @((Get-Task 'wall-songs tray').Triggers).Count | Should -Be 1
    }
    It 'takes the script away that older versions started every minute' {
        $action = New-ScheduledTaskAction -Execute 'powershell.exe'
        Register-ScheduledTask -TaskPath '\wall-songs\' -TaskName 'wall-songs watchdog' -Action $action | Out-Null
        Set-Content (Join-Path $root 'watchdog.ps1') 'x'
        Register-Version -Root $root -Version '1.2.3' -User $env:USERNAME
        Get-ScheduledTask -TaskPath '\wall-songs\' -TaskName 'wall-songs watchdog' -ErrorAction SilentlyContinue | Should -BeNullOrEmpty
        Join-Path $root 'watchdog.ps1' | Should -Not -Exist
    }
    It 'says so when that script cannot be taken away' {
        $action = New-ScheduledTaskAction -Execute 'powershell.exe'
        Register-ScheduledTask -TaskPath '\wall-songs\' -TaskName 'wall-songs watchdog' -Action $action | Out-Null
        Mock Unregister-ScheduledTask -ModuleName WallSongs.Install -ParameterFilter { $TaskName -eq 'wall-songs watchdog' } {}
        { Register-Version -Root $root -Version '1.2.3' -User $env:USERNAME } | Should -Throw '*wall-songs watchdog*'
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
    It 'takes the switch away when going back to a version without it' {
        Register-Version -Root $root -Version '1.0.0' -User $env:USERNAME
        Get-ScheduledTask -TaskPath '\wall-songs\' -TaskName 'wall-songs switch' -ErrorAction SilentlyContinue | Should -BeNullOrEmpty
        Get-NetFirewallRule -Name 'wall-songs switch' -ErrorAction SilentlyContinue | Should -BeNullOrEmpty
        (Get-Task 'wall-songs engine').Actions[0].Execute | Should -Be (Join-Path $root 'app\1.0.0\wall-songs.exe')
    }
}

Describe 'Wait-WallSongs' {
    BeforeAll {
        $root = Join-Path $TestDrive 'wait'
        New-Item -ItemType Directory $root | Out-Null
        # Global, because the mocks run for the module.
        $global:answers = New-Object Collections.Queue
        Mock -ModuleName WallSongs.Install Start-Sleep {}
        Mock -ModuleName WallSongs.Install Invoke-RestMethod { $global:answers.Dequeue() }
        function Add-Answer([string]$Sound) {
            $status = @{ version = '1.2.3'; engine = @{ state = 'drawing'; error = $null } }
            if ($Sound) { $status.sound = @{ state = $Sound; error = $null } }
            $global:answers.Enqueue(($status | ConvertTo-Json | ConvertFrom-Json))
        }
        function Add-Switched([string]$Version, [string]$State, $Wall = $null) {
            $nothing = @{ state = 'starting'; error = $null }
            $status = @{ version = $Version; state = $State; engine = $nothing; sound = $nothing }
            if ($Wall) { $status.wall = $Wall }
            $global:answers.Enqueue(($status | ConvertTo-Json | ConvertFrom-Json))
        }
    }
    AfterAll { Remove-Variable -Name answers -Scope Global }
    It 'waits until it is known whether the ears run' {
        Add-Answer 'starting'
        Add-Answer 'missing'
        (Wait-WallSongs -Root $root -Version '1.2.3').sound.state | Should -Be 'missing'
    }
    It 'does not wait for a picture while somebody has turned it off' {
        Add-Switched '1.2.3' 'on'
        Add-Switched '1.2.2' 'off'
        Add-Switched '1.2.3' 'off'
        $status = Wait-WallSongs -Root $root -Version '1.2.3'
        "$($status.version) $($status.state)" | Should -Be '1.2.3 off'
        $global:answers.Count | Should -Be 0
    }
    It 'waits for the switch of the wall, whether it works or says why not' {
        foreach ($said in @{ shows = 'resolume'; error = $null }, @{ shows = $null; error = 'no NDI' }) {
            Add-Switched '1.2.3' 'off' @{ shows = $null; error = $null }
            Add-Switched '1.2.3' 'off' $said
            $text = Get-WallText (Wait-WallSongs -Root $root -Version '1.2.3')
            $text | Should -Be "$($said.shows)$($said.error)"
            $global:answers.Count | Should -Be 0
        }
    }
    It 'does not wait for the switch while the wall takes another program' {
        Add-Switched '1.2.3' 'off' @{ shows = $null; error = $null; direct = $true }
        Get-WallText (Wait-WallSongs -Root $root -Version '1.2.3') | Should -Be 'takes another program, which has its names'
    }
    It 'does not wait for the switch while Resolume does not run' {
        Add-Switched '1.2.3' 'off' @{ shows = $null; error = $null; direct = $false; resolume = $null }
        Add-Switched '1.2.3' 'off' @{ shows = $null; error = $null; direct = $false; resolume = $false }
        Get-WallText (Wait-WallSongs -Root $root -Version '1.2.3') | Should -Be 'Resolume does not send'
    }
    It 'does not ask a version from before the ears about them' {
        Add-Answer ''
        Get-SoundText (Wait-WallSongs -Root $root -Version '1.2.3') | Should -Be ''
    }
}

Describe 'Install-WallSongs' {
    It 'refuses a folder without the programs before it touches anything' {
        Mock -ModuleName WallSongs.Install Stop-WallSongs { throw 'must not be called' }
        $root = Join-Path $TestDrive 'empty'
        { Install-WallSongs -Source $TestDrive -Root $root -User 'x' } | Should -Throw '*has no wall-songs.exe*'
        Test-Path $root | Should -BeFalse
    }
    It 'needs the ears and the switch in a bundle, but not in a version that is installed already' {
        Mock -ModuleName WallSongs.Install Get-ExeVersion { throw 'far enough' }
        $root = Join-Path $TestDrive 'before the ears'
        $bundle = Join-Path $TestDrive 'bundle'
        foreach ($folder in $bundle, (Join-Path $root 'app\0.1.0')) {
            New-Item -ItemType Directory -Force $folder | Out-Null
            foreach ($exe in 'wall-songs.exe', 'wall-songs-tray.exe') { Set-Content (Join-Path $folder $exe) 'x' }
        }
        { Install-WallSongs -Source $bundle -Root $root -User 'x' } | Should -Throw '*has no wall-songs-ears.exe*'
        Set-Content (Join-Path $bundle 'wall-songs-ears.exe') 'x'
        { Install-WallSongs -Source $bundle -Root $root -User 'x' } | Should -Throw '*has no wall-songs-switch.exe*'
        { Install-WallSongs -Source (Join-Path $root 'app\0.1.0') -Root $root -User 'x' } | Should -Throw 'far enough'
    }
    It 'starts what was stopped when even the way back fails' {
        $root = Join-Path $TestDrive 'stuck'
        $source = Join-Path $TestDrive 'stuck new'
        New-Item -ItemType Directory -Force $source, (Join-Path $root 'app\0.1.0') | Out-Null
        foreach ($exe in 'wall-songs.exe', 'wall-songs-ears.exe', 'wall-songs-switch.exe', 'wall-songs-tray.exe') {
            Set-Content (Join-Path $source $exe) 'new'
        }
        Set-Content (Join-Path $root 'app\0.1.0\wall-songs.exe') 'old'
        Set-Content (Join-Path $root 'current.txt') '0.1.0' -NoNewline
        Mock -ModuleName WallSongs.Install Get-ExeVersion { '0.2.0' }
        Mock -ModuleName WallSongs.Install Stop-WallSongs { throw 'it does not end' }
        Mock -ModuleName WallSongs.Install Start-WallSongs {}
        { Install-WallSongs -Source $source -Root $root -User $env:USERNAME } | Should -Throw 'it does not end'
        Should -Invoke -ModuleName WallSongs.Install Start-WallSongs -Times 1 -Exactly
    }
    It 'goes back to the version before when the new one does not draw' {
        $root = Join-Path $TestDrive 'back'
        $source = Join-Path $TestDrive 'new'
        New-Item -ItemType Directory -Force $source, (Join-Path $root 'app\0.1.0') | Out-Null
        foreach ($exe in 'wall-songs.exe', 'wall-songs-ears.exe', 'wall-songs-switch.exe', 'wall-songs-tray.exe') {
            Set-Content (Join-Path $source $exe) 'new'
            Set-Content (Join-Path $root "app\0.1.0\$exe") 'old'
        }
        Set-Content (Join-Path $root 'current.txt') '0.1.0' -NoNewline
        Mock -ModuleName WallSongs.Install Get-ExeVersion { '0.2.0' }
        Mock -ModuleName WallSongs.Install Stop-WallSongs {}
        Mock -ModuleName WallSongs.Install Start-WallSongs {}
        Mock -ModuleName WallSongs.Install Register-Version {}
        Mock -ModuleName WallSongs.Install Wait-WallSongs { throw 'it does not draw' }
        # A user of this machine: the folder of the certificate is opened to them.
        { Install-WallSongs -Source $source -Root $root -User $env:USERNAME } | Should -Throw 'it does not draw'
        Should -Invoke -ModuleName WallSongs.Install Start-WallSongs -Times 2 -Exactly
        Should -Invoke -ModuleName WallSongs.Install Register-Version -Times 1 -Exactly -ParameterFilter { $Version -eq '0.1.0' }
        Get-CurrentVersion $root | Should -Be '0.1.0'
        Get-Content (Join-Path $root 'ears\wall-songs-ears.exe') | Should -Be 'old'
        Get-Content (Join-Path $root 'logs\install.log') -Raw | Should -Match 'going back to 0\.1\.0'
    }
    It 'starts everything again when it cannot even write its log' {
        $root = Join-Path $TestDrive 'full'
        $source = Join-Path $TestDrive 'full-new'
        New-Item -ItemType Directory -Force $source, $root | Out-Null
        foreach ($exe in 'wall-songs.exe', 'wall-songs-ears.exe', 'wall-songs-switch.exe', 'wall-songs-tray.exe') {
            Set-Content (Join-Path $source $exe) 'new'
        }
        Mock -ModuleName WallSongs.Install Get-ExeVersion { '0.2.0' }
        Mock -ModuleName WallSongs.Install Write-InstallLog { if ($Message -match 'failed') { throw 'the disk is full' } }
        Mock -ModuleName WallSongs.Install Stop-WallSongs { throw 'it does not end' }
        Mock -ModuleName WallSongs.Install Start-WallSongs {}
        { Install-WallSongs -Source $source -Root $root -User $env:USERNAME } | Should -Throw 'the disk is full'
        Should -Invoke -ModuleName WallSongs.Install Start-WallSongs -Times 1 -Exactly
    }
}
