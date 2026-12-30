//! Мультиформатный импорт подписок и конфигураций (до 1 МБ / 500 узлов):
//! plain-text, Base64 (в т.ч. URL-safe и без padding), Clash YAML (`serde_yaml_ng`),
//! sing-box JSON, Xray JSON, SIP008 и WireGuard/AmneziaWG `.conf` (строго 1 `[Peer]`).

use std::collections::{BTreeMap, HashSet};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value};
use url::Url;

use crate::error::{GudiniError, Result};
use crate::protocols::uri::{
    AWG_FIELDS, build_link, canonical_link, decode_base64_lenient, parse_node, percent_unescape,
};
use crate::protocols::{ParseContext, ProtocolKind};

pub const MAX_SUBSCRIPTION_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_IMPORTED_NODES: usize = 500;
const MAX_NESTING_DEPTH: usize = 32;
const SUBSCRIPTION_USER_AGENT: &str = "GudiniVPN/2.0 (v2rayN; sing-box; ClashMeta)";
const SUBSCRIPTION_ACCEPT: &str = "text/plain, application/yaml, application/json, */*";

/// Результат загрузки HTTPS-подписки вместе с метаданными панели.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchedSubscription {
    pub nodes: Vec<String>,
    pub title: Option<String>,
    pub upload: u64,
    pub download: u64,
    pub total: u64,
    pub expires: i64,
    pub next_refresh: i64,
}

/// Определяет, является ли строка URL подписки (а не прокси-узлом `http://user:pass@ip:port`).
pub fn is_subscription_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains(char::is_whitespace) {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("https://") {
        return Url::parse(trimmed).is_ok();
    }
    if lower.starts_with("http://")
        && let Ok(parsed) = Url::parse(trimmed) {
            return parsed.username().is_empty()
                && (parsed.path().len() > 1 || parsed.query().is_some());
        }
    false
}

fn parse_profile_title(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let value = if let Some(b64) = trimmed
        .strip_prefix("base64:")
        .or_else(|| trimmed.strip_prefix("BASE64:"))
    {
        decode_base64_lenient(b64.trim()).ok()?
    } else {
        percent_unescape(trimmed)
    };
    let clean = value.trim();
    if clean.is_empty() {
        None
    } else {
        Some(clean.chars().take(120).collect())
    }
}

fn parse_subscription_userinfo(raw: &str) -> (u64, u64, u64, i64) {
    let mut upload = 0u64;
    let mut download = 0u64;
    let mut total = 0u64;
    let mut expires = 0i64;
    for part in raw.split(';') {
        if let Some((k, v)) = part.split_once('=') {
            let val = v.trim();
            match k.trim().to_ascii_lowercase().as_str() {
                "upload" => {
                    if let Ok(n) = val.parse::<u64>() {
                        upload = n;
                    }
                }
                "download" => {
                    if let Ok(n) = val.parse::<u64>() {
                        download = n;
                    }
                }
                "total" => {
                    if let Ok(n) = val.parse::<u64>() {
                        total = n;
                    }
                }
                "expire" => {
                    if let Ok(ts) = val.parse::<i64>()
                        && ts > 0 {
                            expires = ts;
                        }
                }
                _ => {}
            }
        }
    }
    (upload, download, total, expires)
}

fn parse_update_interval_ticks(raw: &str) -> i64 {
    let Ok(hours) = raw.trim().parse::<i64>() else {
        return 0;
    };
    if hours <= 0 {
        return 0;
    }
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let target = now_secs.saturating_add(hours.saturating_mul(3600));
    crate::storage::unix_secs_to_dotnet_ticks(target).unwrap_or(0)
}

async fn send_subscription_get(
    url_str: &str,
    hwid: Option<&str>,
    no_proxy: bool,
) -> std::result::Result<reqwest::Response, reqwest::Error> {
    let mut builder = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::limited(8));
    if no_proxy {
        builder = builder.no_proxy();
    }
    let client = builder.build()?;
    let mut req = client
        .get(url_str)
        .header(reqwest::header::USER_AGENT, SUBSCRIPTION_USER_AGENT)
        .header(reqwest::header::ACCEPT, SUBSCRIPTION_ACCEPT);
    if let Some(h) = hwid {
        req = req.header("x-hwid", h);
    }
    req.send().await
}

