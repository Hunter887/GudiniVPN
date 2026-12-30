//! Схема `settings.json` (`Preferences`, `NetworkOptions`, `RouteBook`, legacy `AppRule`)
//! с полной обратной совместимостью с GudiniVPN 1.8.3.

use std::collections::HashSet;
use std::fs;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{GudiniError, Result};

pub const MAX_ROUTE_PROFILES: usize = 16;
pub const MAX_ROUTE_RULES: usize = 256;
pub const MAX_ROUTE_PROFILE_NAME_LEN: usize = 36;
pub const MAX_RULE_TITLE_LEN: usize = 60;
pub const MAX_RULE_TARGET_LEN: usize = 512;

pub const RULE_KINDS: &[&str] = &[
    "app", "process", "domain", "keyword", "set", "geosite", "cidr", "geoip",
];
pub const RULE_ACTIONS: &[&str] = &["vpn", "direct", "block"];
pub const RESOLVER_NAMES: &[&str] = &["Авто", "Cloudflare", "Google", "Яндекс", "Системный"];

pub const BUILTIN_BUNDLES: &[(&str, &[&str])] = &[
    (
        "Telegram",
        &[
            "telegram.org",
            "telegram.me",
            "t.me",
            "telegram.dog",
            "telegra.ph",
            "tdesktop.com",
            "telegram-cdn.org",
        ],
    ),
    (
        "YouTube",
        &[
            "youtube.com",
            "youtu.be",
            "youtube-nocookie.com",
            "ytimg.com",
            "googlevideo.com",
            "youtubei.googleapis.com",
            "youtube.googleapis.com",
            "ggpht.com",
        ],
    ),
    (
        "Netflix",
        &[
            "netflix.com",
            "netflix.net",
            "nflxvideo.net",
            "nflximg.net",
            "nflximg.com",
            "nflxso.net",
            "nflxext.com",
        ],
    ),
    (
        "Discord",
        &[
            "discord.com",
            "discordapp.com",
            "discordapp.net",
            "discord.gg",
            "discord.media",
            "discordcdn.com",
            "discordstatus.com",
        ],
    ),
    (
        "OpenAI",
        &[
            "openai.com",
            "chatgpt.com",
            "oaistatic.com",
            "oaiusercontent.com",
            "chat.com",
        ],
    ),
    (
        "TikTok",
        &[
            "tiktok.com",
            "tiktokv.com",
            "tiktokcdn.com",
            "tiktokcdn-us.com",
            "tiktokv.us",
            "musical.ly",
            "byteoversea.com",
        ],
    ),
];

fn default_true() -> bool {
    true
}

fn default_utls_fingerprint() -> String {
    "chrome".to_owned()
}

fn default_transparency() -> i32 {
    42
}

fn default_ping_method() -> i32 {
    1
}

fn default_accent() -> String {
    "lavender".to_owned()
}

fn default_route_profile_name() -> String {
    "Основной".to_owned()
}

fn default_route_book_defaults() -> RouteProfile {
    RouteProfile {
        name: "Без профиля".to_owned(),
        custom: false,
        direct_default: false,
        ru_vpn: true,
        entries: Vec::new(),
    }
}

