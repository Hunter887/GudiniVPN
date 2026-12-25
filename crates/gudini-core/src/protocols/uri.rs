//! Канонический парсинг и сериализация URI-схем (`vless`, `vmess`, `trojan`, `ss`,
//! `hy2`, `wg`/`awg`, `socks5`/`http`), включая XHTTP/SplitHTTP `extra` JSON и `x-hwid`.

use std::collections::BTreeMap;
use std::net::IpAddr;

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64_STANDARD};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use serde_json::{Map, Value, json};
use url::Url;
use uuid::Uuid;

use crate::error::{GudiniError, Result};
use crate::protocols::import::config_to_link;
use crate::protocols::{
    OutboundTarget, ParseContext, ParsedNode, ProtocolKind, WireGuardBridgeSpec, XhttpBridgeSpec,
};
use crate::storage::favorite_key;

/// Максимальная длина одной URI-ссылки (как в `legacy/Protocols.cs`).
pub const MAX_URI_LEN: usize = 16_384;

/// Поля расширения AmneziaWG (1-в-1 с `legacy/Protocols.cs`).
pub const AWG_FIELDS: &[&str] = &[
    "jc", "jmin", "jmax", "s1", "s2", "s3", "s4", "h1", "h2", "h3", "h4", "i1", "i2", "i3", "i4",
    "i5", "j1", "j2", "j3", "itime", "version",
];

const SS_METHODS: &[&str] = &[
    "aes-128-gcm",
    "aes-192-gcm",
    "aes-256-gcm",
    "chacha20-ietf-poly1305",
    "xchacha20-ietf-poly1305",
    "2022-blake3-aes-128-gcm",
    "2022-blake3-aes-256-gcm",
    "2022-blake3-chacha20-poly1305",
];

/// Набор символов RFC 3986 unreserved (`A-Z a-z 0-9 - _ . ~`), аналог C# `Uri.EscapeDataString`.
const ESCAPE_SET: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');

pub fn percent_escape(value: &str) -> String {
    utf8_percent_encode(value, ESCAPE_SET).to_string()
}

pub fn percent_unescape(value: &str) -> String {
    percent_decode_str(value).decode_utf8_lossy().into_owned()
}

/// Декодирует Base64 с поддержкой URL-safe (`-`, `_`), пробелов/переносов и отсутствующего `=`.
pub fn decode_base64_lenient(value: &str) -> Result<String> {
    let mut normalized: String = value
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| match c {
            '-' => '+',
            '_' => '/',
            other => other,
        })
        .collect();
    let rem = normalized.len() % 4;
    if rem != 0 {
        for _ in 0..(4 - rem) {
            normalized.push('=');
        }
    }
    let bytes = BASE64_STANDARD
        .decode(normalized.as_bytes())
        .map_err(|_| GudiniError::InvalidUri("Не удалось декодировать Base64.".to_owned()))?;
    String::from_utf8(bytes)
        .map_err(|_| GudiniError::InvalidUri("Декодированный Base64 не является UTF-8.".to_owned()))
}

fn validate_host(host: &str) -> Result<String> {
    let clean = host.trim().trim_matches(|c| c == '[' || c == ']');
    if clean.is_empty() || clean.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(GudiniError::InvalidUri("Проверьте сервер и порт.".to_owned()));
    }
    if clean.parse::<IpAddr>().is_ok() {
        return Ok(clean.to_owned());
    }
    if Url::parse(&format!("http://{clean}")).is_err() {
        return Err(GudiniError::InvalidUri("Проверьте сервер и порт.".to_owned()));
    }
    Ok(clean.to_owned())
}

pub fn format_host_port(host: &str, port: u16) -> Result<String> {
    if port == 0 {
        return Err(GudiniError::InvalidUri("Проверьте сервер и порт.".to_owned()));
    }
    let clean = validate_host(host)?;
    if clean.contains(':') {
        Ok(format!("[{clean}]:{port}"))
    } else {
        Ok(format!("{clean}:{port}"))
    }
}

/// Собирает каноническую URI-ссылку (`Link()` из `legacy/Protocols.cs`).
pub fn build_link(
    scheme: &str,
    user: &str,
    host: &str,
    port: u16,
    query: &BTreeMap<String, String>,
    title: &str,
) -> Result<String> {
    let user_part = if user.is_empty() {
        String::new()
    } else {
        format!("{}@", percent_escape(user))
    };
    let host_port = format_host_port(host, port)?;
    let query_str = query
        .iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(k, v)| format!("{}={}", percent_escape(k), percent_escape(v)))
        .collect::<Vec<_>>()
        .join("&");
    Ok(format!(
        "{scheme}://{user_part}{host_port}?{query_str}#{}",
        percent_escape(title)
    ))
}

