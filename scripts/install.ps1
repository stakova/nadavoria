# Installs Nadavoria for this user: the program and a Start menu shortcut. -Uninstall removes both;
# music, settings and sign-in in %APPDATA%\Nadavoria and %LOCALAPPDATA%\Nadavoria stay.
param([switch]$Uninstall, [string]$Exe = "$PSScriptRoot\..\target\release\nadavoria.exe")
$ErrorActionPreference = 'Stop'
$folder = Join-Path $env:LOCALAPPDATA 'Programs\Nadavoria'
$target = Join-Path $folder 'nadavoria.exe'
$shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'Nadavoria.lnk'

if (Get-Process nadavoria -ErrorAction SilentlyContinue | Where-Object Path -eq $target) {
    throw 'Nadavoria is running. Quit it from its tray icon first.'
}
if ($Uninstall) {
    Remove-Item $shortcut, $target -Force -ErrorAction SilentlyContinue
    if ((Test-Path $folder) -and -not (Get-ChildItem $folder -Force)) { Remove-Item $folder }
    'Nadavoria is removed. Your music, settings and sign-in are kept.'
    return
}
if (-not (Test-Path $Exe)) { throw 'Build it first: cargo build --release' }
New-Item -ItemType Directory -Force $folder | Out-Null
Copy-Item $Exe $target -Force
$link = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut)
$link.TargetPath = $target
$link.WorkingDirectory = $folder
$link.Description = 'Music player for YouTube Music'
$link.Save()
"Installed: $target"