/// Устаревшее правило из v1.6/v1.7; при чтении мигрируется в `Routing.selected_mut()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppRule {
    pub path: String,
    #[serde(default)]
    pub block: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteRule {
    pub kind: String,
    pub target: String,
    pub action: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteProfile {
    #[serde(default = "default_route_profile_name")]
    pub name: String,
    #[serde(default)]
    pub custom: bool,
    #[serde(default, rename = "directDefault")]
    pub direct_default: bool,
    #[serde(default = "default_true", rename = "ruVpn")]
    pub ru_vpn: bool,
    #[serde(default)]
    pub entries: Vec<RouteRule>,
}

impl Default for RouteProfile {
    fn default() -> Self {
        Self {
            name: default_route_profile_name(),
            custom: false,
            direct_default: false,
            ru_vpn: true,
            entries: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteBook {
    #[serde(default)]
    pub current: i32,
    #[serde(default)]
    pub profiles: Vec<RouteProfile>,
    #[serde(default = "default_route_book_defaults")]
    pub defaults: RouteProfile,
}

impl Default for RouteBook {
    fn default() -> Self {
        Self {
            current: 0,
            profiles: Vec::new(),
            defaults: default_route_book_defaults(),
        }
    }
}

impl RouteBook {
    pub fn selected(&self) -> &RouteProfile {
        if self.profiles.is_empty() || self.current < 0 {
            &self.defaults
        } else {
            self.profiles
                .get(self.current as usize)
                .unwrap_or(&self.defaults)
        }
    }

    pub fn selected_mut(&mut self) -> &mut RouteProfile {
        if self.profiles.is_empty() || self.current < 0 {
            &mut self.defaults
        } else {
            let idx = self.current as usize;
            if idx < self.profiles.len() {
                &mut self.profiles[idx]
            } else {
                &mut self.defaults
            }
        }
    }
}

/// Настройки сети (`settings.json -> Network`). Точный PascalCase как в v1.8.3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(non_snake_case)]
pub struct NetworkOptions {
    #[serde(default)]
    pub AutoNetwork: bool,
    #[serde(default = "default_true")]
    pub Tun: bool,
    #[serde(default)]
    pub Proxy: bool,
    #[serde(default = "default_true")]
    pub Admin: bool,
    #[serde(default)]
    pub Ai: bool,
    #[serde(default)]
    pub Ru: bool,
    #[serde(default)]
    pub Retry: bool,
    #[serde(default)]
    pub AdapterFallback: bool,
    #[serde(default)]
    pub Kill: bool,
    #[serde(default)]
    pub Lan: bool,
    #[serde(default)]
    pub Resolver: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub AiServer: Option<String>,
    #[serde(default = "default_true")]
    pub StrictShield: bool,
    #[serde(default)]
    pub TlsFragment: bool,
    #[serde(default = "default_utls_fingerprint")]
    pub UtlsFingerprint: String,
    #[serde(default)]
    pub Mux: bool,
}

impl Default for NetworkOptions {
    fn default() -> Self {
        Self {
            AutoNetwork: false,
            Tun: true,
            Proxy: false,
            Admin: true,
            Ai: false,
            Ru: false,
            Retry: false,
            AdapterFallback: false,
            Kill: false,
            Lan: false,
            Resolver: 0,
            AiServer: None,
            StrictShield: true,
            TlsFragment: false,
            UtlsFingerprint: default_utls_fingerprint(),
            Mux: false,
        }
    }
}

impl NetworkOptions {
    /// Приводит зависимые флаги к инвариантам GudiniVPN 1.8.3 / 2.0.
    pub fn normalize(&mut self) {
        if self.AutoNetwork {
            self.Tun = true;
            self.Proxy = false;
            self.Lan = false;
        }
        if self.Tun {
            self.Proxy = false;
        } else {
            self.Kill = false;
        }
        if self.Kill {
            self.Lan = false;
        }
        if !(0..RESOLVER_NAMES.len() as i32).contains(&self.Resolver) {
            self.Resolver = 0;
        }
        if let Some(ref s) = self.AiServer
            && s.trim().is_empty() {
                self.AiServer = None;
            }
        if !matches!(
            self.UtlsFingerprint.as_str(),
            "" | "chrome" | "firefox" | "randomized"
        ) {
            self.UtlsFingerprint = default_utls_fingerprint();
        }
    }

    pub fn mode_label(&self) -> &'static str {
        if self.Tun {
            "TUN"
        } else if self.Proxy {
            "Прокси"
        } else {
            "Локальный"
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PerformanceMode {
    #[default]
    Auto,
    Lite,
    Full,
}

impl PerformanceMode {
    pub fn is_lite(self, recommended: bool) -> bool {
        match self {
            Self::Auto => recommended,
            Self::Lite => true,
            Self::Full => false,
        }
    }
}

/// Полная схема `settings.json`, совместимая с GudiniVPN 1.8.3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(non_snake_case)]
pub struct Preferences {
    #[serde(default)]
    pub Quiet: bool,
    #[serde(default)]
    pub AutoConnect: bool,
    #[serde(default)]
    pub AutoSubscriptions: bool,
    #[serde(default)]
    pub Hotkeys: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub Rules: Option<Vec<AppRule>>,
    #[serde(default)]
    pub Routing: RouteBook,
    #[serde(default)]
    pub Network: NetworkOptions,
    #[serde(default)]
    pub Light: bool,
    #[serde(default)]
    pub Glass: bool,
    #[serde(default)]
    pub Black: bool,
    #[serde(default)]
    pub Cards: bool,
    #[serde(default = "default_true")]
    pub Animate: bool,
    #[serde(default)]
    pub PerformanceMode: PerformanceMode,
    #[serde(default = "default_transparency")]
    pub Transparency: i32,
    #[serde(default = "default_ping_method")]
    pub PingMethod: i32,
    #[serde(default = "default_accent")]
    pub Accent: String,
    #[serde(default)]
    pub Photo: String,
    #[serde(default)]
    pub Avatar: String,
    #[serde(default = "default_true")]
    pub Art: bool,
    #[serde(default = "default_true")]
    pub Flags: bool,
    #[serde(default = "default_true")]
    pub Bars: bool,
    #[serde(default)]
    pub Compact: bool,
    #[serde(default)]
    pub LongTimeout: bool,
    #[serde(default = "default_true")]
    pub ToTray: bool,
    #[serde(default = "default_true")]
    pub Notify: bool,
    #[serde(default = "default_true")]
    pub AutoPing: bool,
    #[serde(default)]
    pub PauseHidden: bool,
    #[serde(default)]
    pub RememberOrder: bool,
    #[serde(default)]
    pub Reverse: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            Quiet: false,
            AutoConnect: false,
            AutoSubscriptions: false,
            Hotkeys: false,
            Rules: None,
            Routing: RouteBook::default(),
            Network: NetworkOptions::default(),
            Light: false,
            Glass: false,
            Black: false,
            Cards: false,
            Animate: true,
            PerformanceMode: PerformanceMode::Auto,
            Transparency: default_transparency(),
            PingMethod: default_ping_method(),
            Accent: default_accent(),
            Photo: String::new(),
            Avatar: String::new(),
            Art: true,
            Flags: true,
            Bars: true,
            Compact: false,
            LongTimeout: false,
            ToTray: true,
            Notify: true,
            AutoPing: true,
            PauseHidden: false,
            RememberOrder: false,
            Reverse: false,
        }
    }
}

impl Preferences {
    /// Гарантирует взаимоисключение светлой и OLED-тем.
    pub fn normalize_theme(&mut self) {
        if self.Light && self.Black {
            self.Black = false;
        }
    }
}

/// Возвращает список доменов для встроенного набора правил.
pub fn builtin_bundle_domains(name: &str) -> Option<&'static [&'static str]> {
    BUILTIN_BUNDLES
        .iter()
        .find(|(k, _)| *k == name)
        .map(|(_, domains)| *domains)
}

/// Нормализует доменное имя в нижний регистр Punycode (IDN), аналогично `RouteDomain()` в v1.8.3.
pub fn normalize_route_domain(value: &str) -> Result<String> {
    let mut d = value.trim().trim_end_matches('.');
    if let Some(stripped) = d.strip_prefix("*.") {
        d = stripped;
    }
    if d.is_empty() || d.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(GudiniError::Format("Некорректное доменное имя.".to_owned()));
    }
    // `url::Url` выполняет IDNA/UTS-46 преобразование без дополнительной зависимости.
    let parsed = url::Url::parse(&format!("http://{d}"))
        .map_err(|_| GudiniError::Format("Некорректное доменное имя.".to_owned()))?;
    let host = parsed
        .host_str()
        .ok_or_else(|| GudiniError::Format("Некорректное доменное имя.".to_owned()))?
        .to_ascii_lowercase();
    if parsed.port().is_some()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.path() != "/"
        || parsed.query().is_some()
        || parsed.fragment().is_some()
        || !host.contains('.')
        || host.starts_with('[')
        || host.parse::<IpAddr>().is_ok()
    {
        return Err(GudiniError::Format("Некорректное доменное имя.".to_owned()));
    }
    Ok(host)
}

fn is_valid_server_key(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() != 44 || bytes[43] != b'=' {
        return false;
    }
    bytes[..43]
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || *b == b'+' || *b == b'/')
}

fn is_valid_windows_exe_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    if bytes.len() < 7 || !bytes[0].is_ascii_alphabetic() || bytes[1] != b':' || bytes[2] != b'\\'
    {
        return false;
    }
    if !path.to_ascii_lowercase().ends_with(".exe") {
        return false;
    }
    // Проверяем отсутствие относительных сегментов `.` / `..` и двойных слэшей.
    let rest = &path[3..];
    if rest.contains('/') || rest.contains("\\\\") {
        return false;
    }
    !rest
        .split('\\')
        .any(|seg| seg.is_empty() || seg == "." || seg == "..")
}