/// Извлекает хост без квадратных скобок для IPv6 (`u.DnsSafeHost` в .NET).
fn url_dns_host(url: &Url) -> Result<String> {
    let host = url
        .host_str()
        .ok_or_else(|| GudiniError::InvalidUri("Проверьте адрес сервера и порт.".to_owned()))?;
    Ok(host.trim_matches(|c| c == '[' || c == ']').to_owned())
}

/// Возвращает первый непустой query-параметр (без учёта регистра имени ключа).
fn pick_query<'a>(pairs: &'a [(String, String)], names: &[&str]) -> &'a str {
    for name in names {
        for (k, v) in pairs {
            if k.eq_ignore_ascii_case(name) && !v.is_empty() {
                return v.as_str();
            }
        }
    }
    ""
}

fn find_query<'a>(pairs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    pairs
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

fn parse_query_pairs(url: &Url) -> Vec<(String, String)> {
    // Используем percent_decode без замены `+` на пробел там, где это важно для base64,
    // но для стандартных query-параметров `+` в URL часто означает пробел — используем `query_pairs`.
    url.query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect()
}

fn parse_number(value: &str, fallback: i64, min: i64, max: i64) -> Result<i64> {
    if value.is_empty() {
        return Ok(fallback);
    }
    let parsed: i64 = value
        .parse()
        .map_err(|_| GudiniError::Format("Проверьте числовой параметр подключения.".to_owned()))?;
    if parsed < min || parsed > max {
        return Err(GudiniError::Format(
            "Проверьте числовой параметр подключения.".to_owned(),
        ));
    }
    Ok(parsed)
}

fn csv_list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Проверяет 32-байтный ненулевой ключ WireGuard/AmneziaWG в Base64 (с поддержкой URL-safe).
pub fn validate_wg_key(value: &str) -> Result<String> {
    let mut normalized: String = value
        .trim()
        .replace('-', "+")
        .replace('_', "/");
    if normalized.len() < 44 {
        normalized.push_str(&"=".repeat(44 - normalized.len()));
    }
    let bytes = BASE64_STANDARD
        .decode(normalized.as_bytes())
        .map_err(|_| GudiniError::Format("Проверьте ключ WireGuard.".to_owned()))?;
    if bytes.len() != 32 || bytes.iter().all(|&b| b == 0) {
        return Err(GudiniError::Format("Проверьте ключ WireGuard.".to_owned()));
    }
    Ok(BASE64_STANDARD.encode(bytes))
}

fn is_valid_reality_pbk(pbk: &str) -> bool {
    let bytes = pbk.as_bytes();
    let core_len = if bytes.last() == Some(&b'=') {
        bytes.len().saturating_sub(1)
    } else {
        bytes.len()
    };
    core_len == 43
        && bytes[..43]
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-')
}

