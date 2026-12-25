; The installer. scripts/release.ps1 builds it: ISCC /DVersion=<version> /DExe=<path> installer\nadavoria.iss
[Setup]
; Windows knows the installed app by this. Never change it, or an update installs beside the old one.
AppId={{6E0B7C53-3F0B-4C8E-9C1C-6C1B8B0C6B1A}
AppName=Nadavoria
AppVersion={#Version}
VersionInfoVersion={#Version}
AppPublisher=stakova
AppPublisherURL=https://github.com/stakova/nadavoria
; For this user only, so nobody is asked for an administrator. The same folder as scripts/install.ps1.
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\Nadavoria
DisableDirPage=yes
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
MinVersion=10.0
; The app holds this while it runs. It lives on in the tray, so people are asked to quit it there.
AppMutex=Local\Nadavoria
CloseApplications=no
SetupIconFile=..\assets\logo\icons\icon.ico
UninstallDisplayIcon={app}\nadavoria.exe
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
OutputDir=..\target\dist
OutputBaseFilename=nadavoria-setup

[Tasks]
Name: desktopicon; Description: "Create a &desktop shortcut"; Flags: unchecked

[Files]
Source: "..\{#Exe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
; This is what Windows search finds.
Name: "{userprograms}\Nadavoria"; Filename: "{app}\nadavoria.exe"; Comment: "Music player for YouTube Music"
Name: "{userdesktop}\Nadavoria"; Filename: "{app}\nadavoria.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\nadavoria.exe"; Description: "Start Nadavoria"; Flags: nowait postinstall skipifsilent