fn is_valid_process_name(name: &str) -> bool {
    if name.len() <= 4 || name.len() > 255 || !name.to_ascii_lowercase().ends_with(".exe") {
        return false;
    }
    !name
        .chars()
        .any(|c| matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control())
}

fn normalize_cidr(raw: &str) -> Result<String> {
    let (ip_str, prefix_str) = raw
        .split_once('/')
        .ok_or_else(|| GudiniError::Format("Укажите сеть с префиксом, например 192.0.2.0/24.".to_owned()))?;
    if ip_str.contains('%') || prefix_str.is_empty() || prefix_str.len() > 3 || !prefix_str.bytes().all(|b| b.is_ascii_digit()) {
        return Err(GudiniError::Format("Укажите сеть с префиксом, например 192.0.2.0/24.".to_owned()));
    }
    let ip: IpAddr = ip_str
        .parse()
        .map_err(|_| GudiniError::Format("Укажите сеть с префиксом, например 192.0.2.0/24.".to_owned()))?;
    if let IpAddr::V4(v4) = ip
        && v4.to_string() != ip_str {
            return Err(GudiniError::Format("Некорректный IPv4-адрес.".to_owned()));
        }
    let bits: u8 = prefix_str
        .parse()
        .map_err(|_| GudiniError::Format("Некорректная длина префикса CIDR.".to_owned()))?;
    match ip {
        IpAddr::V4(v4) => {
            if bits > 32 {
                return Err(GudiniError::Format("Префикс IPv4 должен быть от 0 до 32.".to_owned()));
            }
            let mask = if bits == 0 { 0u32 } else { u32::MAX << (32 - bits) };
            let net = IpAddr::V4((u32::from(v4) & mask).into());
            Ok(format!("{net}/{bits}"))
        }
        IpAddr::V6(v6) => {
            if bits > 128 {
                return Err(GudiniError::Format("Префикс IPv6 должен быть от 0 до 128.".to_owned()));
            }
            let mask = if bits == 0 { 0u128 } else { u128::MAX << (128 - bits) };
            let net = IpAddr::V6((u128::from(v6) & mask).into());
            Ok(format!("{net}/{bits}"))
        }
    }
}