fn is_valid_reality_sid(sid: &str) -> bool {
    if sid.is_empty() {
        return true;
    }
    sid.len().is_multiple_of(2) && sid.len() <= 16 && sid.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Приводит ссылку к каноническому виду (`CanonicalLink()` из `legacy/Protocols.cs`).
pub fn canonical_link(raw: &str) -> Result<String> {
    let s = raw.trim();
    let pos = s
        .find("://")
        .ok_or_else(|| GudiniError::InvalidUri("Проверьте формат ссылки.".to_owned()))?;
    if pos == 0 || pos > 12 || s.len() > MAX_URI_LEN {
        return Err(GudiniError::InvalidUri("Проверьте формат ссылки.".to_owned()));
    }
    let scheme = s[..pos].to_ascii_lowercase();
    let rest = &s[pos + 3..];
    let proto = ProtocolKind::from_scheme(&scheme)
        .ok_or_else(|| GudiniError::InvalidUri("Неизвестный протокол.".to_owned()))?;

    let (mut body, name) = match rest.split_once('#') {
        Some((b, f)) => (b.to_owned(), percent_unescape(f)),
        None => (rest.to_owned(), String::new()),
    };

    if proto == ProtocolKind::Vmess && !body.contains('@') {
        let decoded = decode_base64_lenient(&body)?;
        let vm_val: Value = serde_json::from_str(&decoded)?;
        let map = vm_val
            .as_object()
            .ok_or_else(|| GudiniError::InvalidUri("Некорректный JSON VMess.".to_owned()))?;
        return config_to_link(map, Some("vmess"));
    }

    if proto == ProtocolKind::Shadowsocks {
        let (addr_part, query_part) = match body.split_once('?') {
            Some((a, q)) => (a, Some(q)),
            None => (body.as_str(), None),
        };
        let mut addr = addr_part.trim_end_matches('/').to_owned();
        if !addr.contains('@') {
            addr = decode_base64_lenient(addr_part)?;
        }
        let at = addr
            .rfind('@')
            .ok_or_else(|| GudiniError::InvalidUri("Нет адреса Shadowsocks.".to_owned()))?;
        let mut auth = percent_unescape(&addr[..at]);
        if !auth.contains(':') {
            auth = decode_base64_lenient(&auth)?;
        }
        body = match query_part {
            Some(q) => format!("{}@{}?{q}", percent_escape(&auth), &addr[at + 1..]),
            None => format!("{}@{}", percent_escape(&auth), &addr[at + 1..]),
        };
    }

    if matches!(proto, ProtocolKind::WireGuard | ProtocolKind::AmneziaWg) {
        if let Some(at) = body.find('@') {
            let user_escaped = percent_escape(&percent_unescape(&body[..at]));
            body = format!("{user_escaped}{}", &body[at..]);
        }
        body = body.replace('+', "%2B");
    }

    if body.chars().any(char::is_whitespace) {
        return Err(GudiniError::InvalidUri(
            "Проверьте адрес сервера и порт.".to_owned(),
        ));
    }

    let rebuilt = if name.is_empty() {
        format!("{scheme}://{body}")
    } else {
        format!("{scheme}://{body}#{}", percent_escape(&name))
    };

    if rebuilt.len() > MAX_URI_LEN {
        return Err(GudiniError::InvalidUri("Ссылка превышает допустимую длину.".to_owned()));
    }

    let parsed = Url::parse(&rebuilt)
        .map_err(|_| GudiniError::InvalidUri("Проверьте адрес сервера и порт.".to_owned()))?;
    if parsed.host_str().is_none() || parsed.port().is_none() {
        return Err(GudiniError::InvalidUri(
            "Проверьте адрес сервера и порт.".to_owned(),
        ));
    }
    Ok(rebuilt)
}

/// Разбирает одну ссылку и формирует `ParsedNode` с `OutboundTarget` и `favorite_key`.
pub fn parse_node(raw: &str, ctx: &ParseContext) -> Result<ParsedNode> {
    let canonical = canonical_link(raw)?;
    let url = Url::parse(&canonical)
        .map_err(|_| GudiniError::InvalidUri("Проверьте адрес сервера и порт.".to_owned()))?;
    let scheme = url.scheme().to_ascii_lowercase();
    let proto = ProtocolKind::from_scheme(&scheme)
        .ok_or_else(|| GudiniError::InvalidUri("Неизвестный протокол.".to_owned()))?;
    let host = url_dns_host(&url)?;
    let port = url
        .port()
        .ok_or_else(|| GudiniError::InvalidUri("Не указан порт сервера.".to_owned()))?;
    let name = url
        .fragment()
        .map(percent_unescape)
        .unwrap_or_default();
    let user = if let Some(pass) = url.password() {
        format!(
            "{}:{}",
            percent_unescape(url.username()),
            percent_unescape(pass)
        )
    } else {
        percent_unescape(url.username())
    };
    let pairs = parse_query_pairs(&url);
    let fav_key = favorite_key(&canonical)?;

    let (outbound, transport_label) = match proto {
        ProtocolKind::Vless => parse_vless(&url, &host, port, &user, &pairs, ctx)?,
        ProtocolKind::WireGuard | ProtocolKind::AmneziaWg => {
            parse_wireguard(proto, &host, port, &user, &pairs)?
        }
        ProtocolKind::Shadowsocks => parse_shadowsocks(&host, port, &user, &pairs)?,
        ProtocolKind::Socks5 | ProtocolKind::Http => {
            parse_proxy(proto, &url, &host, port, &user, &pairs)?
        }
        ProtocolKind::Vmess | ProtocolKind::Trojan | ProtocolKind::Hysteria2 => {
            parse_tls_family(proto, &host, port, &user, &pairs)?
        }
    };

    Ok(ParsedNode {
        canonical_uri: canonical,
        protocol: proto,
        name,
        host,
        port,
        transport_label,
        favorite_key: fav_key,
        outbound,
    })
}

fn parse_vless(
    url: &Url,
    host: &str,
    port: u16,
    user: &str,
    pairs: &[(String, String)],
    ctx: &ParseContext,
) -> Result<(OutboundTarget, String)> {
    let id = Uuid::parse_str(user)
        .ok()
        .filter(|u| !u.is_nil())
        .ok_or_else(|| GudiniError::Format("Не найден корректный UUID в ссылке.".to_owned()))?;

    let transport = {
        let t = pick_query(pairs, &["type"]).to_ascii_lowercase();
        if t.is_empty() {
            "tcp".to_owned()
        } else {
            t
        }
    };
    let sec = {
        let s = pick_query(pairs, &["security"]).to_ascii_lowercase();
        if s.is_empty() {
            "none".to_owned()
        } else {
            s
        }
    };
    if !matches!(sec.as_str(), "none" | "tls" | "reality") {
        return Err(GudiniError::Format("Этот режим защиты не поддерживается.".to_owned()));
    }
    let encryption = pick_query(pairs, &["encryption"]);
    if !encryption.is_empty() && encryption != "none" {
        return Err(GudiniError::Format(
            "Поддерживается VLESS с encryption=none.".to_owned(),
        ));
    }
    let header_type = pick_query(pairs, &["headerType"]);
    if !header_type.is_empty() && header_type != "none" {
        return Err(GudiniError::Format(
            "Маскировка заголовков TCP не поддерживается.".to_owned(),
        ));
    }

    let flow = pick_query(pairs, &["flow"]);
    if !flow.is_empty() && flow != "xtls-rprx-vision" {
        return Err(GudiniError::Format(
            "Поддерживается только flow xtls-rprx-vision.".to_owned(),
        ));
    }

    let authority = if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };
    let label = format!(
        "{authority}   ·   {} / {}",
        transport.to_ascii_uppercase(),
        sec.to_ascii_uppercase()
    );

    // XHTTP / SplitHTTP -> локальный мост Xray.
    if transport == "xhttp" || transport == "splithttp" {
        let bridge = build_xhttp_spec(host, port, &id.to_string(), &sec, flow, pairs, ctx)?;
        let placeholder = json!({
            "type": "vless",
            "tag": "vpn",
            "server": host,
            "server_port": port,
            "uuid": id.to_string()
        });
        return Ok((
            OutboundTarget::XhttpBridge {
                outbound_placeholder: placeholder,
                bridge,
            },
            label,
        ));
    }

    let _ = url;
    let mut outbound = Map::new();
    outbound.insert("type".to_owned(), json!("vless"));
    outbound.insert("tag".to_owned(), json!("vpn"));
    outbound.insert("server".to_owned(), json!(host));
    outbound.insert("server_port".to_owned(), json!(port));
    outbound.insert("uuid".to_owned(), json!(id.to_string()));
    if !flow.is_empty() {
        outbound.insert("flow".to_owned(), json!(flow));
    }

    if sec != "none" {
        let sni = {
            let s = pick_query(pairs, &["sni"]);
            if s.is_empty() { host } else { s }
        };
        let mut tls = Map::new();
        tls.insert("enabled".to_owned(), json!(true));
        tls.insert("server_name".to_owned(), json!(sni));
        let mut fp = pick_query(pairs, &["fp"]).to_owned();
        if sec == "reality" {
            let pbk = pick_query(pairs, &["pbk"]);
            let sid = pick_query(pairs, &["sid"]);
            if !is_valid_reality_pbk(pbk) {
                return Err(GudiniError::Format(
                    "Проверьте публичный ключ REALITY (pbk).".to_owned(),
                ));
            }
            if !is_valid_reality_sid(sid) {
                return Err(GudiniError::Format(
                    "Некорректный short ID REALITY.".to_owned(),
                ));
            }
            tls.insert(
                "reality".to_owned(),
                json!({
                    "enabled": true,
                    "public_key": pbk.trim_end_matches('='),
                    "short_id": sid
                }),
            );
            if fp.is_empty() || fp == "none" {
                fp = "chrome".to_owned();
            }
        }
        if !fp.is_empty() && fp != "none" {
            tls.insert("utls".to_owned(), json!({ "enabled": true, "fingerprint": fp }));
        }
        let alpn = pick_query(pairs, &["alpn"]);
        if !alpn.is_empty() {
            tls.insert("alpn".to_owned(), json!(csv_list(alpn)));
        }
        outbound.insert("tls".to_owned(), Value::Object(tls));
    }

    apply_transport(&mut outbound, &transport, pairs, false)?;
    Ok((OutboundTarget::SingBox(Value::Object(outbound)), label))
}

