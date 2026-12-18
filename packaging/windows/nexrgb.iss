; Windows installer (Inno Setup 6). Called by instalador.ps1, which defines Versao and Origem.
#ifndef Versao
  #error Use packaging\windows\instalador.ps1
#endif

[Setup]
AppId={{6E0A2C3B-57C4-4B0E-9C1B-9C3F2D7A41E8}
AppName=NexRGB
AppVersion={#Versao}
VersionInfoVersion={#Versao}
DefaultDirName={autopf}\NexRGB
DisableProgramGroupPage=yes
; Installs for the current user only, without asking for administrator rights.
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
OutputDir=..\..\dist
OutputBaseFilename=NexRGB-{#Versao}-windows-x64
SetupIconFile=..\nexrgb.ico
UninstallDisplayIcon={app}\nexrgb.ico
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
RestartApplications=no
ShowLanguageDialog=auto

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "ptbr"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"

[CustomMessages]
en.OpenPawnIO=Open the PawnIO page (only for RAM and some motherboards)
ptbr.OpenPawnIO=Abrir a página do PawnIO (só para memórias RAM e algumas placas-mãe)
es.OpenPawnIO=Abrir la página de PawnIO (solo para memorias RAM y algunas placas base)

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[InstallDelete]
; When updating, do not mix files from two OpenRGB versions.
Type: filesandordirs; Name: "{app}\OpenRGB"

[Files]
Source: "{#Origem}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\NexRGB"; Filename: "{app}\NexRGB.exe"; IconFilename: "{app}\nexrgb.ico"
Name: "{autodesktop}\NexRGB"; Filename: "{app}\NexRGB.exe"; IconFilename: "{app}\nexrgb.ico"; Tasks: desktopicon

[Registry]
; Autostart is turned on by NexRGB itself; this only makes sure the entry is removed on uninstall.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "NexRGB"; Flags: dontcreatekey uninsdeletevalue

[Run]
Filename: "{app}\NexRGB.exe"; Description: "{cm:LaunchProgram,NexRGB}"; Flags: nowait postinstall skipifsilent
Filename: "https://pawnio.eu"; Description: "{cm:OpenPawnIO}"; Flags: shellexec nowait postinstall skipifsilent unchecked
