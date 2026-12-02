# Phase 0 probe for "Claude Desktop per account" on Windows (docs/windows-app-plan.md), steps 1-2:
#   1. install Claude Desktop (MSIX) and report where Claude.exe and its launch alias land;
#   2. launch it with --user-data-dir and check that the folder fills up while the default
#      user-data folders stay absent.
# Sign-in (steps 3-5) needs a person and is not covered. Run on a machine without Claude Desktop:
# a folder already present before the launch makes the "default folder untouched" check meaningless.
$ErrorActionPreference = 'Stop'

$Arch = $env:PROCESSOR_ARCHITECTURE -eq 'ARM64' ? 'arm64' : 'x64'
$MsixUrl = "https://claude.ai/api/desktop/win32/$Arch/msix/latest/redirect"
$Alias = 'claude-desktop.exe'           # uap5:ExecutionAlias in the package manifest
$WaitSeconds = 60
$Probe = Join-Path ($env:RUNNER_TEMP ? $env:RUNNER_TEMP : $env:TEMP) 'haryx-desktop-probe'
$Folder = Join-Path $Probe 'acct1'

function Stop-Desktop {
    Get-Process -Name 'Claude' -ErrorAction SilentlyContinue | Stop-Process -Force
}

# Every place Desktop could put its own data when the folder argument is ignored. Read after
# install, because the Packages folder name carries the publisher hash.
function Get-DefaultFolders {
    $folders = @(
        (Join-Path $env:APPDATA 'Claude'),
        (Join-Path $env:LOCALAPPDATA 'Claude-Data')
    )
    Get-ChildItem (Join-Path $env:LOCALAPPDATA 'Packages') -Directory -Filter 'Claude_*' -ErrorAction SilentlyContinue |
        ForEach-Object { $folders += Join-Path $_.FullName 'LocalCache\Roaming\Claude' }
    $folders
}

Write-Host '== Step 1: install'
New-Item -ItemType Directory -Force -Path $Probe | Out-Null
$msix = Join-Path $Probe 'Claude.msix'
Invoke-WebRequest -Uri $MsixUrl -OutFile $msix
Add-AppxPackage -Path $msix
$package = Get-AppxPackage -Name 'Claude' | Select-Object -First 1
if (-not $package) { throw 'Claude Desktop package is not registered after Add-AppxPackage.' }
$aliasPath = Join-Path $env:LOCALAPPDATA "Microsoft\WindowsApps\$Alias"
Write-Host "version:         $($package.Version)"
Write-Host "family name:     $($package.PackageFamilyName)"
Write-Host "install folder:  $($package.InstallLocation)"
Write-Host "Claude.exe:      $(Join-Path $package.InstallLocation 'app\Claude.exe')"
Write-Host "launch alias:    $aliasPath (exists: $(Test-Path $aliasPath))"
if (-not (Test-Path $aliasPath)) { throw "The $Alias launch alias was not created." }

$defaults = Get-DefaultFolders
$preexisting = $defaults | Where-Object { Test-Path $_ }
if ($preexisting) { throw "Default folders exist before the launch, so the probe cannot tell: $($preexisting -join ', ')" }

Write-Host '== Step 2: launch with --user-data-dir'
Stop-Desktop
Start-Process -FilePath $aliasPath -ArgumentList "--user-data-dir=`"$Folder`""
$deadline = (Get-Date).AddSeconds($WaitSeconds)
while ((Get-Date) -lt $deadline -and -not (Test-Path (Join-Path $Folder 'Local State'))) {
    Start-Sleep -Seconds 2
}
# What a launcher would read to learn the running Desktop's folder (macOS reads the same).
$cmdlines = Get-CimInstance Win32_Process -Filter "Name = 'Claude.exe'" | ForEach-Object CommandLine
Start-Sleep -Seconds 5   # let a late write to a default folder show up before checking
Stop-Desktop

Write-Host 'Claude.exe command lines:'
$cmdlines | ForEach-Object { Write-Host "  $_" }
Write-Host "Files in ${Folder}:"
Get-ChildItem $Folder -ErrorAction SilentlyContinue | ForEach-Object { Write-Host "  $($_.Name)" }

$failures = @()
if (-not $cmdlines) { $failures += 'Claude.exe was not running.' }
elseif (-not ($cmdlines | Where-Object { $_ -like "*--user-data-dir=*$Folder*" })) {
    $failures += 'No Claude.exe process carries the --user-data-dir argument.'
}
if (-not (Test-Path (Join-Path $Folder 'Local State'))) {
    $failures += "The account folder has no 'Local State' after $WaitSeconds seconds."
}
foreach ($default in $defaults) {
    if (-not (Test-Path $default)) { continue }
    # Desktop 6.28899.6 creates an empty Claude-Data on every start (its MSIX userData
    # relocation target); only files there mean data went outside the account folder.
    $files = Get-ChildItem $default -Recurse -Force -File -ErrorAction SilentlyContinue
    if (-not $files) {
        Write-Host "note: $default exists but is empty"
        continue
    }
    $failures += "Desktop also wrote its default folder: $default"
    $files | ForEach-Object { Write-Host ("  {0,10}  {1}" -f $_.Length, $_.FullName) }
}

if ($failures) {
    $failures | ForEach-Object { Write-Host "FAIL: $_" }
    exit 1
}
Write-Host 'PASS: Desktop used the --user-data-dir folder and left its default folders alone.'