fn build_xhttp_spec(
    host: &str,
    port: u16,
    id: &str,
    sec: &str,
    flow: &str,
    pairs: &[(String, String)],
    ctx: &ParseContext,
) -> Result<XhttpBridgeSpec> {
    if sec == "none" {
        return Err(GudiniError::Format(
            "Для XHTTP используйте ссылку с TLS или REALITY.".to_owned(),
        ));
    }
    let mode = {
        let m = pick_query(pairs, &["mode"]);
        if m.is_empty() { "auto" } else { m }
    };
    if !matches!(mode, "auto" | "packet-up" | "stream-up" | "stream-one") {
        return Err(GudiniError::Format("Неизвестный режим XHTTP.".to_owned()));
    }
    if !flow.is_empty() {
        return Err(GudiniError::Format(
            "Для XHTTP нужна ссылка без flow Vision.".to_owned(),
        ));
    }

    let path = {
        let p = pick_query(pairs, &["path"]);
        if p.is_empty() { "/" } else { p }
    };
    let sni = {
        let s = pick_query(pairs, &["sni"]);
        if s.is_empty() { host } else { s }
    };
    let xhost_header = {
        let h = pick_query(pairs, &["host"]);
        if h.is_empty() { sni } else { h }
    };

    let mut extra = Map::new();
    let extra_raw = pick_query(pairs, &["extra"]);
    if !extra_raw.trim().is_empty() {
        let parsed: Value = serde_json::from_str(extra_raw)
            .map_err(|_| GudiniError::Format("Ошибка JSON в параметре extra.".to_owned()))?;
        let obj = parsed
            .as_object()
            .ok_or_else(|| GudiniError::Format("Ошибка JSON в параметре extra.".to_owned()))?;
        if obj.contains_key("downloadSettings") {
            return Err(GudiniError::Format(
                "Отдельный канал downloadSettings пока не поддерживается.".to_owned(),
            ));
        }
        extra = obj.clone();
    }

    let mut headers = match extra.get("headers") {
        None => Map::new(),
        Some(Value::Object(m)) => m.clone(),
        Some(_) => {
            return Err(GudiniError::Format("Ошибка headers в extra.".to_owned()));
        }
    };

    let hwid_field = headers
        .keys()
        .find(|k| k.eq_ignore_ascii_case("x-hwid"))
        .cloned();
    let marker = hwid_field
        .as_deref()
        .and_then(|k| headers.get(k))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    let hint = pick_query(pairs, &["hwid", "x-hwid"]).to_ascii_lowercase();
    let template_marker = hwid_field.is_some()
        && matches!(marker.as_str(), "" | "auto" | "{hwid}" | "$hwid" | "{{hwid}}");

    if ctx.legacy_hwid || matches!(hint.as_str(), "1" | "true" | "auto") || template_marker {
        let hwid = ctx.resolve_hwid(host)?;
        headers.insert(
            hwid_field.unwrap_or_else(|| "x-hwid".to_owned()),
            Value::String(hwid),
        );
        extra.insert("headers".to_owned(), Value::Object(headers));
    }

    let mut xhttp_settings = Map::new();
    xhttp_settings.insert("path".to_owned(), json!(path));
    xhttp_settings.insert("host".to_owned(), json!(xhost_header));
    xhttp_settings.insert("mode".to_owned(), json!(mode));
    if !extra.is_empty() {
        xhttp_settings.insert("extra".to_owned(), Value::Object(extra));
    }

    let mut stream = Map::new();
    stream.insert("network".to_owned(), json!("xhttp"));
    stream.insert("security".to_owned(), json!(sec));
    stream.insert("xhttpSettings".to_owned(), Value::Object(xhttp_settings));

    let fp = {
        let f = pick_query(pairs, &["fp"]);
        if f.is_empty() { "chrome" } else { f }
    };
    if sec == "tls" {
        let mut tls = Map::new();
        tls.insert("serverName".to_owned(), json!(sni));
        tls.insert("fingerprint".to_owned(), json!(fp));
        let alpn = pick_query(pairs, &["alpn"]);
        if !alpn.is_empty() {
            tls.insert("alpn".to_owned(), json!(csv_list(alpn)));
        }
        stream.insert("tlsSettings".to_owned(), Value::Object(tls));
    } else if sec == "reality" {
        let pbk = pick_query(pairs, &["pbk"]);
        if !is_valid_reality_pbk(pbk) {
            return Err(GudiniError::Format(
                "Проверьте публичный ключ REALITY (pbk).".to_owned(),
            ));
        }
        let sid = pick_query(pairs, &["sid"]);
        if !is_valid_reality_sid(sid) {
            return Err(GudiniError::Format(
                "Некорректный short ID REALITY.".to_owned(),
            ));
        }
        let spx = {
            let s = pick_query(pairs, &["spx"]);
            if s.is_empty() { "/" } else { s }
        };
        stream.insert(
            "realitySettings".to_owned(),
            json!({
                "serverName": sni,
                "fingerprint": fp,
                "password": pbk,
                "shortId": sid,
                "spiderX": spx
            }),
        );
    }

    Ok(XhttpBridgeSpec {
        host: host.to_owned(),
        port,
        uuid: id.to_owned(),
        stream_settings: Value::Object(stream),
    })
}

