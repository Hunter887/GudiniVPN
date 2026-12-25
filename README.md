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

Для создания Portable ZIP, установщика `setup.exe` и `SHA256SUMS.txt`:

```powershell
./release.ps1 -Version 2.0.0
```

## Ядра (`core/` и `core/manifest.json`)

В git бинарники ядер не хранятся. Перед упаковкой или запуском положите в `core/` проверенные файлы:

- `sing-box.exe`
- `xray.exe`
- `mihomo.exe`
- `libcronet.dll` (опционально)

При запуске `./release.ps1`:
- если `core/manifest.json` уже существует — скрипт проверит SHA-256 каждого перечисленного файла;
- если его нет — скрипт сгенерирует `core/manifest.json` в формате `Vec<CoreManifestEntry>` (`kind`, `version`, `sha256`, `download_url`).

В CI (`.github/workflows/release-v2.yml`) ядра скачиваются автоматически с проверкой SHA-256 (перед боевым релизом зафиксируйте эталонные хеши в `env` workflow и при необходимости задайте переменные репозитория `LIBCRONET_URL` / `LIBCRONET_SHA256`).

## Безопасность и приватность

- Приватные ключи, UUID, пароли и HWID маскируются в логах и кастомных `Debug`-реализациях.
- Перед коммитом проверяйте `git status --short`: не добавляйте в репозиторий `Data/`, `settings.json`, `subscriptions.bin`, `.gudini`, журналы и бинарники ядер.
- Подробная спецификация обратной совместимости хранится в [docs/MIGRATION_SPEC.md](docs/MIGRATION_SPEC.md).