/// Загружает HTTPS-подписку с заголовками Remnawave / Marzban / 3x-ui / Hiddify,
/// fallback без системного прокси и парсингом метаданных панели.
pub async fn fetch_subscription_url(url_str: &str) -> Result<FetchedSubscription> {
    let trimmed = url_str.trim();
    let parsed = Url::parse(trimmed)
        .map_err(|_| GudiniError::InvalidUri("Некорректная ссылка подписки.".to_owned()))?;
    let host = parsed
        .host_str()
        .ok_or_else(|| GudiniError::InvalidUri("В ссылке подписки отсутствует хост.".to_owned()))?;

    let hwid = crate::storage::read_machine_guid()
        .ok()
        .map(|guid| crate::storage::compute_hwid(host, &guid));

    let response = match send_subscription_get(trimmed, hwid.as_deref(), false).await {
        Ok(resp) => resp,
        Err(_proxy_err) => send_subscription_get(trimmed, hwid.as_deref(), true)
            .await
            .map_err(|err| {
                GudiniError::Network(format!(
                    "Не удалось загрузить подписку (проверьте интернет или прокси): {err}"
                ))
            })?,
    };

    if !response.status().is_success() {
        return Err(GudiniError::Network(format!(
            "Сервер подписки вернул HTTP {}.",
            response.status().as_u16()
        )));
    }

    let headers = response.headers();
    let title = headers
        .get("profile-title")
        .and_then(|v| v.to_str().ok())
        .and_then(parse_profile_title);
    let (upload, download, total, expires) = headers
        .get("subscription-userinfo")
        .and_then(|v| v.to_str().ok())
        .map(parse_subscription_userinfo)
        .unwrap_or((0, 0, 0, 0));
    let next_refresh = headers
        .get("profile-update-interval")
        .and_then(|v| v.to_str().ok())
        .map(parse_update_interval_ticks)
        .filter(|t| *t > 0)
        .unwrap_or_else(|| parse_update_interval_ticks("12"));

    if let Some(len) = response.content_length()
        && len as usize > MAX_SUBSCRIPTION_BYTES {
            return Err(GudiniError::Format(
                "Ответ подписки превышает лимит 2 МБ.".to_owned(),
            ));
        }

    let mut body_bytes = Vec::new();
    let mut resp = response;
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|err| GudiniError::Network(format!("Ошибка чтения ответа подписки: {err}")))?
    {
        if body_bytes.len() + chunk.len() > MAX_SUBSCRIPTION_BYTES {
            return Err(GudiniError::Format(
                "Ответ подписки превышает лимит 2 МБ.".to_owned(),
            ));
        }
        body_bytes.extend_from_slice(&chunk);
    }

    let body = String::from_utf8(body_bytes).map_err(|_| {
        GudiniError::Format("Ответ подписки не является корректным UTF-8 текстом.".to_owned())
    })?;
    let body_trimmed = body.trim().trim_start_matches('\u{feff}').trim();
    let body_lower = body_trimmed
        .chars()
        .take(64)
        .collect::<String>()
        .to_ascii_lowercase();
    if body_lower.starts_with("<!doctype html") || body_lower.starts_with("<html") {
        return Err(GudiniError::Format(
            "Сервер подписки вернул HTML-страницу вместо списка серверов. Проверьте ссылку подписки или требования панели к User-Agent/HWID."
                .to_owned(),
        ));
    }

    let ctx = ParseContext {
        legacy_hwid: false,
        hwid_override: hwid,
    };
    let nodes = decode_subscription(body_trimmed, &ctx)?;
    Ok(FetchedSubscription {
        nodes,
        title,
        upload,
        download,
        total,
        expires,
        next_refresh,
    })
}