/// Нормализует и проверяет одно правило маршрутизации.
pub fn normalize_and_validate_rule(rule: &mut RouteRule) -> Result<()> {
    if !RULE_ACTIONS.contains(&rule.action.as_str()) {
        return Err(GudiniError::Format("Неизвестное действие правила.".to_owned()));
    }
    if !RULE_KINDS.contains(&rule.kind.as_str()) {
        return Err(GudiniError::Format("Неизвестный тип правила.".to_owned()));
    }
    if rule.target.trim().is_empty()
        || rule.target.chars().count() > MAX_RULE_TARGET_LEN
        || rule.target.chars().any(char::is_control)
    {
        return Err(GudiniError::Format("Проверьте значение правила.".to_owned()));
    }
    if let Some(title) = &rule.title
        && (title.chars().count() > MAX_RULE_TITLE_LEN || title.chars().any(char::is_control)) {
            return Err(GudiniError::Format("Проверьте название правила.".to_owned()));
        }
    if let Some(server) = &rule.server
        && !is_valid_server_key(server) {
            return Err(GudiniError::Format("Некорректный идентификатор сервера правила.".to_owned()));
        }

    let trimmed = rule.target.trim().to_owned();
    match rule.kind.as_str() {
        "domain" => {
            rule.target = normalize_route_domain(&trimmed)?;
        }
        "process" => {
            if !is_valid_process_name(&trimmed) {
                return Err(GudiniError::Format("Введите имя файла с расширением .exe.".to_owned()));
            }
            rule.target = trimmed;
        }
        "app" => {
            if !is_valid_windows_exe_path(&trimmed) {
                return Err(GudiniError::Format("Укажите полный путь к локальному EXE-файлу.".to_owned()));
            }
            rule.target = trimmed;
        }
        "keyword" => {
            if trimmed.is_empty()
                || trimmed.len() > 253
                || !trimmed
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
            {
                return Err(GudiniError::Format(
                    "Введите часть домена латиницей без пробелов.".to_owned(),
                ));
            }
            rule.target = trimmed.to_ascii_lowercase();
        }
        "set" => {
            if builtin_bundle_domains(&trimmed).is_none() {
                return Err(GudiniError::Format("Неизвестный набор доменов.".to_owned()));
            }
            rule.target = trimmed;
        }
        "geosite" | "geoip" => {
            let mut v = trimmed.to_ascii_lowercase();
            let prefix_colon = format!("{}:", rule.kind);
            let prefix_dash = format!("{}-", rule.kind);
            if let Some(rest) = v.strip_prefix(&prefix_colon) {
                v = rest.to_owned();
            } else if let Some(rest) = v.strip_prefix(&prefix_dash) {
                v = rest.to_owned();
            }
            let valid = if rule.kind == "geoip" {
                v.len() == 2 && v.bytes().all(|b| b.is_ascii_lowercase())
            } else {
                !v.is_empty()
                    && v.len() <= 96
                    && v.as_bytes()[0].is_ascii_alphanumeric()
                    && v.bytes().all(|b| {
                        b.is_ascii_lowercase()
                            || b.is_ascii_digit()
                            || matches!(b, b'_' | b'@' | b'!' | b'-')
                    })
            };
            if !valid {
                return Err(GudiniError::Format(
                    "Проверьте код страны или категорию.".to_owned(),
                ));
            }
            rule.target = v;
        }
        "cidr" => {
            rule.target = normalize_cidr(&trimmed)?;
        }
        _ => {
            return Err(GudiniError::Format("Неизвестный тип правила.".to_owned()));
        }
    }
    Ok(())
}

