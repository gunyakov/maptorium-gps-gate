; The gate's Windows installer, built by packaging/build-windows.sh with
; Inno Setup 6. It gets: Version, Source (the folder with the exe and its
; papers), OutputName, OutputDir. Settings stay in
; %APPDATA%\maptorium-gps-gate when it is uninstalled.

#define Exe "maptorium-gps-gate.exe"

[Setup]
AppId={{3B8E2F61-7C4D-4A9E-B1F0-5D2C8A6E9473}
AppName=Maptorium GPS Gate
AppVersion={#Version}
AppVerName=Maptorium GPS Gate {#Version}
AppPublisher=Gunyakov
AppPublisherURL=https://github.com/gunyakov/maptorium-gps-gate
AppSupportURL=https://github.com/gunyakov/maptorium-gps-gate/issues
AppUpdatesURL=https://github.com/gunyakov/maptorium-gps-gate/releases
DefaultDirName={autopf}\Maptorium GPS Gate
DisableProgramGroupPage=yes
; For this user without asking for administrator rights, or for all users.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
; The gate runs in the tray: close it before files are replaced or removed.
CloseApplications=force
RestartApplications=no
SetupIconFile=..\..\assets\maptorium-gps-gate.ico
UninstallDisplayIcon={app}\{#Exe}
UninstallDisplayName=Maptorium GPS Gate
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
OutputDir={#OutputDir}
OutputBaseFilename={#OutputName}

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "uk"; MessagesFile: "compiler:Languages\Ukrainian.isl"

[Tasks]
Name: "autostart"; Description: "Start with Windows"
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#Source}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{autoprograms}\Maptorium GPS Gate"; Filename: "{app}\{#Exe}"
Name: "{autodesktop}\Maptorium GPS Gate"; Filename: "{app}\{#Exe}"; Tasks: desktopicon

[Registry]
; The same value the gate's settings page turns on and off (src/autostart.rs).
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Maptorium GPS Gate"; ValueData: """{app}\{#Exe}"""; Tasks: autostart

[Run]
Filename: "{app}\{#Exe}"; Description: "{cm:LaunchProgram,Maptorium GPS Gate}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
; The tray process holds the exe open; stop it so the folder can go.
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM {#Exe}"; Flags: runhidden; RunOnceId: "StopGate"
; Autostart may have been turned on from the settings page, not by this installer.
Filename: "{sys}\reg.exe"; Parameters: "delete ""HKCU\Software\Microsoft\Windows\CurrentVersion\Run"" /v ""Maptorium GPS Gate"" /f"; Flags: runhidden; RunOnceId: "DropAutostart"
