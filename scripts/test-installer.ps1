# Runs the installer as "Nadavoria Test" (/DTest: its own id, names and folder) into target\try, then removes it.
param([string]$Exe = "$PSScriptRoot\..\target\dist\release\nadavoria.exe")
$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path $Exe).Path
Set-Location "$PSScriptRoot\.."
$try = "$((Get-Location).Path)\target\try"
$iscc = "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" |
    Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Install Inno Setup first: winget install JRSoftware.InnoSetup' }

$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{D2B9A1F4-7E55-4A0B-9B2D-3C5E8F1A6D47}_is1'
$shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'Nadavoria Test.lnk'
$desktop = "$try\desktop\Nadavoria Test.lnk"
$setup = "$try\nadavoria-test-setup.exe"
# Nothing listens there, so most of the setups below go on without yt-dlp.
$nowhere = 'http://127.0.0.1:9/yt-dlp.exe'
$real = 'https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe'
$path = $env:PATH

function Invoke-Quietly($program, $more) {
    $p = Start-Process $program "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART $more" -PassThru
    $null = $p.Handle # without this, ExitCode stays empty
    if (-not $p.WaitForExit(60000)) { taskkill /T /F /PID $p.Id | Out-Null; throw "$program hangs." }
    $p.ExitCode
}
function Install($folder, $tasks, $ytdlp = $nowhere) {
    $more = if ($folder) { "/DIR=`"$folder`" $tasks" }
    $code = Invoke-Quietly $setup "$more /ytdlp=$ytdlp"
    if ($code) { throw "The setup failed with $code." }
}
function Uninstall {
    if (-not (Test-Path $key)) { return }
    $uninstaller = (Get-ItemProperty $key).UninstallString.Trim('"')
    # A failed run can leave the test's key with nothing to run.
    if (-not (Test-Path $uninstaller)) { Remove-Item $key; Remove-Item $shortcut -ErrorAction SilentlyContinue; return }
    $null = Invoke-Quietly $uninstaller ''
    # The uninstaller goes on in a copy of itself.
    for ($i = 0; $i -lt 100 -and ((Test-Path $key) -or (Test-Path $shortcut)); $i++) { Start-Sleep -Milliseconds 100 }
}
function Assert($ok, $what) { if (-not $ok) { throw "Failed: $what" } }
# The setup's log has to say why: without the check, setup itself fails a little later.
function Assert-Refused($folder, $why) {
    Assert (Invoke-Quietly $setup "/DIR=`"$folder`" /LOG=`"$try\setup.log`"") "$folder was accepted"
    Assert (Select-String -Path "$try\setup.log" -Pattern $why -SimpleMatch -Quiet) "$folder was not refused by its check"
}
function Assert-In($folder) {
    Assert (Test-Path "$folder\nadavoria.exe") "no program in $folder"
    Assert ((Get-ItemProperty $key).InstallLocation -eq "$folder\") "Windows does not list $folder"
}

Uninstall
if (Test-Path $try) { Remove-Item $try -Recurse -Force }
try {
    & $iscc /Qp /DTest /DVersion=0.0.0 "/DExe=$(Resolve-Path $Exe -Relative)" "/O$try" installer\nadavoria.iss
    if ($LASTEXITCODE) { throw 'The installer failed.' }
    # Without /DTest support this would be the real setup: never run that here.
    if (-not (Test-Path $setup)) { throw 'The installer does not know /DTest.' }

    # The user's own yt-dlp would keep the setup from downloading one.
    $env:PATH = "$env:SystemRoot\System32"
    Install "$try\a b"
    Assert-In "$try\a b"
    Assert (-not (Test-Path "$try\a b\nadavoria-yt-dlp.exe")) 'yt-dlp came from nowhere'

    New-Item "$try\own" -ItemType Directory | Out-Null
    Set-Content "$try\own\yt-dlp.exe" 'own'
    $env:PATH += ";$try\own"
    Install '' '' $real
    Assert-In "$try\a b"
    Assert (-not (Test-Path "$try\a b\nadavoria-yt-dlp.exe")) 'yt-dlp was downloaded though the user has one'
    $env:PATH = "$env:SystemRoot\System32"

    Install "$try\c" '' $real
    Assert-In "$try\c"
    Assert ((& "$try\c\nadavoria-yt-dlp.exe" --version) -match '^\d{4}\.') 'yt-dlp was not installed'
    Assert (-not (Test-Path "$try\a b")) 'the old folder is still there'
    $to = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut).TargetPath
    Assert ($to -eq "$try\c\nadavoria.exe") "the shortcut goes to $to"

    # Another program's uninstaller in the same folder stays; ours has the next number there.
    New-Item "$try\e" -ItemType Directory | Out-Null
    'exe', 'dat' | ForEach-Object { Set-Content "$try\e\unins000.$_" 'another' }
    Install "$try\e" '/TASKS=desktopicon'
    Assert-In "$try\e"
    Assert (Test-Path "$try\e\nadavoria-yt-dlp.exe") 'yt-dlp was lost in a move without a download'
    Assert (Test-Path $desktop) 'no shortcut on the desktop'
    Assert ((Get-ItemProperty $key).UninstallString -like '*unins001.exe"') 'our uninstaller has another name'
    Install "$try\c" '/TASKS='
    Assert (((Get-ChildItem "$try\e").Name -join ' ') -eq 'unins000.dat unins000.exe') 'not only ours was removed'
    Assert (-not (Test-Path $desktop)) 'a shortcut to the old folder is left'

    Set-Content "$try\c\mine.txt" 'mine'
    Install "$try\d" '/TASKS=desktopicon'
    Assert-In "$try\d"
    Assert (Test-Path "$try\c\mine.txt") 'a file of the user''s was removed'
    Assert (-not (Test-Path "$try\c\nadavoria.exe")) 'the old program is still there'

    # What Windows runs to uninstall is deleted only if it looks like an uninstaller of ours.
    Set-Content "$try\d\other.exe" 'another'
    Set-ItemProperty $key UninstallString "`"$try\d\other.exe`""
    Install "$try\f"
    Assert (Test-Path "$try\d\other.exe") 'a program that is no uninstaller was removed'
    Remove-Item "$try\d" -Recurse
    Install "$try\d"

    # The same folder under another name is not an old copy. (Not a junction: setup will not write through one.)
    $drive = [string][char[]](90..68 | Where-Object { -not (Test-Path "$([char]$_):\") } | Select-Object -First 1) + ':'
    subst $drive $try
    Assert (-not $LASTEXITCODE) "no drive $drive"
    try {
        Install "$drive\d"
        Assert-In "$drive\d"
        Assert (Test-Path "$try\d\nadavoria.exe") 'a second name of the folder lost the program'
        Install "$try\d"
    } finally {
        subst $drive /D
    }

    # A folder that cannot be written to (here: inside a file) stops a silent setup.
    Assert-Refused "$try\c\mine.txt\x" 'cannot write to this folder'
    # Nor is Program Files taken, whoever runs the setup.
    Assert-Refused "$env:ProgramFiles\Nadavoria Test" 'needs an administrator'
    Assert-Refused "${env:ProgramFiles(x86)}\Nadavoria Test" 'needs an administrator'
    # Its short name is no way around that. Some drives have none.
    $short = (New-Object -ComObject Scripting.FileSystemObject).GetFolder($env:ProgramFiles).ShortPath
    Assert-Refused "$short\Nadavoria Test" 'needs an administrator'
    Assert-In "$try\d"

    Uninstall
    Assert (-not (Test-Path $key)) 'the key is still there'
    Assert (-not (Test-Path $shortcut)) 'the shortcut is still there'
    Assert (-not (Test-Path "$try\d\nadavoria.exe")) 'the program is still there'
    Assert (-not (Test-Path "$try\d\nadavoria-yt-dlp.exe")) 'yt-dlp is still there'
    'All checks passed.'
} finally {
    $env:PATH = $path
    Uninstall
    if (Test-Path $try) { Remove-Item $try -Recurse -Force }
}