/// Проверяет и нормализует профиль маршрутизации (лимиты, правила, дубликаты).
pub fn normalize_and_validate_route_profile(profile: &mut RouteProfile) -> Result<()> {
    if profile.name.trim().is_empty()
        || profile.name.chars().count() > MAX_ROUTE_PROFILE_NAME_LEN
        || profile.name.chars().any(char::is_control)
    {
        return Err(GudiniError::Format("Проверьте название профиля правил.".to_owned()));
    }
    if profile.entries.len() > MAX_ROUTE_RULES {
        return Err(GudiniError::Format(
            "В профиле может быть не более 256 правил.".to_owned(),
        ));
    }
    let mut seen = HashSet::with_capacity(profile.entries.len());
    for entry in &mut profile.entries {
        normalize_and_validate_rule(entry)?;
        let key = format!("{}|{}", entry.kind, entry.target.to_ascii_lowercase());
        if !seen.insert(key) {
            return Err(GudiniError::Format("В профиле обнаружено дублирующееся правило.".to_owned()));
        }
    }
    Ok(())
}

/// Мигрирует устаревшее поле `Rules` в `Routing` и проверяет все профили маршрутизации.
pub fn normalize_routes(prefs: &mut Preferences) -> Result<()> {
    let book = &mut prefs.Routing;
    if book.profiles.len() > MAX_ROUTE_PROFILES {
        return Err(GudiniError::Format("Можно создать не более 16 профилей.".to_owned()));
    }
    let max_idx = book.profiles.len().max(1) as i32;
    if book.current < -1 || book.current >= max_idx {
        return Err(GudiniError::Format("Некорректный индекс активного профиля правил.".to_owned()));
    }
    if book.profiles.is_empty() {
        book.current = 0;
    }

    normalize_and_validate_route_profile(&mut book.defaults)?;

    if let Some(legacy_rules) = prefs.Rules.take()
        && !legacy_rules.is_empty() {
            let selected = book.selected_mut();
            selected.custom = true;
            for old in legacy_rules {
                selected.entries.push(RouteRule {
                    kind: "app".to_owned(),
                    target: old.path,
                    action: if old.block { "block" } else { "direct" }.to_owned(),
                    title: None,
                    server: None,
                });
            }
        }

    for profile in &mut book.profiles {
        normalize_and_validate_route_profile(profile)?;
    }

    Ok(())
}

