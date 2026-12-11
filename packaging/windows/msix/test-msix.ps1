# Microsoft Store package check for CI (packaging/windows/README.md): the staged package,
# registered from its folder, keeps kabl's user data and logs in the real %APPDATA%\kabl and
# %LOCALAPPDATA%\kabl, where the plugins read them, and not in its private per-package copies.
# Needs admin rights (it turns on developer mode) and changes the machine: run it on a throwaway
# runner or VM, never on a workstation.
#
#   powershell -File test-msix.ps1 -Folder <staged kabl-<version>-msix> -Mesa <dir>
#
# Windows PowerShell 5.1, whose Appx cmdlets load natively. Mesa's DLLs (opengl32.dll from dir)
# sit in the folder only while the app runs.
param(
    [Parameter(Mandatory)][string]$Folder,
    [Parameter(Mandatory)][string]$Mesa
)
$ErrorActionPreference = 'Stop'

$name = 'stcksmsh.Kabl'
$family = 'stcksmsh.Kabl_7heyjfhdwbq50'
$roaming = Join-Path $env:APPDATA 'kabl'
$local = Join-Path $env:LOCALAPPDATA 'kabl'
$log = Join-Path $local 'logs\kabl.log'
# Written at the first launch of a profile (lesson 00 starts), before the window opens.
$library = Join-Path $roaming 'library.json'
$cache = Join-Path $env:LOCALAPPDATA "Packages\$family\LocalCache"
$private = @((Join-Path $cache 'Roaming\kabl'), (Join-Path $cache 'Local\kabl'))

function Fail([string]$msg) { Write-Host "FAIL: $msg"; exit 1 }
function Pass([string]$msg) { Write-Host "PASS: $msg" }

$Folder = (Resolve-Path -LiteralPath $Folder).Path
$manifest = Join-Path $Folder 'AppxManifest.xml'

# Registering an unsigned package from a folder needs developer mode.
$unlock = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock'
if (-not (Test-Path $unlock)) { New-Item -Path $unlock | Out-Null }
New-ItemProperty -Path $unlock -Name AllowDevelopmentWithoutDevLicense -PropertyType DWord -Value 1 -Force | Out-Null

# The installer checks leave files here. A file that already exists is written in place even
# under virtualization, so only a missing folder shows where new files go.
foreach ($d in $roaming, $local) {
    if (Test-Path -LiteralPath $d) { Remove-Item -LiteralPath $d -Recurse -Force }
}

$dlls = @(Get-ChildItem -LiteralPath $Mesa -Filter *.dll)
$dlls | Copy-Item -Destination $Folder
$start = $null; $found = @(); $privateLog = $null
try {
    Add-AppxPackage -Register $manifest
    Pass "registered $manifest"
    Start-Process -FilePath explorer.exe -ArgumentList "shell:AppsFolder\$family!kabl"
    for ($i = 0; $i -lt 120 -and -not ($start -and (Test-Path -LiteralPath $library)); $i++) {
        Start-Sleep -Seconds 1
        if (Test-Path -LiteralPath $log) {
            $start = Select-String -LiteralPath $log -Pattern 'start kabl-ui' -SimpleMatch | Select-Object -First 1
        }
    }
    # Read before the package is removed, which deletes its private folders.
    $found = @($private | Where-Object { Test-Path -LiteralPath $_ })
    $p = Join-Path $cache 'Local\kabl\logs\kabl.log'
    if (Test-Path -LiteralPath $p) { $privateLog = Get-Content -LiteralPath $p -Tail 40 }
} finally {
    Get-Process -Name kabl-ui -ErrorAction SilentlyContinue | ForEach-Object {
        Stop-Process -Id $_.Id -Force; $_.WaitForExit()
    }
    Get-AppxPackage -Name $name | Remove-AppxPackage
    $dlls | ForEach-Object { Remove-Item -LiteralPath (Join-Path $Folder $_.Name) }
}
if (Test-Path -LiteralPath $log) { Write-Host "--- $log"; Get-Content -LiteralPath $log -Tail 40 }
if ($privateLog) { Write-Host "--- private copy of the log"; $privateLog }
foreach ($d in $found) { Write-Host "--- $d"; Get-ChildItem -LiteralPath $d -Recurse -Name }
if ($found) { Fail "virtualized writes in $($found -join ', '): the app does not share AppData with the plugins" }
Pass "no private copy in $cache"
if (-not $start) { Fail "no 'start kabl-ui' line in $log within 120 s" }
Pass "log in the real folder: $($start.Line)"
if (-not (Test-Path -LiteralPath $library -PathType Leaf)) { Fail "no $library within 120 s" }
Pass "user data in the real folder: $library"
if (Get-AppxPackage -Name $name) { Fail "$name is still registered" }
Pass "$name removed"
