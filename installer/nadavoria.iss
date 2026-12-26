; The installer. scripts/release.ps1 builds it: ISCC /DVersion=<version> /DExe=<path> installer\nadavoria.iss
; /DTest builds "Nadavoria Test", for scripts/test-installer.ps1: it shares nothing with the installed app.
#ifdef Test
  #define Name "Nadavoria Test"
  #define Id "{{D2B9A1F4-7E55-4A0B-9B2D-3C5E8F1A6D47}"
  #define Setup "nadavoria-test-setup"
  ; Beside the setup: a test leaves the user's desktop alone.
  #define Desktop "{src}\desktop"
  #define YtDlp "{param:ytdlp}"
#else
  #define Name "Nadavoria"
  #define Id "{{6E0B7C53-3F0B-4C8E-9C1C-6C1B8B0C6B1A}"
  #define Setup "nadavoria-setup"
  #define Desktop "{userdesktop}"
  #define YtDlp "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe"
#endif
[Setup]
; Windows knows the installed app by this. Never change it, or an update installs beside the old one.
AppId={#Id}
AppName={#Name}
AppVersion={#Version}
VersionInfoVersion={#Version}
VersionInfoProductTextVersion={#Version}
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
; Downloaded by PrepareToInstall. src/fallback.rs looks for it by this name, and renews it.
Source: "{tmp}\nadavoria-yt-dlp.exe"; DestDir: "{app}"; Flags: external ignoreversion skipifsourcedoesntexist

[UninstallDelete]
; One that was carried over from another folder is not in the uninstaller's list.
Type: files; Name: "{app}\nadavoria-yt-dlp.exe"

[Icons]
; This is what Windows search finds.
Name: "{userprograms}\{#Name}"; Filename: "{app}\nadavoria.exe"; Comment: "Music player for YouTube Music"
Name: "{#Desktop}\{#Name}"; Filename: "{app}\nadavoria.exe"; Tasks: desktopicon

; The test build never starts the app: it would be taken for the user's own.
#ifndef Test
[Run]
Filename: "{app}\nadavoria.exe"; Description: "Start Nadavoria"; Flags: nowait postinstall skipifsilent
#endif

[Code]
var
  // Where the app is installed now, and its uninstaller; empty the first time.
  Previous, Uninstaller: String;
  Download: TDownloadWizardPage;

function Known(Value: String): String;
begin
  if not RegQueryStringValue(HKCU, ExpandConstant('Software\Microsoft\Windows\CurrentVersion\Uninstall\{#SetupSetting("AppId")}_is1'),
    Value, Result) then
    Result := '';
end;

procedure InitializeWizard;
begin
  Previous := Known('InstallLocation');
  Uninstaller := RemoveQuotes(Known('UninstallString'));
  Download := CreateDownloadPage('Downloading yt-dlp', 'It finds songs that YouTube''s player refuses.', nil);
end;

// The newest yt-dlp, unless the user has their own. Nadavoria works without, so a failure does not stop the setup.
function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if FileSearch('yt-dlp.exe', GetEnv('PATH')) <> '' then
    exit;
  Download.Clear;
  Download.Add(ExpandConstant('{#YtDlp}'), 'nadavoria-yt-dlp.exe', '');
  Download.Show;
  try
    Download.Download;
  except
    Log('No yt-dlp: ' + GetExceptionMessage);
    if not Download.AbortedByUser then
      SuppressibleMsgBox('yt-dlp could not be downloaded. Nadavoria works without it, but a few songs may not play.'
        + ' It will try again by itself.', mbInformation, MB_OK, IDOK);
  finally
    Download.Hide;
  end;
end;

// By short names, for a folder can be given by either; one that is not there yet has only its own.
function Within(Folder, Parent: String): Boolean;
var
  Last: String;
begin
  Folder := ExpandFileName(Folder);
  Parent := GetShortName(ExpandConstant(Parent));
  repeat
    Result := CompareText(GetShortName(Folder), Parent) = 0;
    Last := Folder;
    Folder := ExtractFileDir(Folder);
  until Result or (Folder = Last);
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
var
  Folder, Why: String;
begin
  Folder := RemoveBackslashUnlessRoot(WizardDirValue);
  if Page <> wpSelectDir then
    Why := ''
  // An administrator's setup could write there, but the app could not.
  else if Within(Folder, '{commonpf32}') or Within(Folder, '{commonpf64}') then
    Why := 'Program Files needs an administrator, and updates from inside the app would fail there.'
  else if not CanWrite(Folder) then
    Why := 'Nadavoria cannot write to this folder.';
  Result := Why = '';
  if not Result then
    SuppressibleMsgBox(Why + ' Choose a folder of your own, such as D:\Nadavoria.', mbError, MB_OK, IDOK);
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

// Setup writes the shortcut anew only if it is asked for one.
procedure RemoveShortcut(Target: String);
var
  Shortcut: String;
  Shell, Link: Variant;
begin
  Shortcut := ExpandConstant('{#Desktop}\{#Name}.lnk');
  if not FileExists(Shortcut) then
    exit;
  try
    Shell := CreateOleObject('WScript.Shell');
    Link := Shell.CreateShortcut(Shortcut);
    if CompareText(Link.TargetPath, Target) = 0 then
      DeleteFile(Shortcut);
  except
    Log('The shortcut could not be read: ' + GetExceptionMessage);
  end;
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
  // By the name that Windows knows: the folder may hold another program's, too.
  if (CompareText(ExtractFileDir(Uninstaller), Old) = 0) and WildcardMatch(Lowercase(ExtractFileName(Uninstaller)), 'unins*.exe') then
  begin
    DeleteFile(Uninstaller);
    DeleteFile(ChangeFileExt(Uninstaller, '.dat'));
  end;
  Old := AddBackslash(Old);
  RemoveShortcut(Old + 'nadavoria.exe');
  DeleteFile(Old + 'nadavoria.exe');
  DeleteFile(Old + 'nadavoria.old.exe');
  DeleteFile(Old + 'LICENSE');
  DeleteFile(Old + 'THIRD-PARTY-NOTICES.txt');
  // Kept if none could be downloaded this time.
  CopyFile(Old + 'nadavoria-yt-dlp.exe', ExpandConstant('{app}\nadavoria-yt-dlp.exe'), True);
  DeleteFile(Old + 'nadavoria-yt-dlp.exe');
  RemoveDir(RemoveBackslashUnlessRoot(Old));
end;