/// Атомарно записывает файл через временный файл в той же директории.
pub(crate) fn atomic_write_bytes(destination: &Path, bytes: &[u8]) -> Result<()> {
    let parent = destination
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    fs::create_dir_all(&parent)?;
    let tmp = parent.join(format!(
        "{}.{}.tmp",
        destination
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("data"),
        Uuid::new_v4().simple()
    ));
    let write_res = fs::write(&tmp, bytes);
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(err.into());
    }
    // На Windows `fs::rename` заменяет существующий файл на NTFS через MoveFileExW(REPLACE_EXISTING).
    #[cfg(windows)]
    {
        if destination.exists() {
            if let Err(err) = fs::rename(&tmp, destination) {
                let _ = fs::remove_file(&tmp);
                return Err(err.into());
            }
            return Ok(());
        }
    }
    if let Err(err) = fs::rename(&tmp, destination) {
        let _ = fs::remove_file(&tmp);
        return Err(err.into());
    }
    Ok(())
}

/// Загружает `settings.json` с поддержкой значений по умолчанию и миграции legacy-полей.
pub fn load_preferences(path: &Path, is_fresh_install: bool) -> Result<Preferences> {
    let mut prefs = if path.exists() {
        let raw = fs::read_to_string(path)?;
        let raw = raw.trim_start_matches('\u{feff}');
        serde_json::from_str::<Preferences>(raw)?
    } else {
        let mut p = Preferences::default();
        if is_fresh_install {
            p.Network.AutoNetwork = true;
        }
        p
    };
    normalize_routes(&mut prefs)?;
    prefs.Network.normalize();
    prefs.normalize_theme();
    Ok(prefs)
}