fn parse_shadowsocks(
    host: &str,
    port: u16,
    user: &str,
    pairs: &[(String, String)],
) -> Result<(OutboundTarget, String)> {
    let (method_raw, password) = user
        .split_once(':')
        .ok_or_else(|| GudiniError::Format("Нет пароля Shadowsocks.".to_owned()))?;
    if method_raw.is_empty() || password.is_empty() {
        return Err(GudiniError::Format("Нет пароля Shadowsocks.".to_owned()));
    }
    let mut method = method_raw.to_ascii_lowercase();
    if method == "chacha20-poly1305" {
        method = "chacha20-ietf-poly1305".to_owned();
    }
    if !SS_METHODS.contains(&method.as_str()) {
        return Err(GudiniError::Format(
            "Метод Shadowsocks не поддерживается.".to_owned(),
        ));
    }

    let mut outbound = Map::new();
    outbound.insert("type".to_owned(), json!("shadowsocks"));
    outbound.insert("tag".to_owned(), json!("vpn"));
    outbound.insert("server".to_owned(), json!(host));
    outbound.insert("server_port".to_owned(), json!(port));
    outbound.insert("method".to_owned(), json!(method));
    outbound.insert("password".to_owned(), json!(password));

    let plugin = pick_query(pairs, &["plugin"]);
    if !plugin.is_empty() {
        let (plugin_name, plugin_opts) = match plugin.split_once(';') {
            Some((n, o)) => (n, o),
            None => (plugin, ""),
        };
        if plugin_name != "obfs-local" && plugin_name != "v2ray-plugin" {
            return Err(GudiniError::Format(
                "Плагин Shadowsocks не поддерживается.".to_owned(),
            ));
        }
        outbound.insert("plugin".to_owned(), json!(plugin_name));
        outbound.insert("plugin_opts".to_owned(), json!(plugin_opts));
    }

    Ok((
        OutboundTarget::SingBox(Value::Object(outbound)),
        "Shadowsocks · TCP".to_owned(),
    ))
}

