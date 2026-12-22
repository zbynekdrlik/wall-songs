<#
.SYNOPSIS
  Stops wall-songs and removes its tasks and its firewall rule. The songs, the configuration and
  the logs in its folder stay.
#>
#Requires -RunAsAdministrator
param([string]$Root = (Join-Path $env:ProgramData 'wall-songs'))
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
Import-Module (Join-Path $PSScriptRoot 'WallSongs.Install.psm1') -Force
Uninstall-WallSongs -Root $Root
