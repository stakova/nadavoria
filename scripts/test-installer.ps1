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
$setup = "$try\nadavoria-test-setup.exe"

function Invoke-Quietly($program, $more) {
    $p = Start-Process $program "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART $more" -PassThru
    $null = $p.Handle # without this, ExitCode stays empty
    if (-not $p.WaitForExit(60000)) { taskkill /T /F /PID $p.Id | Out-Null; throw "$program hangs." }
    $p.ExitCode
}
function Install($folder) {
    $more = if ($folder) { "/DIR=`"$folder`"" }
    $code = Invoke-Quietly $setup $more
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

    Install "$try\a b"
    Assert-In "$try\a b"

    Install
    Assert-In "$try\a b"

    Install "$try\c"
    Assert-In "$try\c"
    Assert (-not (Test-Path "$try\a b")) 'the old folder is still there'
    $to = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut).TargetPath
    Assert ($to -eq "$try\c\nadavoria.exe") "the shortcut goes to $to"

    Set-Content "$try\c\mine.txt" 'mine'
    Install "$try\d"
    Assert-In "$try\d"
    Assert (Test-Path "$try\c\mine.txt") 'a file of the user''s was removed'
    Assert (-not (Test-Path "$try\c\nadavoria.exe")) 'the old program is still there'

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
    Assert (Invoke-Quietly $setup "/DIR=`"$try\c\mine.txt\x`"") 'a folder nobody can write to was accepted'
    Assert-In "$try\d"

    Uninstall
    Assert (-not (Test-Path $key)) 'the key is still there'
    Assert (-not (Test-Path $shortcut)) 'the shortcut is still there'
    Assert (-not (Test-Path "$try\d\nadavoria.exe")) 'the program is still there'
    'All 7 checks passed.'
} finally {
    Uninstall
    if (Test-Path $try) { Remove-Item $try -Recurse -Force }
}