fn parse_proxy(
    proto: ProtocolKind,
    url: &Url,
    host: &str,
    port: u16,
    user: &str,
    pairs: &[(String, String)],
) -> Result<(OutboundTarget, String)> {
    let sec = pick_query(pairs, &["security", "tls"]).to_ascii_lowercase();
    let path_ok = url.path().is_empty() || url.path() == "/";
    if !matches!(sec.as_str(), "" | "none" | "false" | "0") || !path_ok {
        return Err(GudiniError::Format(
            "Нужен адрес обычного прокси без пути и TLS.".to_owned(),
        ));
    }

    let mut outbound = Map::new();
    outbound.insert("tag".to_owned(), json!("vpn"));
    outbound.insert("server".to_owned(), json!(host));
    outbound.insert("server_port".to_owned(), json!(port));
    outbound.insert(
        "type".to_owned(),
        json!(if proto == ProtocolKind::Http { "http" } else { "socks" }),
    );
    if proto == ProtocolKind::Socks5 {
        outbound.insert("version".to_owned(), json!("5"));
    }
    if !user.is_empty() {
        let (login, pass) = user
            .split_once(':')
            .ok_or_else(|| GudiniError::Format("Укажите логин и пароль прокси.".to_owned()))?;
        outbound.insert("username".to_owned(), json!(login));
        outbound.insert("password".to_owned(), json!(pass));
    }

    let transport = {
        let t = pick_query(pairs, &["type", "network"]).to_ascii_lowercase();
        if t.is_empty() || t == "raw" {
            "TCP".to_owned()
        } else {
            t.to_ascii_uppercase()
        }
    };
    Ok((
        OutboundTarget::SingBox(Value::Object(outbound)),
        format!("{} · {transport}", proto.display_name()),
    ))
}

