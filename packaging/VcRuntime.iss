// Inspect the real x64 DLL even if the registration is stale.
function RuntimeReady: Boolean;
var
  MS, LS: Cardinal;
  OldRedirection: Boolean;
begin
  OldRedirection := EnableFsRedirection(False);
  try
    Result := GetVersionNumbers(ExpandConstant('{sys}\vcruntime140.dll'), MS, LS);
  finally
    EnableFsRedirection(OldRedirection);
  end;
  if Result then Result := MS >= (14 * 65536 + {#VCMinor});
end;

function RuntimeAction: String;
var
  Installed, Minor, Build: Cardinal;
  Key: String;
begin
  Result := '/install';
  Key := 'SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64';
  if RegQueryDWordValue(HKLM64, Key, 'Installed', Installed) and (Installed = 1) and
     RegQueryDWordValue(HKLM64, Key, 'Minor', Minor) and
     RegQueryDWordValue(HKLM64, Key, 'Bld', Build) and
     (Minor = {#BundleMinor}) and (Build = {#BundleBuild}) then
    Result := '/repair';
end;

function RuntimeResult(Code: Integer; Ready: Boolean; var NeedsRestart: Boolean): String;
begin
  Result := '';
  if (Code = 3010) or (Code = 1641) then
  begin
    NeedsRestart := True;
    Result := 'Для завершения установки Microsoft Visual C++ x64 перезагрузите компьютер и снова запустите установщик Gudini.';
  end
  else if not Ready then
    Result := 'Не удалось подготовить Microsoft Visual C++ x64 (код ' + IntToStr(Code) +
      '). Установите или восстановите пакет с https://aka.ms/vc14/vc_redist.x64.exe и повторите установку Gudini.';
end;

function EnsureVcRuntime(var NeedsRestart: Boolean): String;
var
  PackagePath, Args: String;
  Code: Integer;
begin
  Result := '';
  if RuntimeReady then
  begin
    Log('VC++ x64: runtime already available');
    exit;
  end;
  WizardForm.PreparingLabel.Caption := 'Устанавливаем Microsoft Visual C++ x64…';
  PackagePath := ExpandConstant('{tmp}\VC_redist.x64.exe');
  try
    if not FileExists(PackagePath) then ExtractTemporaryFile('VC_redist.x64.exe');
    if CompareText(GetSHA256OfFile(PackagePath), '{#VCHash}') <> 0 then
    begin
      Result := 'Повреждён пакет Microsoft Visual C++. Скачайте установщик Gudini заново.';
      exit;
    end;
    Args := RuntimeAction + ' /quiet /norestart';
    Log('VC++ x64: ' + Args);
    if not Exec(PackagePath, Args, ExpandConstant('{tmp}'), SW_HIDE, ewWaitUntilTerminated, Code) then
    begin
      Result := 'Не удалось запустить Microsoft Visual C++ x64: ' + SysErrorMessage(Code);
      exit;
    end;
    Log('VC++ x64: exit code ' + IntToStr(Code));
    Result := RuntimeResult(Code, RuntimeReady, NeedsRestart);
  except
    Result := 'Ошибка установки Microsoft Visual C++ x64: ' + GetExceptionMessage;
  end;
end;
