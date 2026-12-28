# GudiniVPN v2 (ветка `v2-rust`)

Ультралегковесный мультипротокольный VPN-клиент для Windows x64 на **Rust + Tauri v2 + Svelte 5 (Runes) + Tailwind CSS v4**, полностью заменяющий старую C#/.NET Framework 4.8 кодовую базу (перенесена в `legacy/` как референс) с сохранением **100% обратной совместимости** данных пользователей v1.8.3.

## Архитектура

Проект организован как чистый Cargo Workspace:

- **`crates/gudini-core`** — асинхронное ядро (`tokio`, `serde`, `serde_yaml_ng`, `reqwest`):
  - чтение/запись `settings.json`, `subscriptions.bin` (фоллбэк `profile.bin`), `.gudini` бэкапов через Windows DPAPI, `traffic.json`, `flags.bin` (включая извлечение доминирующего цвета флага), `FavoriteKey`, `x-hwid` и `.NET DateTime.Ticks`;
  - модульный парсер URI/подписок и генератор конфигов для `sing-box`, `xray` (`xhttp`/`splithttp`) и `mihomo` (`wg`/`awg`) с подачей строго через `stdin`;
  - WinAPI Job Object (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`), кольцевой буфер логов с маскированием секретов, батч-пинг по `/generate_204`, crash-safe `SystemProxyGuard` (`proxy_guard.json`), диагностика и кнопка «Починить сеть».
- **`crates/gudini-service`** — компактная Windows-служба `GudiniVpnService` (`--install`, `--uninstall`, `--console`) для поднятия TUN без постоянного UAC:
  - защищённый Named Pipe `\\.\pipe\GudiniVpnService` с SDDL, `first_pipe_instance(true)`, проверкой PID клиента и лимитом фрейма 2 МБ;
  - анти-LPE: ядра резолвятся строго из `<service_exe_dir>\core` с обязательной проверкой SHA-256 перед каждым запуском.
- **`crates/gudini-app`** — оболочка Tauri v2 с выходным бинарником **`Gudini.exe`** (полная совместимость с ярлыками, правилами брандмауэра и автозагрузкой v1.8.3) и иконкой `Gudini.ico`.
- **`ui/`** — интерфейс «Swiss Kinetic + Living Accent» на Svelte 5 (Runes) + Tailwind CSS v4:
  - локальные `.woff2` шрифты (`@fontsource/unbounded` и `@fontsource/jetbrains-mono`), 100% offline-first;
  - 3 режима OKLCH-акцента (`lavender`/пресеты, `dynamic:flag`, `dynamic:telemetry`), Compact ↔ Pro морфинг окна, нативный SVG-спарклайн и кинетический одометр.

## Ключевые преимущества

- **Zero-RAM в фоне (Destroy-on-Close):** при закрытии окна в трей WebView2 уничтожается полностью, в памяти остаётся только фоновый Rust-процесс (~3–5 МБ) и системный трей.
- **Zero-orphan процессы:** все дочерние ядра (`sing-box.exe`, `xray.exe`, `mihomo.exe`) привязаны к единому Windows Job Object.
- **TUN без UAC:** служба `GudiniVpnService` устанавливается один раз при инсталляции (а в Portable-режиме доступно переключение на `System Proxy` или установка службы в 1 клик).
- **Бесшовный апгрейд с v1.8.3:** в `packaging/Gudini.iss` сохранён оригинальный `AppId`, данные в `%LOCALAPPDATA%\LumaVPN` не затрагиваются, устаревшие файлы v1 (`YamlDotNet.dll`, шрифты `Manrope`) очищаются автоматически.

## Быстрая сборка

Требуются Rust (stable), Node.js 20+ и для упаковки — Inno Setup (`ISCC.exe`).

```powershell
# 1. Проверка и сборка фронтенда
npm --prefix ui ci; npm --prefix ui run check; npm --prefix ui run build

# 2. Сборка всего Rust workspace (выход: target\release\Gudini.exe и gudini-service.exe)
cargo build --release --workspace
```

Для создания Portable ZIP, архива ядер, двух установщиков и `SHA256SUMS.txt`:

```powershell
./release.ps1 -Version 2.0.2
```

## Установка в Windows 10 и 11 x64

Для установки службы нужны права администратора. На новом компьютере или без доступа к серверам Microsoft используйте **setup-offline.exe**. Он содержит Visual C++ x64 и полный пакет Microsoft Edge WebView2. Файл **setup.exe** содержит Visual C++ x64 и небольшой загрузчик WebView2. Если WebView2 уже установлен и подходит, загрузчик не запускается.

Portable запускается без установки системных компонентов. При отсутствии WebView2 используйте полный установщик. Перед обновлением завершите Gudini через меню в трее. Если Windows запросит перезагрузку после установки компонентов, перезагрузите компьютер и запустите установщик повторно.

Для проверки на отдельной чистой виртуальной машине скопируйте папку релиза и `packaging/Test-Installation.ps1`. Запустите скрипт от администратора с параметром `-Folder` и путём к папке релиза. Для проверки автономности отключите сеть в виртуальной машине. Скрипт проверяет контрольные суммы установщиков, устанавливает полную сборку, проверяет службу и окно WebView2, повторяет установку обычным пакетом и останавливает службу. Он оставляет приложение в тестовой системе. Перед следующим тестом восстановите снимок виртуальной машины.

## Ядра (`core/` и `core/manifest.json`)

В git бинарники ядер не хранятся. Перед упаковкой или запуском положите в `core/` проверенные файлы:

- `sing-box.exe`
- `xray.exe`
- `mihomo.exe`
- `libcronet.dll`

`release.ps1` проверяет SHA-256 всех четырёх компонентов по `packaging/core-manifest.json`. Для сборки установщиков нужен интернет. Скрипт загружает пакеты Microsoft, проверяет их SHA-256 и цифровые подписи. При обновлении пакетов замените ссылки и контрольные суммы в скрипте. В CI загрузка и проверка ядер выполняются до запуска тестов.

## Безопасность и приватность

- Приватные ключи, UUID, пароли и HWID маскируются в логах и кастомных `Debug`-реализациях.
- Перед коммитом проверяйте `git status --short`: не добавляйте в репозиторий `Data/`, `settings.json`, `subscriptions.bin`, `.gudini`, журналы и бинарники ядер.
- Подробная спецификация обратной совместимости хранится в [docs/MIGRATION_SPEC.md](docs/MIGRATION_SPEC.md).