fn parse_tls_family(
    proto: ProtocolKind,
    host: &str,
    port: u16,
    user: &str,
    pairs: &[(String, String)],
) -> Result<(OutboundTarget, String)> {
    let transport = {
        let t = pick_query(pairs, &["type", "network"]).to_ascii_lowercase();
        if t.is_empty() || t == "raw" {
            "tcp".to_owned()
        } else {
            t
        }
    };
    let hy = proto == ProtocolKind::Hysteria2;
    let label = if hy {
        "Hysteria2 · QUIC".to_owned()
    } else {
        format!("{} · {}", proto.display_name(), transport.to_ascii_uppercase())
    };

    let mut outbound = Map::new();
    outbound.insert("tag".to_owned(), json!("vpn"));
    outbound.insert("server".to_owned(), json!(host));
    outbound.insert("server_port".to_owned(), json!(port));
    outbound.insert(
        "type".to_owned(),
        json!(match proto {
            ProtocolKind::Hysteria2 => "hysteria2",
            ProtocolKind::Trojan => "trojan",
            ProtocolKind::Vmess => "vmess",
            _ => unreachable!(),
        }),
    );

    if proto == ProtocolKind::Vmess {
        let id = Uuid::parse_str(user)
            .ok()
            .filter(|u| !u.is_nil())
            .ok_or_else(|| GudiniError::Format("Проверьте UUID VMess.".to_owned()))?;
        let aid = parse_number(pick_query(pairs, &["aid", "alterId"]), 0, 0, 65535)?;
        let cipher = {
            let c = pick_query(pairs, &["scy", "cipher"]);
            if c.is_empty() { "auto" } else { c }
        };
        outbound.insert("uuid".to_owned(), json!(id.to_string()));
        outbound.insert("alter_id".to_owned(), json!(aid));
        outbound.insert("security".to_owned(), json!(cipher));
    } else {
        if user.is_empty() {
            return Err(GudiniError::Format("Не указан пароль.".to_owned()));
        }
        outbound.insert("password".to_owned(), json!(user));
    }

    let mut sec = pick_query(pairs, &["security", "tls"]).to_ascii_lowercase();
    if sec == "true" || sec == "1" || hy || (sec.is_empty() && proto == ProtocolKind::Trojan) {
        sec = "tls".to_owned();
    }
    if sec == "tls" || sec == "reality" {
        let sni = {
            let s = pick_query(pairs, &["sni", "peer", "serverName", "host"]);
            if s.is_empty() { host } else { s }
        };
        let mut tls = Map::new();
        tls.insert("enabled".to_owned(), json!(true));
        tls.insert("server_name".to_owned(), json!(sni));
        if let Some(alpn) = find_query(pairs, "alpn") {
            tls.insert("alpn".to_owned(), json!(csv_list(alpn)));
        }
        if !hy {
            let fp_opt = find_query(pairs, "fp");
            if matches!(fp_opt, Some(fp) if fp != "none" && !fp.is_empty()) || sec == "reality" {
                let fp = fp_opt
                    .filter(|f| !f.is_empty() && *f != "none")
                    .unwrap_or("chrome");
                tls.insert("utls".to_owned(), json!({ "enabled": true, "fingerprint": fp }));
            }
        }
        if sec == "reality" {
            let pbk = pick_query(pairs, &["pbk"]);
            if pbk.is_empty() {
                return Err(GudiniError::Format("Нет ключа REALITY.".to_owned()));
            }
            let sid = pick_query(pairs, &["sid"]);
            tls.insert(
                "reality".to_owned(),
                json!({
                    "enabled": true,
                    "public_key": pbk.trim_end_matches('='),
                    "short_id": sid
                }),
            );
        }
        outbound.insert("tls".to_owned(), Value::Object(tls));
    } else if !matches!(sec.as_str(), "" | "none" | "false" | "0") {
        return Err(GudiniError::Format("Неизвестный тип TLS.".to_owned()));
    }

    if hy {
        let obfs = pick_query(pairs, &["obfs"]);
        if !obfs.is_empty() {
            let pass = pick_query(pairs, &["obfs-password", "obfsPassword"]);
            if obfs != "salamander" || pass.is_empty() {
                return Err(GudiniError::Format("Проверьте obfs Hysteria2.".to_owned()));
            }
            outbound.insert(
                "obfs".to_owned(),
                json!({ "type": "salamander", "password": pass }),
            );
        }
        if !pick_query(pairs, &["mport"]).is_empty() {
            return Err(GudiniError::Format(
                "Диапазон портов Hysteria2 не поддерживается.".to_owned(),
            ));
        }
        return Ok((OutboundTarget::SingBox(Value::Object(outbound)), label));
    }

    apply_transport(&mut outbound, &transport, pairs, true)?;
    Ok((OutboundTarget::SingBox(Value::Object(outbound)), label))
}

fn apply_transport(
    outbound: &mut Map<String, Value>,
    transport: &str,
    pairs: &[(String, String)],
    grpc_fallback_path: bool,
) -> Result<()> {
    let path = {
        let p = pick_query(pairs, &["path"]);
        if p.is_empty() { "/" } else { p }
    };
    let host = pick_query(pairs, &["host"]);
    match transport {
        "ws" => {
            let mut ws = Map::new();
            ws.insert("type".to_owned(), json!("ws"));
            ws.insert("path".to_owned(), json!(path));
            if !host.is_empty() {
                ws.insert("headers".to_owned(), json!({ "Host": host }));
            }
            outbound.insert("transport".to_owned(), Value::Object(ws));
        }
        "grpc" => {
            let service_name = if grpc_fallback_path {
                pick_query(pairs, &["serviceName", "path"])
            } else {
                pick_query(pairs, &["serviceName"])
            };
            outbound.insert(
                "transport".to_owned(),
                json!({ "type": "grpc", "service_name": service_name }),
            );
        }
        "httpupgrade" => {
            outbound.insert(
                "transport".to_owned(),
                json!({ "type": "httpupgrade", "path": path, "host": host }),
            );
        }
        "http" | "h2" => {
            let hosts: Vec<String> = if host.is_empty() {
                vec![String::new()]
            } else {
                csv_list(host)
            };
            outbound.insert(
                "transport".to_owned(),
                json!({ "type": "http", "path": path, "host": hosts }),
            );
        }
        "tcp" | "raw" => {}
        _ => {
            return Err(GudiniError::Format(
                "Этот транспорт не поддерживается. Доступны XHTTP, TCP, WS, gRPC, HTTP и HTTPUpgrade.".to_owned(),
            ));
        }
    }
    Ok(())
}

