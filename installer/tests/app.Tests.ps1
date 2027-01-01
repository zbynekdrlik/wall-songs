# Whether an installation works is decided by app.ps1 from what the service says of itself. A real
# one (real-install.ps1) comes through a few of these states only.
Describe 'Works' {
    BeforeAll {
        # As in the module that asks it.
        Set-StrictMode -Version Latest
        $works = (& (Join-Path $PSScriptRoot '..\app.ps1')).Works
        # What it waits for in a state of the service; '' when it works.
        function Get-Reason([hashtable]$Is = @{}, [hashtable]$Wall = $null) {
            $status = @{ state = 'on'; engine = 'drawing'; sound = 'missing'; wall = $null }
            foreach ($key in $Is.Keys) { $status[$key] = $Is[$key] }
            foreach ($key in 'engine', 'sound') { $status[$key] = @{ state = $status[$key]; error = $null } }
            if ($null -ne $Wall) {
                $status.wall = @{ shows = $null; resolume = $null; direct = $false; error = $null }
                foreach ($key in $Wall.Keys) { $status.wall[$key] = $Wall[$key] }
            }
            "$(& $works $null ($status | ConvertTo-Json -Depth 4 | ConvertFrom-Json))"
        }
    }
    It 'waits for a picture' {
        Get-Reason | Should -Be ''
        Get-Reason @{ engine = 'starting' } | Should -Match '^the engine is starting'
        Get-Reason @{ engine = 'failed' } | Should -Match '^the engine is failed'
    }
    It 'waits until it is known whether the ears run, and not for a sound' {
        Get-Reason @{ sound = 'starting' } | Should -Match 'ears'
        Get-Reason @{ sound = 'unset' } | Should -Be ''
    }
    It 'waits for neither while somebody has turned it off' {
        Get-Reason @{ state = 'off'; engine = 'starting'; sound = 'starting' } | Should -Be ''
    }
    It 'waits for the switch of the wall, on and off, until it works or says why not' {
        foreach ($state in 'on', 'off') {
            Get-Reason @{ state = $state } @{} | Should -Match 'switch of the wall'
            Get-Reason @{ state = $state } @{ shows = 'wall-songs' } | Should -Be ''
            Get-Reason @{ state = $state } @{ error = 'no NDI' } | Should -Be ''
        }
    }
    It 'does not wait for the switch while the wall takes another program, or Resolume does not send' {
        Get-Reason @{} @{ direct = $true } | Should -Be ''
        Get-Reason @{} @{ resolume = $false } | Should -Be ''
        Get-Reason @{} @{ resolume = $true } | Should -Match 'switch of the wall'
    }
}
