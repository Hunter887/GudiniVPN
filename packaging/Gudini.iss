#ifndef MyAppVersion
#define MyAppVersion "2.0.2"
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
DefaultDirName={autopf}\Gudini
UsePreviousAppDir=no
DefaultGroupName=Gudini
DisableProgramGroupPage=yes
DisableDirPage=yes
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
WizardStyle=modern
SetupIconFile=..\Gudini.ico
UninstallDisplayIcon={app}\Gudini.exe
OutputDir=..\release\Gudini-{#MyAppVersion}-Windows-x64
OutputBaseFilename={#SetupName}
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
Source: "payload\VC_redist.x64.exe"; Flags: dontcopy noencryption nocompression
Source: "payload\{#WebFile}"; Flags: dontcopy noencryption nocompression
Source: "payload\Gudini.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "payload\gudini-service.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\flags.bin"; DestDir: "{app}"; Flags: ignoreversion
Source: "payload\core\*"; DestDir: "{app}\core"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{userprograms}\Gudini"; Filename: "{app}\Gudini.exe"; WorkingDir: "{app}"
Name: "{userdesktop}\Gudini"; Filename: "{app}\Gudini.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\Gudini.exe"; Description: "Запустить Gudini"; Flags: postinstall nowait skipifsilent unchecked

[UninstallRun]
Filename: "{app}\gudini-service.exe"; Parameters: "--uninstall"; RunOnceId: "UninstallGudiniService"; Flags: runhidden waituntilterminated

[Code]
#include "VcRuntime.iss"
#include "WebViewRuntime.iss"

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  ResultCode: Integer;
begin
  Result := '';
  if CompareText(ExpandConstant('{app}'), ExpandConstant('{autopf}\Gudini')) <> 0 then
  begin
    Result := 'Установите Gudini в защищённую папку Program Files.';
    exit;
  end;
  Result := EnsureVcRuntime(NeedsRestart);
  if Result <> '' then exit;
  Result := EnsureWebView(NeedsRestart);
  if Result <> '' then exit;
  Exec(ExpandConstant('{sys}\sc.exe'), 'stop GudiniVpnService', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
end;

procedure CurStepChanged(Step: TSetupStep);
var
  Code: Integer;
begin
  if Step = ssPostInstall then
    if not Exec(ExpandConstant('{app}\gudini-service.exe'), '--install', ExpandConstant('{app}'), SW_HIDE, ewWaitUntilTerminated, Code) or (Code <> 0) then
      MsgBox('Не удалось запустить службу Gudini. Для режима TUN потребуется запуск от администратора.', mbError, MB_OK);
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Value: String;
begin
  if Step = usUninstall then
  begin
    if RegQueryStringValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'Gudini', Value) then
      if CompareText(Value, '"' + ExpandConstant('{app}\Gudini.exe') + '" --startup') = 0 then
        RegDeleteValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'Gudini');
  end;
end;