fn parse_wireguard(
    proto: ProtocolKind,
    host: &str,
    port: u16,
    user: &str,
    pairs: &[(String, String)],
) -> Result<(OutboundTarget, String)> {
    let priv_raw = if !user.is_empty() {
        user
    } else {
        pick_query(pairs, &["privatekey", "private-key"])
    };
    let pub_raw = pick_query(pairs, &["publickey", "public-key", "peerpublickey", "pbk"]);
    let private_key = validate_wg_key(priv_raw)?;
    let public_key = validate_wg_key(pub_raw)?;
    let psk_raw = pick_query(pairs, &["presharedkey", "pre-shared-key", "psk"]);
    let pre_shared_key = if psk_raw.is_empty() {
        None
    } else {
        Some(validate_wg_key(psk_raw)?)
    };

    let local = csv_list(pick_query(pairs, &["address", "ip", "local_address"]));
    if local.is_empty() {
        return Err(GudiniError::Format(
            "Нужен адрес интерфейса WireGuard.".to_owned(),
        ));
    }
    let mut ip_v4 = None;
    let mut ip_v6 = None;
    for entry in &local {
        let (addr_str, prefix_opt) = match entry.split_once('/') {
            Some((a, p)) => (a, Some(p)),
            None => (entry.as_str(), None),
        };
        let addr: IpAddr = addr_str
            .parse()
            .map_err(|_| GudiniError::Format("Проверьте адрес интерфейса.".to_owned()))?;
        let max_bits = match addr {
            IpAddr::V4(_) => 32,
            IpAddr::V6(_) => 128,
        };
        if let Some(p) = prefix_opt {
            let _ = parse_number(p, max_bits, 0, max_bits)?;
        }
        match addr {
            IpAddr::V4(v4) => ip_v4 = Some(v4.to_string()),
            IpAddr::V6(v6) => ip_v6 = Some(v6.to_string()),
        }
    }

    let mut allowed = csv_list(pick_query(pairs, &["allowedips", "allowed-ips"]));
    if allowed.is_empty() {
        allowed = vec!["0.0.0.0/0".to_owned(), "::/0".to_owned()];
    }
    for net in &allowed {
        let mut rule = crate::config::RouteRule {
            kind: "cidr".to_owned(),
            target: net.clone(),
            action: "vpn".to_owned(),
            title: None,
            server: None,
        };
        crate::config::normalize_and_validate_rule(&mut rule)?;
    }

    let mtu = parse_number(pick_query(pairs, &["mtu"]), 1280, 576, 9000)? as u16;
    let keepalive = parse_number(
        pick_query(pairs, &["persistentkeepalive", "keepalive"]),
        0,
        0,
        65535,
    )? as u16;
    let reserved_strs = csv_list(pick_query(pairs, &["reserved"]));
    let reserved = if reserved_strs.is_empty() {
        None
    } else if reserved_strs.len() == 3 {
        let mut bytes = Vec::with_capacity(3);
        for s in reserved_strs {
            bytes.push(parse_number(&s, 0, 0, 255)? as u8);
        }
        Some(bytes)
    } else {
        return Err(GudiniError::Format("Нужны три байта reserved.".to_owned()));
    };

    let has_awg_fields = AWG_FIELDS.iter().any(|f| find_query(pairs, f).is_some());
    let is_awg = proto == ProtocolKind::AmneziaWg || has_awg_fields;
    let amnezia_wg_option = if is_awg {
        let mut opts = Map::new();
        for &field in AWG_FIELDS {
            let val = pick_query(pairs, &[field]);
            if val.is_empty() {
                continue;
            }
            let is_numeric = matches!(
                field,
                "jc" | "jmin" | "jmax" | "s1" | "s2" | "s3" | "s4" | "itime" | "version"
            );
            if is_numeric {
                let max = match field {
                    "jc" => 128,
                    "itime" => 60000,
                    _ => 65535,
                };
                opts.insert(field.to_owned(), json!(parse_number(val, 0, 0, max)?));
            } else {
                if val.len() > 2048 || val.chars().any(char::is_control) {
                    return Err(GudiniError::Format(
                        "Проверьте параметры AmneziaWG.".to_owned(),
                    ));
                }
                opts.insert(field.to_owned(), json!(val));
            }
        }
        if opts.is_empty() {
            return Err(GudiniError::Format(
                "Не указаны параметры AmneziaWG.".to_owned(),
            ));
        }
        Some(opts)
    } else {
        None
    };

    let label = if is_awg {
        "AmneziaWG · UDP".to_owned()
    } else {
        "WireGuard · UDP".to_owned()
    };

    Ok((
        OutboundTarget::WireGuardBridge(WireGuardBridgeSpec {
            server: host.to_owned(),
            server_port: port,
            mtu,
            private_key,
            public_key,
            pre_shared_key,
            ip: ip_v4,
            ipv6: ip_v6,
            allowed_ips: allowed,
            persistent_keepalive: keepalive,
            reserved,
            amnezia_wg_option,
        }),
        label,
    ))
}
