# Gudini 1.8.3 для Windows x64

Мультипротокольный VPN-клиент для Windows. Инструкции по подключению и режимам работы собраны в [README.txt](README.txt).

## Сборка

В Windows с установленным .NET Framework 4.8 откройте PowerShell в корне проекта.
До сборки положите в core архив mihomo-windows-amd64-compatible-v1.19.35.zip из [Mihomo](https://github.com/MetaCubeX/mihomo/releases/tag/v1.19.35) под именем mihomo.zip и библиотеку lib/net47/YamlDotNet.dll из [NuGet](https://www.nuget.org/packages/YamlDotNet/16.3.0). Скрипт проверяет SHA-256 обоих файлов.

```powershell
./build-update.ps1 -Portable -OutputFile ./Gudini.exe
```

Для подключения и тестов нужны три файла из каталога `core` проверенной сборки Gudini 1.8.3. Скопируйте их в локальный каталог `core` рядом с лицензиями. Сверьте SHA-256 командой `Get-FileHash`.

| Файл | SHA-256 |
| --- | --- |
| sing-box.exe | `3B05BED4DCBFCAF2CEA3DE786486D8BCC0354582B104A31DB67C3A7C27FF9B2C` |
| xray.exe | `1CA7A2CF61BA2C5D20B21A80D405B57933939751081CB289F07BD8DDF7CC3185` |
| libcronet.dll | `605AF9EFEB8DAEAB3926F6C3F34E0F075EDF31645E2952BE2E2A5DCA13A97FC2` |

Для создания Portable ZIP и установщика запустите `./release.ps1`. Для этого требуется компилятор Inno Setup с командой `ISCC.exe` в PATH.

## Личные данные

Добавляйте ключи и ссылки через раздел «Подписки». Файл [config.example.json](config.example.json) показывает часть параметров локального `settings.json`. Приложение не загружает этот пример автоматически. Не вписывайте в него личные данные.

В публичное дерево включены только перечисленные в [.gitignore](.gitignore) исходники, ресурсы и документация. При добавлении новых файлов проверьте содержимое и дополните список. Перед публикацией проверьте `git status --short` и `git diff --cached`. Не публикуйте рабочую папку целиком, каталоги Data, журналы, резервные копии или снимки экрана с данными подключения.
