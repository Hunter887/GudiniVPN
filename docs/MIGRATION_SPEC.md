# GudiniVPN v2 — Спецификация миграции с C# 1.8.3 на Rust + Tauri v2

Документ фиксирует точный реверс-инжиниринг эталонной кодовой базы GudiniVPN 1.8.3 (WPF / .NET Framework 4.8, перенесена в `legacy/`) и архитектурные решения версии **2.0.0** для сохранения 100% обратной совместимости данных при обновлении пользователей.

---

## 1. Хранение данных, `settings.json`, профили и `flags.bin`

### 1.1 Каталог данных (`dataFolder`)
- **Installed:** `%LOCALAPPDATA%\LumaVPN` (историческое имя из v1.6/v1.7, `legacy/App.cs`)
- **Portable:** `<директория_exe>\Data`

### 1.2 Схема `settings.json` (`legacy/Settings.cs`, `legacy/Network.cs`, `legacy/Rules.cs`)
JSON-объект с сохранением точного регистра полей (`PascalCase` на верхнем уровне и в `Network`, `camelCase` внутри `Routing` и `Rules`):

- **Верхний уровень (`Preferences`):**
  - `Quiet` (`bool`, `false`)
  - `AutoConnect` (`bool`, `false`)
  - `AutoSubscriptions` (`bool`, `false`)
  - `Hotkeys` (`bool`, `false`)
  - `Light` (`bool`, `false`)
  - `Glass` (`bool`, `false`)
  - `Black` (`bool`, `false`)
  - `Cards` (`bool`, `false`)
  - `Animate` (`bool`, `true`)
  - `Transparency` (`int`, `42`)
  - `PingMethod` (`int`, `1` — `0`=TCP, `1`=VPN reuse, `2`=VPN full)
  - `Accent` (`string`, `"lavender"`)
  - `Photo` (`string`, `""`)
  - `Avatar` (`string`, `""`)
  - `Art` (`bool`, `true`)
  - `Flags` (`bool`, `true`)
  - `Bars` (`bool`, `true`)
  - `Compact` (`bool`, `false`)
  - `LongTimeout` (`bool`, `false`)
  - `ToTray` (`bool`, `true`)
  - `Notify` (`bool`, `true`)
  - `AutoPing` (`bool`, `true`)
  - `PauseHidden` (`bool`, `false`)
  - `RememberOrder` (`bool`, `false`)
  - `Reverse` (`bool`, `false`)
  - `Rules` (`Vec<AppRule> | null` — legacy-поле `[{ "path": string, "block": bool }]`, мигрируется в `Routing.Selected().entries` и обнуляется)

- **`Network` (`NetworkOptions`):**
  - `AutoNetwork` (`bool`, на чистой установке включается в `true`)
  - `Tun` (`bool`, `true`)
  - `Proxy` (`bool`, `false`)
  - `Admin` (`bool`, `true`)
  - `Ai` (`bool`, `false`)
  - `Ru` (`bool`, `false`)
  - `Retry` (`bool`, `false`)
  - `Kill` (`bool`, `false`)
  - `Lan` (`bool`, `false`)
  - `Resolver` (`int`, `0` — `0`=Авто, `1`=Cloudflare, `2`=Google, `3`=Яндекс, `4`=Системный)
  - **Инварианты `Normalize()`:**
    - `AutoNetwork == true` → `Tun = true`, `Proxy = false`, `Lan = false`
    - `Tun` и `Proxy` взаимоисключающие (`Tun == true` → `Proxy = false`)
    - `Tun == false` → `Kill = false`
    - `Kill == true` → `Lan = false`
    - `Resolver` за пределами `0..=4` → `0`

- **`Routing` (`RouteBook`):**
  - `current` (`i32`, `0`; `-1` указывает на `defaults`)
  - `profiles` (`Vec<RouteProfile>`, макс. 16)
  - `defaults` (`RouteProfile`, по умолчанию `name = "Без профиля"`)
  - `RouteProfile`: `name` (`"Основной"`, до 36 символов, без управляющих символов), `custom` (`bool`), `directDefault` (`bool`), `ruVpn` (`bool`, `true`), `entries` (`Vec<RouteRule>`, макс. 256)
  - `RouteRule`: `kind`, `target`, `action`, `title` (опц., до 60 символов), `server` (опц., Base64 SHA-256 `FavoriteKey` длиной 44 символа)

