# Microsoft Store package check for CI (packaging/windows/README.md): the staged package,
# registered from its folder, writes kabl's library and settings to <Documents>\kabl, where the
# plugins read them, and nothing of the user's data to the package's private copy of AppData.
# The logs are the exception: new files under %LOCALAPPDATA% are virtualized, so the log is
# looked for in the real folder and in the private copy, and only there. The logs are read by
# nobody else, so it is no failure if they are private.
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
$docs = Join-Path ([Environment]::GetFolderPath('MyDocuments')) 'kabl'
$roaming = Join-Path $env:APPDATA 'kabl'
$local = Join-Path $env:LOCALAPPDATA 'kabl'
$cache = Join-Path $env:LOCALAPPDATA "Packages\$family\LocalCache"
$privateRoaming = Join-Path $cache 'Roaming\kabl'
$privateLocal = Join-Path $cache 'Local\kabl'
$logs = @((Join-Path $local 'logs\kabl.log'), (Join-Path $privateLocal 'logs\kabl.log'))
# Written at the first launch of a profile (lesson 00 starts), before the window opens.
$library = Join-Path $docs 'library.json'

function Fail([string]$msg) { Write-Host "FAIL: $msg"; exit 1 }
function Pass([string]$msg) { Write-Host "PASS: $msg" }

Write-Host "Windows $([Environment]::OSVersion.Version)"

$Folder = (Resolve-Path -LiteralPath $Folder).Path
$manifest = Join-Path $Folder 'AppxManifest.xml'
$patches = "$Folder\share\kabl\patches;"

function Stop-Kabl {
    Get-Process -Name kabl-ui -ErrorAction SilentlyContinue | ForEach-Object {
        Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue
        if (-not $_.WaitForExit(30000)) { Write-Host "kabl-ui $($_.Id) did not exit" }
    }
}

# Registering an unsigned package from a folder needs developer mode.
$unlock = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock'
if (-not (Test-Path $unlock)) { New-Item -Path $unlock | Out-Null }
New-ItemProperty -Path $unlock -Name AllowDevelopmentWithoutDevLicense -PropertyType DWord -Value 1 -Force | Out-Null

# The installer checks leave files in %APPDATA%\kabl (which the app would copy to Documents once)
# and %LOCALAPPDATA%\kabl. A file that already exists is written in place even under
# virtualization, so only a missing folder shows where new files go.
foreach ($d in $docs, $roaming, $local) {
    if (Test-Path -LiteralPath $d) { Remove-Item -LiteralPath $d -Recurse -Force }
}

$dlls = @(Get-ChildItem -LiteralPath $Mesa -Filter *.dll)
$dlls | Copy-Item -Destination $Folder
$start = $null; $factory = $null; $running = $false; $found = @(); $listing = @(); $log = $null; $logTail = @()
try {
    Add-AppxPackage -Register $manifest
    Pass "registered $manifest"
    # Started by explorer through its app id, so this script's environment (GALLIUM_DRIVER and
    # the like) does not reach the app: Mesa uses its default driver.
    Start-Process -FilePath explorer.exe -ArgumentList "shell:AppsFolder\$family!kabl"
    $ready = $false
    for ($i = 0; $i -lt 120 -and -not $ready; $i++) {
        Start-Sleep -Seconds 1
        $log = $logs | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
        if ($log) {
            $start = Select-String -LiteralPath $log -Pattern 'start kabl-ui' -SimpleMatch | Select-Object -First 1
            $factory = Select-String -LiteralPath $log -Pattern 'factory sounds: ' -SimpleMatch | Select-Object -First 1
        }
        $ready = $start -and $factory -and (Test-Path -LiteralPath $library)
    }
    # Let the app run on, so writes after start-up are seen too, then check it did not crash.
    if ($ready) { Start-Sleep -Seconds 5 }
    $running = [bool](Get-Process -Name kabl-ui -ErrorAction SilentlyContinue)
    Stop-Kabl
    # Read once the app has stopped and before the package is removed, which deletes its
    # private folders.
    $found = @($privateRoaming, $roaming | Where-Object { Test-Path -LiteralPath $_ })
    # Anything in the private %LOCALAPPDATA%\kabl other than logs is user data in the wrong place.
    $stray = @(Get-ChildItem -LiteralPath $privateLocal -Force -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -ne 'logs' })
    $found += @($stray | ForEach-Object { $_.FullName })
    $listing = @(foreach ($d in $privateRoaming, $privateLocal) {
        if (Test-Path -LiteralPath $d) { "--- $d"; Get-ChildItem -LiteralPath $d -Recurse -Name }
    })
    if ($log) { $logTail = Get-Content -LiteralPath $log -Tail 40 }
} finally {
    Stop-Kabl
    # First, so a failed removal neither leaves them in the folder nor hides an earlier error.
    $dlls | ForEach-Object { Remove-Item -LiteralPath (Join-Path $Folder $_.Name) -ErrorAction Continue }
    Get-AppxPackage -Name $name | Remove-AppxPackage -ErrorAction Continue
}
if ($log) { Write-Host "--- $log"; $logTail }
$listing
if ($found) { Fail "user data outside Documents\kabl, in $($found -join ', ')" }
Pass "no user data in AppData or the package's private copy of it"
if (-not $start) { Fail "no 'start kabl-ui' line in the log ($($logs -join ' or ')) within 120 s" }
Pass "log at ${log}: $($start.Line)"
if (-not $factory) { Fail "no 'factory sounds:' line in the log within 120 s" }
if ($factory.Line -notlike "*factory sounds: *$patches*") {
    Fail "factory sounds not found at $patches`: $($factory.Line)"
}
Pass "found the package's factory sounds: $($factory.Line)"
if (-not (Test-Path -LiteralPath $library -PathType Leaf)) { Fail "no $library within 120 s" }
Pass "library in Documents: $library"
if (-not $running) { Fail "kabl-ui was not running 5 s after start-up (crashed or never started)" }
Pass "kabl-ui still running 5 s after start-up"
if (Get-AppxPackage -Name $name) { Fail "$name is still registered" }
Pass "$name removed"
