# For CI, the same as crashed.sh on Windows. `crashed.ps1 watch` before the tests: a program that
# ends with a memory fault leaves its memory in a file. `crashed.ps1 tell` after a failed job: where
# each of them was in all its threads.
param([Parameter(Mandatory)][ValidateSet('watch', 'tell')][string]$What)
$ErrorActionPreference = 'Stop'
$cores = 'C:\cores'
if ($What -eq 'watch') {
    New-Item -ItemType Directory -Force $cores | Out-Null
    $key = 'HKLM:\SOFTWARE\Microsoft\Windows\Windows Error Reporting\LocalDumps'
    New-Item -Force $key | Out-Null
    New-ItemProperty -Force $key -Name DumpFolder -PropertyType ExpandString -Value $cores | Out-Null
    # 2: the whole memory.
    New-ItemProperty -Force $key -Name DumpType -PropertyType DWord -Value 2 | Out-Null
    New-ItemProperty -Force $key -Name DumpCount -PropertyType DWord -Value 5 | Out-Null
    exit 0
}
$files = @(Get-ChildItem $cores -Filter *.dmp)
"$($files.Count) programs crashed"
if ($files.Count -eq 0) { exit 0 }
$cdb = "${env:ProgramFiles(x86)}\Windows Kits\10\Debuggers\x64\cdb.exe"
if (-not (Test-Path $cdb)) { throw "no debugger: $cdb" }
$symbols = 'srv*C:\symbols*https://msdl.microsoft.com/download/symbols'
foreach ($file in $files) {
    "::group::$($file.Name)"
    & $cdb -z $file.FullName -y $symbols -c '.lines; .ecxr; r; kL 40; ~*kL 25; lm; q' 2>&1 |
        ForEach-Object { "$_" } | Where-Object { $_ -notmatch '^(NatVis|\*+ |Deferred|ModLoad)' }
    '::endgroup::'
}
exit 0
