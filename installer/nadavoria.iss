; The installer. scripts/release.ps1 builds it: ISCC /DVersion=<version> /DExe=<path> installer\nadavoria.iss
; /DTest builds "Nadavoria Test", for scripts/test-installer.ps1: it shares nothing with the installed app.
#ifdef Test
  #define Name "Nadavoria Test"
  #define Id "{{D2B9A1F4-7E55-4A0B-9B2D-3C5E8F1A6D47}"
  #define Setup "nadavoria-test-setup"
#else
  #define Name "Nadavoria"
  #define Id "{{6E0B7C53-3F0B-4C8E-9C1C-6C1B8B0C6B1A}"
  #define Setup "nadavoria-setup"
#endif
[Setup]
; Windows knows the installed app by this. Never change it, or an update installs beside the old one.
AppId={#Id}
AppName={#Name}
AppVersion={#Version}
VersionInfoVersion={#Version}
AppPublisher=stakova
AppPublisherURL=https://github.com/stakova/nadavoria
; For this user only, so nobody is asked for an administrator. The same folder as scripts/install.ps1.
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\{#Name}
; Asked every time; an update offers the folder in use.
DisableDirPage=no
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
MinVersion=10.0
; The app holds this while it runs. It lives on in the tray, so people are asked to quit it there.
AppMutex=Local\{#Name}
CloseApplications=no
SetupIconFile=..\assets\logo\icons\icon.ico
UninstallDisplayIcon={app}\nadavoria.exe
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
OutputDir=..\target\dist
OutputBaseFilename={#Setup}

[Tasks]
Name: desktopicon; Description: "Create a &desktop shortcut"; Flags: unchecked

[Files]
Source: "..\{#Exe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
; This is what Windows search finds.
Name: "{userprograms}\{#Name}"; Filename: "{app}\nadavoria.exe"; Comment: "Music player for YouTube Music"
Name: "{userdesktop}\{#Name}"; Filename: "{app}\nadavoria.exe"; Tasks: desktopicon

; The test build never starts the app: it would be taken for the user's own.
#ifndef Test
[Run]
Filename: "{app}\nadavoria.exe"; Description: "Start Nadavoria"; Flags: nowait postinstall skipifsilent
#endif

[Code]
var
  // Where the app is installed now; empty the first time.
  Previous: String;

procedure InitializeWizard;
begin
  if not RegQueryStringValue(HKCU, ExpandConstant('Software\Microsoft\Windows\CurrentVersion\Uninstall\{#SetupSetting("AppId")}_is1'),
    'InstallLocation', Previous) then
    Previous := '';
end;

// Tries it: makes the folder and a file in it, then removes what was made.
function CanWrite(Folder: String): Boolean;
var
  There, Probe: String;
begin
  There := Folder;
  while not DirExists(There) and (ExtractFileDir(There) <> There) do
    There := ExtractFileDir(There);
  Probe := GenerateUniqueName(Folder, '.tmp');
  Result := ForceDirectories(Folder) and SaveStringToFile(Probe, '', False);
  DeleteFile(Probe);
  while (CompareText(Folder, There) <> 0) and RemoveDir(Folder) do
    Folder := ExtractFileDir(Folder);
end;

function NextButtonClick(Page: Integer): Boolean;
begin
  Result := (Page <> wpSelectDir) or CanWrite(RemoveBackslashUnlessRoot(WizardDirValue));
  if not Result then
    SuppressibleMsgBox('Nadavoria cannot write to this folder. Choose one of your own, such as D:\Nadavoria. '
      + 'Program Files needs an administrator, and updates from inside the app would fail there.', mbError, MB_OK, IDOK);
end;

// One folder can be spelled in several ways (case, short names, junctions), so a file put in one is looked for in the other.
function Elsewhere(Old, New: String): Boolean;
var
  Probe: String;
begin
  Probe := GenerateUniqueName(New, '.tmp');
  Result := (CompareText(Old, New) <> 0) and SaveStringToFile(Probe, '', False)
    and not FileExists(AddBackslash(Old) + ExtractFileName(Probe));
  DeleteFile(Probe);
end;

// After a move, one copy remains. Only our own files go; the folder stays if anything else is in it.
procedure CurStepChanged(Step: TSetupStep);
var
  Old: String;
begin
  Old := RemoveBackslashUnlessRoot(Previous);
  if (Step <> ssPostInstall) or (Old = '') or not FileExists(AddBackslash(Old) + 'nadavoria.exe')
    or not Elsewhere(Old, ExpandConstant('{app}')) then
    exit;
  Old := AddBackslash(Old);
  DeleteFile(Old + 'nadavoria.exe');
  DeleteFile(Old + 'nadavoria.old.exe');
  DeleteFile(Old + 'LICENSE');
  DeleteFile(Old + 'THIRD-PARTY-NOTICES.txt');
  DeleteFile(Old + 'unins000.exe');
  DeleteFile(Old + 'unins000.dat');
  RemoveDir(RemoveBackslashUnlessRoot(Old));
end;