### 1.3 Профили, подписки, резервные копии и статистика
- **`subscriptions.bin`** (фоллбэк на legacy **`profile.bin`**, `legacy/Library.cs`):
  - Шифрование: Windows DPAPI (`CryptProtectData` / `CryptUnprotectData`, `DataProtectionScope.CurrentUser`, `entropy = null`).
  - Содержимое: UTF-8 JSON структуры `Library { items: Vec<Profile>, active: i32 }` (для `profile.bin` также поддерживается одиночный JSON `Profile` или голая строка ссылки).
  - Поля `Profile`:
    - `input`: HTTPS URL, `local://<uuid>` или ссылка/ключ
    - `title`: заголовок из `profile-title` (в т.ч. `base64:...`)
    - `alias`: пользовательское имя
    - `list`: `Vec<String>` (канонические URI узлов)
    - `index`: `i32` (`-1`, если не выбран)
    - `hwid`: `bool` (наследие флага XHTTP HWID)
    - `expires`: `i64` (Unix seconds из `subscription-userinfo`)
    - `nextRefresh`: `i64` (.NET `DateTime.UtcNow.Ticks` — 100-нс интервалы от `0001-01-01T00:00:00Z`, смещение `621_355_968_000_000_000` до Unix epoch)
    - `retryAfter`: `i64` (.NET `DateTime.UtcNow.Ticks`)
    - `favorites`: `Vec<String>` (Base64 `FavoriteKey`)
- **`FavoriteKey(Uri)` (`legacy/ServerCards.cs`):**
  - `Base64(SHA256("[scheme| если scheme != \"vless\"]authority|type|security|sni|host|path|serviceName|fragment"))`
  - По умолчанию `type = "tcp"`, `security = "none"`.
- **HWID подписок (`legacy/Extensions.cs`):**
  - Первые 16 байт (32 hex-символа в нижнем регистре) от `SHA256("LumaVPN/" + domain_lower + "/" + MachineGuid)`.
  - `MachineGuid` читается из `HKLM\SOFTWARE\Microsoft\Cryptography`.
  - Вместе с `x-hwid` отправляются `x-device-os: Windows`, `x-ver-os: <CurrentBuildNumber>`, `x-device-model: Windows PC`, `User-Agent: Gudini/... (Windows)`.
- **Резервная копия `.gudini` (`legacy/Behavior.cs`):**
  - DPAPI (`CurrentUser`, `entropy = b"Gudini backup 1"`) над UTF-8 JSON `{ version: 1, settings, profiles, startup }`.
- **`traffic.json` (`legacy/Misc.cs`):**
  - Словарь `{"YYYY-MM-DD": { "down": i64, "up": i64 }}`.
- **Гео-кэш (`legacy/RuleDialog.cs`):**
  - `<dataFolder>\Geo\{geosite|geoip}-<tag>.srs` (кэш на 7 дней с `https://raw.githubusercontent.com/SagerNet/sing-{geosite|geoip}/rule-set/{tag}.srs`, проверка магических байтов `SRS`, лимит 16 МБ).

### 1.4 Бинарный формат `flags.bin` (`legacy/Profiles.cs`)
Последовательный поток записей до EOF (длины — `i32` Little-Endian):
```text
repeat until EOF:
  meta_len:  i32_le
  meta_utf8: [u8; meta_len]   // формат "CODE|Русское название|Алиас1|..."
  png_len:   i32_le
  png_bytes: [u8; png_len]    // сырой PNG-флаг (flag-icons 7.8.0)
```
Дополнительно встроен словарь из 25 алиасов городов/стран:
`США:US, USA:US, UK:GB, Англия:GB, РФ:RU, ОАЭ:AE, Хельсинки:FI, Амстердам:NL, Франкфурт:DE, Лондон:GB, Варшава:PL, Москва:RU, Токио:JP, Нью-Йорк:US, Стокгольм:SE, Париж:FR, Берлин:DE, Стамбул:TR, Amsterdam:NL, Frankfurt:DE, London:GB, Paris:FR, Tokyo:JP, Helsinki:FI, Warsaw:PL`.

Определение кода страны:
1. Эмодзи Regional Indicator (`U+1F1E6..=U+1F1FF`, пара) → удаляется из отображаемого имени.
2. По сегментам имени, разделённым `· | , / : # ( ) [ ] • – —` или ` - `.
3. По словам (`\p{L}+`): совпадение в словаре `regions` или 2-буквенный код, существующий в `flags.bin`.
4. Иначе `"XX"`.

---

## 2. Поддерживаемые протоколы, парсинг и генерация конфигов ядер

