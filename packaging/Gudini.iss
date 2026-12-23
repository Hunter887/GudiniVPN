[Setup]
AppId={{AA053228-37C3-42BF-8B1A-F265A8DF2F67}
AppName=Gudini
AppVersion=1.8.3
AppPublisher=Gudini
VersionInfoVersion=1.8.3
VersionInfoTextVersion=1.8.3
VersionInfoProductName=Gudini
VersionInfoDescription=Установка Gudini 1.8.3 для Windows x64
DefaultDirName={localappdata}\Programs\Gudini
DefaultGroupName=Gudini
DisableProgramGroupPage=yes
DisableDirPage=no
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
WizardStyle=modern
SetupIconFile=..\Gudini.ico
UninstallDisplayIcon={app}\Gudini.exe
OutputDir=..\release\Gudini-1.8.3-Windows-x64
OutputBaseFilename=setup
Compression=lzma2/normal
SolidCompression=yes
CloseApplications=no
RestartApplications=no
SetupLogging=no
ChangesAssociations=no

[Languages]
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"

[Tasks]
Name: "desktopicon"; Description: "Создать ярлык на рабочем столе"; Flags: unchecked

[Files]
Source: "payload\Gudini.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\core\sing-box.exe"; DestDir: "{app}\core"; Flags: ignoreversion
Source: "..\core\xray.exe"; DestDir: "{app}\core"; Flags: ignoreversion
Source: "..\core\libcronet.dll"; DestDir: "{app}\core"; Flags: ignoreversion
Source: "..\core\LICENSE*"; DestDir: "{app}\core"; Flags: ignoreversion
Source: "..\core\fonts\Manrope-*.ttf"; DestDir: "{app}\core\fonts"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Gudini"; Filename: "{app}\Gudini.exe"; WorkingDir: "{app}"
Name: "{userdesktop}\Gudini"; Filename: "{app}\Gudini.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\Gudini.exe"; Description: "Запустить Gudini"; Flags: postinstall nowait skipifsilent unchecked

[Code]
procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Value: String;
begin
  if Step = usUninstall then
    if RegQueryStringValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'Gudini', Value) then
      if CompareText(Value, '"' + ExpandConstant('{app}\Gudini.exe') + '" --startup') = 0 then
        RegDeleteValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'Gudini');
end;
