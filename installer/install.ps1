<#
.SYNOPSIS
  Installs wall-songs, or a newer version of it, and waits until it draws. When it does not, the
  version before is started again.
.DESCRIPTION
  Run it as administrator from the unpacked bundle. To go back to the version before, run it with
  -Source C:\ProgramData\wall-songs\app\<version>. A version from before the ears does not know the
  part [sound] of config.toml: put a # before its lines first.
.PARAMETER User
  The desktop user the engine and the icon run for. Without it, the one who is logged on.
#>
#Requires -RunAsAdministrator
param(
    [string]$Source = $PSScriptRoot,
    [string]$Root = (Join-Path $env:ProgramData 'wall-songs'),
    [string]$User = (Get-CimInstance Win32_ComputerSystem).UserName
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if (-not $User) { throw 'nobody is logged on at the desktop; say who with -User' }
Import-Module (Join-Path $PSScriptRoot 'WallSongs.Install.psm1') -Force
if (-not $env:NDI_RUNTIME_DIR_V6) {
    Write-Warning 'NDI 6 Runtime does not seem to be installed (https://ndi.video): nothing will be sent.'
}
Install-WallSongs -Source (Resolve-Path $Source).Path -Root $Root -User $User | ConvertTo-Json -Depth 5