### 2.1 Импорт и URI-схемы (`legacy/Protocols.cs`, `legacy/ImportNodes.cs`)
- **Лимиты и форматы входа:** до 1 МБ, до 500 узлов. Plain-text / Base64 списки ссылок, Clash YAML (`proxies:`), sing-box JSON (`outbounds`/`endpoints`), Xray JSON (`outbounds`), SIP008 (`servers`), WireGuard/AmneziaWG `.conf` (строго 1 `[Peer]`).
- **Поддерживаемые схемы:**
  - `vless://` — UUID, `encryption=none`, `flow=xtls-rprx-vision`, `security=none|tls|reality` (`sni`, `fp`/uTLS, `alpn`, `pbk`, `sid`, `spx`), транспорты: `tcp`/`raw`, `ws`, `grpc`, `httpupgrade`, `http`/`h2`, `xhttp`/`splithttp` (`mode=auto|packet-up|stream-up|stream-one`, JSON `extra` без `downloadSettings`, автоподстановка `x-hwid`).
  - `vmess://` — URI и классический Base64 JSON (`aid`, `scy`/`cipher`, TLS/REALITY, транспорты `tcp`/`ws`/`grpc`/`httpupgrade`/`http`/`h2`).
  - `trojan://` — пароль, TLS (по умолчанию) / REALITY, те же транспорты.
  - `ss://` — методы `aes-{128,192,256}-gcm`, `{x,}chacha20-ietf-poly1305`, `2022-blake3-{aes-128-gcm,aes-256-gcm,chacha20-poly1305}`, плагины `obfs-local` и `v2ray-plugin`.
  - `hy2://`, `hysteria2://` — QUIC + TLS (`sni`, `alpn`), `obfs=salamander` (`obfs-password`). `mport` не поддерживается.
  - `wg://`, `wireguard://`, `awg://`, `amneziawg://` — 32-байтные Base64-ключи (`private-key`, `public-key`, опц. `psk`), `address`/`ipv6`, `allowed-ips`, `mtu` (576–9000, дефолт 1280), `keepalive`, 3-байтный `reserved`; поля AmneziaWG: `jc, jmin, jmax, s1..s4, h1..h4, i1..i5, j1..j3, itime, version`.
  - `socks5://`, `socks://`, `http://` — без TLS и пути, опц. `user:pass`.

### 2.2 Оркестрация 3 ядер через `stdin` + WinAPI Job Objects
Все дочерние процессы привязываются к единому Windows Job Object с флагом `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`. Конфиги передаются строго через `stdin` без записи ключей на диск:

1. **`sing-box.exe` (мастер-ядро):** `check -c stdin --disable-color` → `run -c stdin --disable-color`.
   - `tun`: `interface_name: "Gudini"`, адреса `172.29.235.1/30`, `fdac:4041:77::1/126`, `auto_route: true`, `strict_route: true`, `stack: mixed|system`, `mtu: 1400|1280`, `route_exclude_address` для мостов XHTTP/WG и fallback IP.
   - `mixed`: `127.0.0.1:7897` (+ приватные IPv4 с фильтром `source_ip_cidr` при `Lan = true`).
   - `dns`: DoH через `detour: "vpn"` (Cloudflare `1.1.1.1`, Google `8.8.8.8`, Яндекс `77.88.8.8`), `local` (`bootstrap`), отдельный `ai` DoH (Google) для `gemini.google.com`, `aistudio.google.com`, `generativelanguage.googleapis.com`, `makersuite.google.com` при `Ai = true`.
   - `route`: `hijack-dns` на порту 53, `sniff` (`http`, `tls`, `quic`, `350ms`) при `Ru || Ai || custom`.
   - `experimental.clash_api`: `127.0.0.1:<ephemeral_port>` с `Bearer <session_secret>` для `/connections` и статистики трафика.
2. **`xray.exe` (мост для `xhttp`/`splithttp`):** `run [-test] -config stdin:`.
   - Локальный SOCKS5 (`luma:<guid>`) на `127.0.0.1:<ephemeral_port>`; в конфиге `sing-box` соответствующий outbound (`vpn` или `rule-N`) заменяется на `socks`, IP сервера добавляется в `route_exclude_address`.
3. **`mihomo.exe` (мост для WireGuard / AmneziaWG):** `-d . -f -`.
   - Локальный SOCKS5 (`gudini:<guid>`) с `proxies: [{ type: wireguard, ..., amnezia-wg-option }]` и `MATCH,awg-node`; в `sing-box` `wg-bridge` заменяется на `socks` + `route_exclude_address`.

### 2.3 Измерение задержки (`legacy/VpnPing.cs`)
Три режима (`PingMethod`):
- `0` — TCP connect к порту сервера (для `hy2`, `wg`, `awg` отображается «Только UDP»).
- `1` — VPN (по умолчанию): второй запрос `GET /generate_24` (keep-alive) по уже открытому TLS-соединению.
- `2` — VPN (полный): первый запрос включая TCP + TLS handshake.
Цели: `www.gstatic.com/generate_204` с фоллбэком `cp.cloudflare.com/generate_204`; при ответе >250 мс выполняется повтор и берётся минимум.