/// Атомарно сохраняет `settings.json` в формате, совместимом с GudiniVPN 1.8.3.
pub fn save_preferences(path: &Path, prefs: &Preferences) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(prefs)?;
    atomic_write_bytes(path, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deserialize_empty_json_matches_v183_defaults() {
        let prefs: Preferences = serde_json::from_str("{}").expect("empty json");
        assert_eq!(prefs.PingMethod, 1);
        assert!(prefs.ToTray);
        assert!(prefs.Animate);
        assert!(prefs.AutoPing);
        assert!(prefs.Network.Admin);
        assert!(prefs.Network.Tun);
        assert!(!prefs.Network.Proxy);
        assert_eq!(prefs.Transparency, 42);
        assert_eq!(prefs.Accent, "lavender");
        assert!(prefs.Routing.defaults.ru_vpn);
    }

    #[test]
    fn deserialize_legacy_config_example() {
        let raw = include_str!("../../../legacy/config.example.json");
        let mut prefs: Preferences = serde_json::from_str(raw).expect("config.example.json");
        prefs.Network.normalize();
        assert!(!prefs.AutoConnect);
        assert!(prefs.ToTray);
        assert!(prefs.Network.AutoNetwork);
        assert!(prefs.Network.Tun);
        assert!(!prefs.Network.Proxy);
        assert!(prefs.Network.Admin);
        assert_eq!(prefs.Network.Resolver, 0);
    }

    #[test]
    fn network_options_normalize_invariants() {
        let mut net = NetworkOptions {
            AutoNetwork: true,
            Tun: false,
            Proxy: true,
            Lan: true,
            Kill: true,
            Resolver: 99,
            ..Default::default()
        };
        net.normalize();
        assert!(net.Tun);
        assert!(!net.Proxy);
        assert!(!net.Lan);
        assert_eq!(net.Resolver, 0);

        let mut manual = NetworkOptions {
            AutoNetwork: false,
            Tun: false,
            Proxy: true,
            Kill: true,
            Lan: true,
            ..Default::default()
        };
        manual.normalize();
        assert!(!manual.Kill);
        assert!(manual.Lan);
    }

    #[test]
    fn migrates_legacy_app_rules() {
        let raw = r#"{
            "Rules": [
                { "path": "C:\\Test\\Browser.exe", "block": true },
                { "path": "C:\\Games\\Game.exe", "block": false }
            ]
        }"#;
        let mut prefs: Preferences = serde_json::from_str(raw).expect("legacy rules");
        normalize_routes(&mut prefs).expect("normalize routes");
        assert!(prefs.Rules.is_none());
        let selected = prefs.Routing.selected();
        assert!(selected.custom);
        assert_eq!(selected.entries.len(), 2);
        assert_eq!(selected.entries[0].action, "block");
        assert_eq!(selected.entries[1].action, "direct");
    }

    #[test]
    fn validates_domain_punycode_and_cidr_masking() {
        assert_eq!(
            normalize_route_domain("*.пример.рф").expect("idn domain"),
            "xn--e1afmkfd.xn--p1ai"
        );
        let mut cidr = RouteRule {
            kind: "cidr".to_owned(),
            target: "192.0.2.42/24".to_owned(),
            action: "direct".to_owned(),
            title: None,
            server: None,
        };
        normalize_and_validate_rule(&mut cidr).expect("cidr");
        assert_eq!(cidr.target, "192.0.2.0/24");

        let mut bad_cidr = RouteRule {
            kind: "cidr".to_owned(),
            target: "192.0.2.0/33".to_owned(),
            action: "direct".to_owned(),
            title: None,
            server: None,
        };
        assert!(normalize_and_validate_rule(&mut bad_cidr).is_err());
    }

    #[test]
    fn performance_mode_respects_manual_selection() {
        let prefs: Preferences = serde_json::from_str("{}").unwrap();
        assert!(prefs.PerformanceMode.is_lite(true));
        assert!(!prefs.PerformanceMode.is_lite(false));
        assert!(PerformanceMode::Lite.is_lite(false));
        assert!(!PerformanceMode::Full.is_lite(true));
    }

    #[test]
    fn settings_json_round_trip() {
        let dir = std::env::temp_dir().join(format!("gudini-cfg-test-{}", Uuid::new_v4().simple()));
        let path = dir.join("settings.json");
        let mut prefs = Preferences::default();
        prefs.Compact = true;
        prefs.Flags = false;
        prefs.ToTray = false;
        prefs.PerformanceMode = PerformanceMode::Lite;
        prefs.PingMethod = 2;
        save_preferences(&path, &prefs).expect("save");
        let restored = load_preferences(&path, false).expect("load");
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(restored, prefs);
    }
}
