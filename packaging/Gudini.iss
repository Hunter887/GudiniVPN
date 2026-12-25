#ifndef MyAppVersion
#define MyAppVersion "2.0.0"
#endif

[Setup]
AppId={{AA053228-37C3-42BF-8B1A-F265A8DF2F67}
AppName=Gudini
AppVersion={#MyAppVersion}
AppPublisher=Gudini
VersionInfoVersion={#MyAppVersion}
VersionInfoTextVersion={#MyAppVersion}
VersionInfoProductName=Gudini
VersionInfoDescription=Установка Gudini {#MyAppVersion} для Windows x64
DefaultDirName={localappdata}\Programs\Gudini
UsePreviousAppDir=yes
DefaultGroupName=Gudini
DisableProgramGroupPage=yes
DisableDirPage=no
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
WizardStyle=modern
SetupIconFile=..\Gudini.ico
UninstallDisplayIcon={app}\Gudini.exe
OutputDir=..\release\Gudini-{#MyAppVersion}-Windows-x64
OutputBaseFilename=setup
Compression=lzma2/normal
SolidCompression=yes
CloseApplications=yes
CloseApplicationsFilter=Gudini.exe,gudini-service.exe,sing-box.exe,xray.exe,mihomo.exe
RestartApplications=no
SetupLogging=no
ChangesAssociations=no

[Languages]
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"

[Tasks]
Name: "desktopicon"; Description: "Создать ярлык на рабочем столе"; Flags: unchecked

[InstallDelete]
Type: files; Name: "{app}\YamlDotNet.dll"
Type: files; Name: "{app}\README.txt"
Type: files; Name: "{app}\core\fonts\Manrope-*.ttf"
Type: files; Name: "{app}\core\LICENSE-Manrope.txt"

[Files]
Source: "payload\Gudini.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "payload\gudini-service.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\flags.bin"; DestDir: "{app}"; Flags: ignoreversion
Source: "payload\core\*"; DestDir: "{app}\core"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{userprograms}\Gudini"; Filename: "{app}\Gudini.exe"; WorkingDir: "{app}"
Name: "{userdesktop}\Gudini"; Filename: "{app}\Gudini.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\gudini-service.exe"; Parameters: "--install"; Flags: runhidden waituntilterminated; StatusMsg: "Регистрация службы туннелирования Gudini..."
Filename: "{app}\Gudini.exe"; Description: "Запустить Gudini"; Flags: postinstall nowait skipifsilent unchecked

[UninstallRun]
Filename: "{app}\gudini-service.exe"; Parameters: "--uninstall"; RunOnceId: "UninstallGudiniService"; Flags: runhidden waituntilterminated

[Code]
procedure StopProcess(ImageName: String);
var
  ResultCode: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/IM ' + ImageName + ' /F', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  ResultCode: Integer;
  ServiceExe: String;
begin
  Exec(ExpandConstant('{sys}\sc.exe'), 'stop GudiniVpnService', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  ServiceExe := ExpandConstant('{app}\gudini-service.exe');
  if FileExists(ServiceExe) then
    Exec(ServiceExe, '--uninstall', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  StopProcess('Gudini.exe');
  StopProcess('gudini-service.exe');
  StopProcess('sing-box.exe');
  StopProcess('xray.exe');
  StopProcess('mihomo.exe');
  Sleep(500);
  Result := '';
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Value: String;
  ProxyServer: String;
begin
  if Step = usUninstall then
  begin
    if RegQueryStringValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'Gudini', Value) then
      if CompareText(Value, '"' + ExpandConstant('{app}\Gudini.exe') + '" --startup') = 0 then
        RegDeleteValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'Gudini');

    if RegQueryStringValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Internet Settings', 'ProxyServer', ProxyServer) then
      if Pos('127.0.0.1:7897', ProxyServer) > 0 then
        RegWriteDWordValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Internet Settings', 'ProxyEnable', 0);
  end;
end;
