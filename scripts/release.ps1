# Builds what a release offers, into target\dist: nadavoria.exe and nadavoria-setup.exe.
# Needs Inno Setup 6: winget install JRSoftware.InnoSetup
# -SetupOnly packs the program that is there: .github/workflows/release.yml signs it in between.
param([switch]$SetupOnly)
$ErrorActionPreference = 'Stop'
Set-Location "$PSScriptRoot\.."
$root = (Get-Location).Path
$iscc = "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" |
    Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Install Inno Setup first: winget install JRSoftware.InnoSetup' }
$version = [regex]::Match((Get-Content Cargo.toml -Raw), '(?m)^version = "(.+?)"').Groups[1].Value

$exe = 'target\dist\release\nadavoria.exe'
if (-not $SetupOnly) {
    # Compilers write the paths of source files into the program; these keep the user's name out of it.
    $env:CARGO_TARGET_DIR = 'target\dist'
    $env:CL = "/d1trimfile:$env:USERPROFILE\"
    $flags = "--remap-path-prefix=$env:USERPROFILE=~", "--remap-path-prefix=$root=nadavoria" | ForEach-Object { "'$_'" }
    cargo build --release --locked --config "target.x86_64-pc-windows-msvc.rustflags=[$($flags -join ',')]"
    if ($LASTEXITCODE) { throw 'The build failed.' }
    $text = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes("$root\$exe"))
    foreach ($path in $env:USERPROFILE, $root) {
        if ($text.IndexOf($path, [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw "$path is in the program." }
    }
}

& $iscc /Qp "/DVersion=$version" "/DExe=$exe" installer\nadavoria.iss
if ($LASTEXITCODE) { throw 'The installer failed.' }
Get-FileHash $exe, target\dist\nadavoria-setup.exe | Format-Table Hash, Path -AutoSize | Out-String -Width 200