fn check_depth(value: &Value, depth: usize) -> Result<()> {
    if depth > MAX_NESTING_DEPTH {
        return Err(GudiniError::Format(
            "Слишком глубокая вложенность конфигурации.".to_owned(),
        ));
    }
    match value {
        Value::Array(items) => {
            for item in items {
                check_depth(item, depth + 1)?;
            }
        }
        Value::Object(map) => {
            for v in map.values() {
                check_depth(v, depth + 1)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn value_to_string(v: &Value) -> String {
    match v {
        Value::Null | Value::Object(_) => String::new(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::Array(items) => items
            .iter()
            .filter_map(|x| match x {
                Value::Null | Value::Object(_) | Value::Array(_) => None,
                Value::String(s) => Some(s.clone()),
                Value::Bool(b) => Some(b.to_string()),
                Value::Number(n) => Some(n.to_string()),
            })
            .collect::<Vec<_>>()
            .join(","),
    }
}

fn get_str(map: &Map<String, Value>, keys: &[&str]) -> String {
    for key in keys {
        if let Some(val) = map.get(*key) {
            if matches!(val, Value::Null | Value::Object(_)) {
                continue;
            }
            let s = value_to_string(val);
            if !s.is_empty() {
                return s;
            }
        }
    }
    String::new()
}

fn get_map<'a>(map: &'a Map<String, Value>, key: &str) -> Option<&'a Map<String, Value>> {
    map.get(key).and_then(Value::as_object)
}

fn get_arr<'a>(map: &'a Map<String, Value>, key: &str) -> Option<&'a Vec<Value>> {
    map.get(key).and_then(Value::as_array)
}

/// Конвертирует объект узла из Clash YAML / sing-box / Xray / SIP008 / VMess JSON в канонический URI.
pub fn config_to_link(m: &Map<String, Value>, forced: Option<&str>) -> Result<String> {
    let mut ty = forced
        .map(str::to_owned)
        .unwrap_or_else(|| get_str(m, &["type", "protocol"]))
        .to_ascii_lowercase();
    if ty.is_empty() && m.contains_key("method") {
        ty = "ss".to_owned();
    }
    match ty.as_str() {
        "shadowsocks" => ty = "ss".to_owned(),
        "hysteria2" => ty = "hy2".to_owned(),
        "wireguard" => ty = "wg".to_owned(),
        "amneziawg" => ty = "awg".to_owned(),
        _ => {}
    }
    if ProtocolKind::from_scheme(&ty).is_none() {
        return Err(GudiniError::Format("Неизвестный протокол.".to_owned()));
    }

    let title = get_str(m, &["name", "ps", "tag", "remarks"]);
    let stream = get_map(m, "streamSettings");
    let transport = get_map(m, "transport");

    let mut network = if forced == Some("vmess") {
        get_str(m, &["net"])
    } else {
        get_str(m, &["network"])
    };
    if let Some(s) = stream {
        let n = get_str(s, &["network"]);
        if !n.is_empty() {
            network = n;
        }
    }
    if let Some(t) = transport {
        let n = get_str(t, &["type"]);
        if !n.is_empty() {
            network = n;
        }
    }

    let settings = get_map(m, "settings");
    let chain = settings
        .and_then(|s| get_arr(s, "vnext").or_else(|| get_arr(s, "servers")));
    let mut server = chain
        .and_then(|arr| arr.first())
        .and_then(Value::as_object)
        .unwrap_or(m);
    let account = get_arr(server, "users")
        .and_then(|arr| arr.first())
        .and_then(Value::as_object)
        .unwrap_or(server);

    if ty == "wg"
        && let Some(peers) = get_arr(m, "peers") {
            if peers.len() != 1 {
                return Err(GudiniError::Format("Нужен один Peer.".to_owned()));
            }
            server = peers[0]
                .as_object()
                .ok_or_else(|| GudiniError::Format("Некорректный Peer.".to_owned()))?;
        }

    let host = get_str(server, &["server", "add", "address"]);
    let port_str = get_str(server, &["port", "server_port"]);
    let port: u16 = port_str
        .parse()
        .map_err(|_| GudiniError::Format("Проверьте порт сервера.".to_owned()))?;

    let mut q = BTreeMap::new();

    if ty == "wg" || ty == "awg" {
        let awg = get_map(m, "amnezia-wg-option");
        if awg.is_some() {
            ty = "awg".to_owned();
        }
        let src = awg.unwrap_or(m);
        for &key in AWG_FIELDS {
            let v = get_str(src, &[key]);
            if !v.is_empty() {
                q.insert(key.to_owned(), v);
            }
        }
        let addr_parts: Vec<String> = [
            get_str(m, &["ip", "address", "local_address"]),
            get_str(m, &["ipv6"]),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect();
        if !addr_parts.is_empty() {
            q.insert("address".to_owned(), addr_parts.join(","));
        }
        q.insert(
            "publickey".to_owned(),
            get_str(server, &["public-key", "public_key", "peer_public_key", "publickey"]),
        );
        q.insert(
            "psk".to_owned(),
            get_str(server, &["pre-shared-key", "pre_shared_key", "presharedkey"]),
        );
        q.insert(
            "allowedips".to_owned(),
            get_str(server, &["allowed-ips", "allowed_ips", "allowedips"]),
        );
        q.insert(
            "keepalive".to_owned(),
            get_str(
                server,
                &[
                    "persistent-keepalive",
                    "persistent_keepalive_interval",
                    "persistentkeepalive",
                ],
            ),
        );
        q.insert("mtu".to_owned(), get_str(m, &["mtu"]));
        q.insert("reserved".to_owned(), get_str(server, &["reserved"]));
        let priv_key = get_str(m, &["private-key", "private_key", "privatekey"]);
        return build_link(&ty, &priv_key, &host, port, &q, &title);
    }

    let tls = get_map(m, "tls").or_else(|| stream.and_then(|s| get_map(s, "tlsSettings")));
    let reality = get_map(m, "reality-opts")
        .or_else(|| tls.and_then(|t| get_map(t, "reality")))
        .or_else(|| stream.and_then(|s| get_map(s, "realitySettings")));

    let mut security = if let Some(s) = stream {
        get_str(s, &["security"])
    } else {
        get_str(m, &["tls"])
    };

    if let Some(rel) = reality {
        if get_str(rel, &["enabled"]) != "false" {
            security = "reality".to_owned();
            q.insert(
                "pbk".to_owned(),
                get_str(rel, &["public-key", "public_key", "publicKey", "password"]),
            );
            q.insert(
                "sid".to_owned(),
                get_str(rel, &["short-id", "short_id", "shortId"]),
            );
        }
    } else if security.eq_ignore_ascii_case("true")
        || tls
            .map(|t| get_str(t, &["enabled"]).eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    {
        security = "tls".to_owned();
    } else if security.eq_ignore_ascii_case("false") {
        security = "none".to_owned();
    }

    let opts_key = format!("{network}-opts");
    let settings_key = format!("{network}Settings");
    let tr = transport
        .or_else(|| get_map(m, &opts_key))
        .or_else(|| stream.and_then(|s| get_map(s, &settings_key)));

    let mut sni = get_str(m, &["sni", "servername"]);
    if sni.is_empty()
        && let Some(src) = reality.or(tls) {
            sni = get_str(src, &["server_name", "serverName"]);
        }
    q.insert("sni".to_owned(), sni);
    q.insert("security".to_owned(), security);
    q.insert("type".to_owned(), network.clone());

    let mut fp = get_str(m, &["fp", "client-fingerprint"]);
    if fp.is_empty() {
        let utls = tls.and_then(|t| get_map(t, "utls")).or(tls);
        if let Some(u) = utls {
            fp = get_str(u, &["fingerprint"]);
        }
    }
    q.insert("fp".to_owned(), fp);
    q.insert("alpn".to_owned(), get_str(tls.unwrap_or(m), &["alpn"]));
    q.insert("path".to_owned(), get_str(tr.unwrap_or(m), &["path"]));
    let mut tr_host = get_str(tr.unwrap_or(m), &["host"]);
    if tr_host.is_empty()
        && let Some(headers) = tr.and_then(|t| get_map(t, "headers")) {
            tr_host = get_str(headers, &["Host", "host"]);
        }
    q.insert("host".to_owned(), tr_host);

    let mut svc = get_str(
        tr.unwrap_or(m),
        &["grpc-service-name", "service_name", "serviceName"],
    );
    if network == "grpc" && svc.is_empty() {
        svc = get_str(m, &["path"]);
    }
    q.insert("serviceName".to_owned(), svc);
    if let Some(t) = tr {
        q.insert("mode".to_owned(), get_str(t, &["mode"]));
    }

    let mut user = get_str(account, &["id", "uuid"]);
    match ty.as_str() {
        "vmess" => {
            q.insert("scy".to_owned(), get_str(account, &["scy", "cipher", "security"]));
            q.insert("aid".to_owned(), get_str(account, &["aid", "alterId", "alter_id"]));
        }
        "vless" => {
            q.insert("flow".to_owned(), get_str(account, &["flow"]));
            q.insert("encryption".to_owned(), get_str(account, &["encryption"]));
        }
        "ss" => {
            user = format!(
                "{}:{}",
                get_str(server, &["cipher", "method"]),
                get_str(server, &["password"])
            );
            if !get_str(server, &["plugin"]).is_empty() {
                return Err(GudiniError::Format("Плагин SS в JSON/YAML не поддерживается.".to_owned()));
            }
        }
        "hy2" => {
            user = get_str(m, &["password", "auth"]);
            if let Some(obfs) = get_map(m, "obfs") {
                q.insert("obfs".to_owned(), get_str(obfs, &["type"]));
                q.insert("obfs-password".to_owned(), get_str(obfs, &["password"]));
            } else {
                q.insert("obfs".to_owned(), get_str(m, &["obfs"]));
                q.insert("obfs-password".to_owned(), get_str(m, &["obfs-password"]));
            }
        }
        "trojan" => {
            user = get_str(server, &["password"]);
        }
        _ => {
            user = get_str(server, &["username", "user"]);
            if !user.is_empty() {
                user = format!("{}:{}", user, get_str(server, &["password", "pass"]));
            }
        }
    }

    build_link(&ty, &user, &host, port, &q, &title)
}

/// Разбирает файл WireGuard / AmneziaWG `.conf` (строго 1 секция `[Peer]`).
pub fn parse_wireguard_ini(raw: &str) -> Result<String> {
    let mut node = Map::new();
    let mut peers = 0usize;

    for line in raw.lines() {
        let text = line.split(&['#', ';'][..]).next().unwrap_or("").trim();
        if text.is_empty() || text.eq_ignore_ascii_case("[Interface]") {
            continue;
        }
        if text.eq_ignore_ascii_case("[Peer]") {
            peers += 1;
            continue;
        }
        let Some((k_raw, v_raw)) = text.split_once('=') else {
            continue;
        };
        let key = k_raw.trim().to_ascii_lowercase();
        let val = v_raw.trim();
        if key == "endpoint" {
            let endpoint = Url::parse(&format!("wg://{val}"))
                .map_err(|_| GudiniError::Format("Некорректный Endpoint в WireGuard.".to_owned()))?;
            let host = endpoint
                .host_str()
                .ok_or_else(|| GudiniError::Format("Некорректный хост Endpoint.".to_owned()))?
                .trim_matches(|c| c == '[' || c == ']');
            let port = endpoint
                .port()
                .ok_or_else(|| GudiniError::Format("Некорректный порт Endpoint.".to_owned()))?;
            node.insert("server".to_owned(), Value::String(host.to_owned()));
            node.insert("port".to_owned(), Value::Number(port.into()));
        } else if (key == "address" || key == "allowedips") && node.contains_key(&key) {
            let prev = node
                .get(&key)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            node.insert(key, Value::String(format!("{prev},{val}")));
        } else {
            node.insert(key, Value::String(val.to_owned()));
        }
    }

    if peers != 1 {
        return Err(GudiniError::Format(
            "Поддерживается конфигурация с одним Peer.".to_owned(),
        ));
    }

    let forced = if AWG_FIELDS.iter().any(|f| node.contains_key(*f)) {
        "awg"
    } else {
        "wg"
    };
    config_to_link(&node, Some(forced))
}

fn extract_structured_links(data: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let items: Vec<&Value> = match data {
        Value::Array(arr) => arr.iter().collect(),
        other => vec![other],
    };
    for obj in items {
        if let Some(s) = obj.as_str() {
            out.push(s.to_owned());
            continue;
        }
        let Some(map) = obj.as_object() else {
            continue;
        };
        let nodes = get_arr(map, "proxies")
            .or_else(|| get_arr(map, "outbounds"))
            .or_else(|| get_arr(map, "servers"));
        let endpoints = get_arr(map, "endpoints");

        if nodes.is_some() || endpoints.is_some() {
            let is_sip008 = map.contains_key("servers");
            let iter = nodes
                .into_iter()
                .flat_map(|v| v.iter())
                .chain(endpoints.into_iter().flat_map(|v| v.iter()));
            for item in iter {
                let Some(item_map) = item.as_object() else {
                    continue;
                };
                let forced = if is_sip008 { Some("ss") } else { None };
                if let Ok(link) = config_to_link(item_map, forced) {
                    out.push(link);
                }
            }
        } else {
            let forced = if map.contains_key("add") && map.contains_key("id") {
                Some("vmess")
            } else {
                None
            };
            if let Ok(link) = config_to_link(map, forced) {
                out.push(link);
            }
        }
    }
    out
}

fn has_line_prefix_ci(text: &str, prefix: &str) -> bool {
    text.lines().any(|line| {
        let t = line.trim_start();
        t.len() >= prefix.len() && t[..prefix.len()].eq_ignore_ascii_case(prefix)
    })
}

fn has_clash_proxies_key(text: &str) -> bool {
    text.lines().any(|line| {
        let t = line.trim_start();
        if let Some(rest) = t.strip_prefix("proxies") {
            rest.trim_start().starts_with(':')
        } else {
            false
        }
    })
}

/// Декодирует тело подписки или локальный файл конфигурации в список канонических URI.
pub fn decode_subscription(raw: &str, ctx: &ParseContext) -> Result<Vec<String>> {
    let mut text = raw.trim().trim_start_matches('\u{feff}').trim().to_owned();
    if text.is_empty() {
        return Err(GudiniError::Format(
            "Сервер вернул пустую подписку. Проверьте её статус у провайдера.".to_owned(),
        ));
    }
    if text.starts_with('<') {
        return Err(GudiniError::Format(
            "Сервер вернул веб-страницу. Нужна ссылка для импорта в VPN-клиент.".to_owned(),
        ));
    }
    if text.len() > MAX_SUBSCRIPTION_BYTES {
        return Err(GudiniError::Format("Подписка больше 2 МБ.".to_owned()));
    }

    if !text.contains("://") && !text.contains(':') && !text.contains('[') {
        text = decode_base64_lenient(&text)
            .map_err(|_| {
                GudiniError::Format("Не удалось прочитать подписку или Base64.".to_owned())
            })?
            .trim()
            .trim_start_matches('\u{feff}')
            .trim()
            .to_owned();
    }

    let candidates: Vec<String> = if has_line_prefix_ci(&text, "[Interface]") {
        vec![parse_wireguard_ini(&text)?]
    } else if text.starts_with('{') || text.starts_with('[') {
        let parsed: Value = serde_json::from_str(&text).map_err(|_| {
            GudiniError::Format(
                "Не удалось прочитать конфигурацию. Проверьте формат и параметры сервера.".to_owned(),
            )
        })?;
        check_depth(&parsed, 0)?;
        extract_structured_links(&parsed)
    } else if has_clash_proxies_key(&text) {
        let parsed: Value = serde_yaml_ng::from_str(&text).map_err(|_| {
            GudiniError::Format(
                "Не удалось прочитать конфигурацию. Проверьте формат и параметры сервера.".to_owned(),
            )
        })?;
        check_depth(&parsed, 0)?;
        extract_structured_links(&parsed)
    } else {
        text.split(&['\r', '\n'][..]).map(str::to_owned).collect()
    };

    let mut result = Vec::new();
    let mut seen = HashSet::new();
    for raw_link in candidates {
        if result.len() >= MAX_IMPORTED_NODES {
            break;
        }
        let Ok(canon) = canonical_link(&raw_link) else {
            continue;
        };
        if !seen.insert(canon.clone()) {
            continue;
        }
        if parse_node(&canon, ctx).is_ok() {
            result.push(canon);
        }
    }

    if result.is_empty() {
        return Err(GudiniError::Format(
            "В подписке нет поддерживаемых серверов. Проверьте формат и параметры подключения.".to_owned(),
        ));
    }
    Ok(result)
}
