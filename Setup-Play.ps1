# Create a fresh Google Play device. No guest data, SDK images or accounts are copied.
[CmdletBinding()]
param([string]$Sdk = $env:ANDROID_HOME)
$ErrorActionPreference = "Stop"
$name = "DroidLaunch_Desktop_36"
$pkg = "system-images;android-36;google_apis_playstore;x86_64"
if (!$Sdk) { throw "Set ANDROID_HOME to the installed Android SDK." }
$manager = Join-Path $Sdk "cmdline-tools\latest\bin\avdmanager.bat"
foreach ($file in $manager,(Join-Path $Sdk "emulator\emulator.exe"),(Join-Path $Sdk "system-images\android-36\google_apis_playstore\x86_64\system.img")) {
    if (!(Test-Path -LiteralPath $file -PathType Leaf)) { throw "Missing $file. Install the Android SDK emulator and $pkg through SDK Manager." }
}
$dir = Join-Path $env:USERPROFILE ".android\avd"
$cfg = Join-Path $dir "$name.avd\config.ini"
if ((Test-Path -LiteralPath (Join-Path $dir "$name.ini")) -or (Test-Path -LiteralPath (Split-Path $cfg -Parent))) {
    throw "The device already exists. Existing data has been left in place."
}
$env:ANDROID_AVD_HOME = $dir
'no' | & $manager create avd -n $name -k $pkg -d pixel_6
if ($LASTEXITCODE) { throw "Could not create the Google Play device." }
$values = [ordered]@{
    'PlayStore.enabled' = 'yes'
    'hw.audioInput' = 'no'
    'hw.audioOutput' = 'yes'
    'hw.keyboard' = 'yes'
    'hw.cpu.ncore' = '2'
    'hw.gpu.enabled' = 'yes'
    'hw.gpu.mode' = 'auto'
    'hw.lcd.width' = '720'
    'hw.lcd.height' = '1600'
    'hw.lcd.density' = '280'
    'hw.ramSize' = '2560'
    'hw.camera.front' = 'none'
    'hw.camera.back' = 'none'
}
$lines = foreach ($line in [IO.File]::ReadAllLines($cfg)) {
    if (!$values.Contains(($line -split '=',2)[0])) { $line }
}
$lines += $values.GetEnumerator() | ForEach-Object { "$($_.Key)=$($_.Value)" }
[IO.File]::WriteAllLines($cfg, [string[]]$lines, [Text.UTF8Encoding]::new($false))
Write-Output "Created $name. No account has been added."
