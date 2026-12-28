function HasWebView(Root: Integer; Base: String): Boolean;
var
  Version, FilePath: String;
  MS, LS: Cardinal;
  I: Integer;
begin
  Result := False;
  if not RegQueryStringValue(Root,
    'SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}', 'pv', Version) then exit;
  if (Version = '') or (Version = '0.0.0.0') then exit;
  for I := 1 to Length(Version) do
    if Pos(Version[I], '0123456789.') = 0 then exit;
  FilePath := Base + '\Microsoft\EdgeWebView\Application\' + Version + '\msedgewebview2.exe';
  if GetVersionNumbers(FilePath, MS, LS) then
    Result := (MS shr 16) >= 111;
end;

function WebViewReady: Boolean;
begin
  Result := HasWebView(HKLM32, ExpandConstant('{pf32}')) or
            HasWebView(HKCU, ExpandConstant('{localappdata}'));
end;

function EnsureWebView(var NeedsRestart: Boolean): String;
var
  PackagePath: String;
  Code: Integer;
begin
  Result := '';
  if WebViewReady then
  begin
    Log('WebView2: runtime already available');
    exit;
  end;
  WizardForm.PreparingLabel.Caption := 'Устанавливаем Microsoft Edge WebView2 для интерфейса Gudini…';
  PackagePath := ExpandConstant('{tmp}\{#WebFile}');
  try
    if not FileExists(PackagePath) then ExtractTemporaryFile('{#WebFile}');
    if CompareText(GetSHA256OfFile(PackagePath), '{#WebHash}') <> 0 then
    begin
      Result := 'Повреждён пакет WebView2. Скачайте установщик Gudini заново.';
      exit;
    end;
    if not Exec(PackagePath, '/silent /install', ExpandConstant('{tmp}'), SW_HIDE, ewWaitUntilTerminated, Code) then
    begin
      Result := 'Не удалось запустить установщик WebView2: ' + SysErrorMessage(Code);
      exit;
    end;
    Log('WebView2: exit code ' + IntToStr(Code));
    if (Code = 3010) or (Code = 1641) then
    begin
      NeedsRestart := True;
      Result := 'Перезагрузите компьютер после установки WebView2 и повторите установку Gudini.';
    end
    else if not WebViewReady then
      Result := 'WebView2 недоступен (код ' + IntToStr(Code) +
        '). Запустите setup-offline.exe или восстановите Microsoft Edge WebView2 Runtime в настройках Windows.';
  except
    Result := 'Ошибка установки Microsoft Edge WebView2: ' + GetExceptionMessage;
  end;
end;