---

## 3. Правила маршрутизации и выбор приложений

### 3.1 Приоритет правил (`legacy/Rules.cs`, `legacy/RuleDialog.cs`)
Применяются только в режиме **TUN** при `ActiveRoute.custom == true`:
1. Служебный доступ самого Gudini к `www.gstatic.com` и `cp.cloudflare.com` → `vpn`.
2. Правила профиля по порядку `ruleKinds`:
   `app` (`process_path`) → `process` (`process_name`) → `domain` (`domain_suffix`, IDN Punycode) → `keyword` (`domain_keyword`) → `set` (6 встроенных наборов) → `geosite` (`rule_set` `.srs`) → `cidr` (`ip_cidr`) → `geoip` (`rule_set` `.srs`).
3. Переключатель `ruVpn` (`domain_suffix: ["ru", "xn--p1ai", "su"]`).
4. Дефолтное правило `directDefault` (`bypass` или `vpn`).

Встроенные наборы доменов (`bundles`):
- **Telegram:** `telegram.org`, `telegram.me`, `t.me`, `telegram.dog`, `telegra.ph`, `tdesktop.com`, `telegram-cdn.org`
- **YouTube:** `youtube.com`, `youtu.be`, `youtube-nocookie.com`, `ytimg.com`, `googlevideo.com`, `youtubei.googleapis.com`, `youtube.googleapis.com`, `ggpht.com`
- **Netflix:** `netflix.com`, `netflix.net`, `nflxvideo.net`, `nflximg.net`, `nflximg.com`, `nflxso.net`, `nflxext.com`
- **Discord:** `discord.com`, `discordapp.com`, `discordapp.net`, `discord.gg`, `discord.media`, `discordcdn.com`, `discordstatus.com`
- **OpenAI:** `openai.com`, `chatgpt.com`, `oaistatic.com`, `oaiusercontent.com`, `chat.com`
- **TikTok:** `tiktok.com`, `tiktokv.com`, `tiktokcdn.com`, `tiktokcdn-us.com`, `tiktokv.us`, `musical.ly`, `byteoversea.com`

Действия: `vpn` (опционально с привязкой к серверу `rule-N`), `direct` (`bypass`, при `Kill = true` заменяется на `reject`), `block` (`reject`).

### 3.2 Выбор приложений (`legacy/AppPicker.cs`)
Три источника локальных `.exe` (`DriveType.Fixed`, исключая `Windows\`, `core\`, сам бинарник, `unins*`, `Update.exe`):
1. Реестр `HKCU`/`HKLM` (64/32-bit) `Software\Microsoft\Windows\CurrentVersion\App Paths`.
2. Ярлыки `.lnk` из `Programs` и `CommonPrograms` (пропуская reparse points).
3. Текущие запущенные процессы (`Running = true`).

---

## 4. Архитектурные решения GudiniVPN v2

- **Cargo Workspace (3 крейта):**
  1. `crates/gudini-core` — асинхронное ядро (`tokio`, `serde`, `thiserror`, `windows-sys`): DPAPI, `settings.json`, `subscriptions.bin`, `flags.bin`, парсеры протоколов, генераторы конфигов ядер, WinAPI Job Objects, кольцевой буфер логов, `SpeedRingBuffer` (60 точек), Clash API клиент, параллельный `Real Delay` пинг.
  2. `crates/gudini-service` — легковесная Windows-служба, управляющая TUN-адаптером, маршрутами/DNS и запуском ядер через защищённый локальный Named Pipe (`\\.\pipe\GudiniVpnService`).
  3. `crates/gudini-app` — **Tauri v2 + Svelte 5 (Runes) + Tailwind CSS v4 + TypeScript**.
- **Zero-RAM в фоне (Destroy-on-Close):**
  - Весь runtime-стейт живёт строго в Rust (`gudini-core`).
  - При закрытии окна в трей (`ToTray = true`) WebView-окно полностью уничтожается (`window.destroy()`), освобождая память WebView2; фоновый Rust-процесс остаётся в трее.
  - При клике по трею окно мгновенно пересоздаётся с `window-vibrancy` (Mica на Win11 / Acrylic на Win10) и гидрируется за один IPC-вызов `get_app_snapshot`.
  - Аргументы WebView2: `--disable-features=msWebOOUI,msPdfOOUI --disk-cache-size=1048576`.
- **Оптимизации релиза:** `lto = "fat"`, `codegen-units = 1`, `strip = true`, `panic = "abort"`.
- **Принципы кода:** никаких `.unwrap()` в продакшен-коде, ошибки через `thiserror` / `anyhow` на русском языке, приватные ключи/UUID/пароли/HWID никогда не попадают в логи.
