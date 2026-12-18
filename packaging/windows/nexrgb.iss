; Instalador do Windows (Inno Setup 6). Chamado por instalador.ps1, que define Versao e Origem.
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
; Instala só para a pessoa, sem pedir administrador.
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

[Languages]
Name: "ptbr"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[InstallDelete]
; Ao atualizar, não mistura arquivos de duas versões do OpenRGB.
Type: filesandordirs; Name: "{app}\OpenRGB"

[Files]
Source: "{#Origem}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\NexRGB"; Filename: "{app}\NexRGB.exe"; IconFilename: "{app}\nexrgb.ico"
Name: "{autodesktop}\NexRGB"; Filename: "{app}\NexRGB.exe"; IconFilename: "{app}\nexrgb.ico"; Tasks: desktopicon

[Registry]
; O início automático é ligado pelo próprio NexRGB; aqui só garante que ele saia junto na desinstalação.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "NexRGB"; Flags: dontcreatekey uninsdeletevalue

[Run]
Filename: "{app}\NexRGB.exe"; Description: "{cm:LaunchProgram,NexRGB}"; Flags: nowait postinstall skipifsilent
Filename: "https://pawnio.eu"; Description: "Abrir a página do PawnIO (só para memórias RAM e algumas placas-mãe)"; Flags: shellexec nowait postinstall skipifsilent unchecked
