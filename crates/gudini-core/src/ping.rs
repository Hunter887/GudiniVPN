//! Честный параллельный пинг серверов (Real Delay) через HTTP `204 No Content`.
//!
//! Для массового замера подписки собирается ОДИН временный мульти-инбаунд конфиг
//! на ядро (`sing-box`, и при необходимости `xray`/`mihomo` для XHTTP/AWG-узлов),
//! где каждому узлу соответствует свой локальный эфемерный порт, и все замеры
//! выполняются параллельно через `tokio` + `Semaphore`.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::Semaphore;

use crate::error::{GudiniError, Result};
use crate::protocols::{WireGuardBridgeSpec, XhttpBridgeSpec};

pub const PING_PRIMARY_HOST: &str = "www.gstatic.com";
pub const PING_FALLBACK_HOST: &str = "cp.cloudflare.com";
pub const PING_PATH: &str = "/generate_204";
pub const DEFAULT_PING_CONCURRENCY: usize = 24;
pub const WARM_RETRY_THRESHOLD_MS: u32 = 250;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum PingMode {
    Tcp = 0,
    VpnReuse = 1,
    VpnFull = 2,
}

impl PingMode {
    pub fn from_i32(value: i32) -> Self {
        match value {
            0 => Self::Tcp,
            2 => Self::VpnFull,
            _ => Self::VpnReuse,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PingResult {
    pub index: usize,
    pub latency_ms: Option<u32>,
    pub udp_only: bool,
    #[serde(default)]
    pub method: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PingBatchResponse {
    pub results: Vec<PingResult>,
    pub method: String,
    pub warning: Option<String>,
}

/// Слот батч-замера: один узел подписки -> отдельный локальный порт и тег.
#[derive(Debug, Clone)]
pub struct PingBatchSlot {
    pub index: usize,
    pub tag: String,
    pub listen_port: u16,
}

/// Генерирует ОДИН мульти-инбаунд конфиг `sing-box` для массового пинга N серверов.
/// Каждый `inbound: in-{tag}` маршрутизируется строго в свой `outbound: {tag}`.
pub fn build_singbox_ping_batch_config(
    slots: &[(PingBatchSlot, Value)],
    username: &str,
    password: &str,
) -> Result<String> {
    let mut inbounds = Vec::with_capacity(slots.len());
    let mut outbounds = Vec::with_capacity(slots.len());
    let mut rules = Vec::with_capacity(slots.len());

    for (slot, mut outbound) in slots.iter().cloned() {
        let in_tag = format!("in-{}", slot.tag);
        inbounds.push(json!({
            "type": "http",
            "tag": in_tag,
            "listen": "127.0.0.1",
            "listen_port": slot.listen_port,
            "users": [{ "username": username, "password": password }]
        }));
        if let Some(obj) = outbound.as_object_mut() {
            obj.insert("tag".to_owned(), json!(slot.tag));
        }
        outbounds.push(outbound);
        rules.push(json!({
            "inbound": [in_tag],
            "outbound": slot.tag
        }));
    }

    let root = json!({
        "log": { "disabled": true },
        "inbounds": inbounds,
        "outbounds": outbounds,
        "route": { "rules": rules }
    });
    Ok(serde_json::to_string(&root)?)
}

/// Генерирует ОДИН мульти-инбаунд конфиг `xray` для массового пинга XHTTP-узлов.
pub fn build_xray_ping_batch_config(
    slots: &[(PingBatchSlot, &XhttpBridgeSpec)],
    username: &str,
    password: &str,
) -> Result<String> {
    let mut inbounds = Vec::with_capacity(slots.len());
    let mut outbounds = Vec::with_capacity(slots.len());
    let mut rules = Vec::with_capacity(slots.len());

    for (slot, spec) in slots {
        let in_tag = format!("in-{}", slot.tag);
        inbounds.push(json!({
            "tag": in_tag,
            "listen": "127.0.0.1",
            "port": slot.listen_port,
            "protocol": "http",
            "settings": {
                "accounts": [{ "user": username, "pass": password }]
            }
        }));
        outbounds.push(json!({
            "tag": slot.tag,
            "protocol": "vless",
            "settings": {
                "vnext": [{
                    "address": spec.host,
                    "port": spec.port,
                    "users": [{ "id": spec.uuid, "encryption": "none" }]
                }]
            },
            "streamSettings": spec.stream_settings
        }));
        rules.push(json!({
            "type": "field",
            "inboundTag": [in_tag],
            "outboundTag": slot.tag
        }));
    }

    let root = json!({
        "log": { "loglevel": "none" },
        "inbounds": inbounds,
        "outbounds": outbounds,
        "routing": { "rules": rules }
    });
    Ok(serde_json::to_string(&root)?)
}

/// Генерирует ОДИН мульти-инбаунд YAML-конфиг `mihomo` для массового пинга WireGuard/AWG-узлов.
pub fn build_mihomo_ping_batch_config(
    slots: &[(PingBatchSlot, &WireGuardBridgeSpec)],
    username: &str,
    password: &str,
) -> Result<String> {
    let mut listeners = Vec::with_capacity(slots.len());
    let mut proxies = Vec::with_capacity(slots.len());

    for (slot, spec) in slots {
        let mut proxy = Map::new();
        proxy.insert("type".to_owned(), json!("wireguard"));
        proxy.insert("name".to_owned(), json!(slot.tag));
        proxy.insert("server".to_owned(), json!(spec.server));
        proxy.insert("port".to_owned(), json!(spec.server_port));
        proxy.insert("udp".to_owned(), json!(true));
        proxy.insert("mtu".to_owned(), json!(spec.mtu));
        proxy.insert("private-key".to_owned(), json!(spec.private_key));
        proxy.insert("public-key".to_owned(), json!(spec.public_key));
        proxy.insert("persistent-keepalive".to_owned(), json!(spec.persistent_keepalive));
        proxy.insert("allowed-ips".to_owned(), json!(spec.allowed_ips));
        if let Some(ip) = &spec.ip {
            proxy.insert("ip".to_owned(), json!(ip));
        }
        if let Some(ipv6) = &spec.ipv6 {
            proxy.insert("ipv6".to_owned(), json!(ipv6));
        }
        if let Some(psk) = &spec.pre_shared_key {
            proxy.insert("pre-shared-key".to_owned(), json!(psk));
        }
        if let Some(reserved) = &spec.reserved {
            proxy.insert("reserved".to_owned(), json!(reserved));
        }
        if let Some(awg) = &spec.amnezia_wg_option {
            proxy.insert("amnezia-wg-option".to_owned(), Value::Object(awg.clone()));
        }
        proxies.push(Value::Object(proxy));

        listeners.push(json!({
            "name": format!("in-{}", slot.tag),
            "type": "http",
            "listen": "127.0.0.1",
            "port": slot.listen_port,
            "proxy": slot.tag,
            "users": [{ "username": username, "password": password }]
        }));
    }

    let root = json!({
        "allow-lan": false,
        "mode": "rule",
        "log-level": "silent",
        "ipv6": true,
        "listeners": listeners,
        "proxies": proxies,
        "rules": ["MATCH,DIRECT"],
        "profile": { "store-selected": false }
    });
    serde_yaml_ng::to_string(&root)
        .map_err(|e| GudiniError::Format(format!("Ошибка YAML батча mihomo: {e}")))
}

/// TCP-замер задержки до хоста:порта (без проверки ключа/протокола).
pub async fn ping_tcp(host: &str, port: u16, timeout: Duration) -> Option<u32> {
    let target = format!("{host}:{port}");
    let start = Instant::now();
    let res = tokio::time::timeout(timeout, TcpStream::connect(&target)).await;
    match res {
        Ok(Ok(_stream)) => Some(start.elapsed().as_millis().max(1) as u32),
        _ => None,
    }
}

/// Формирует компактный TLS 1.2/1.3 `ClientHello` пакет с SNI (если `sni` — доменное имя).
pub fn build_tls_client_hello(sni: &str) -> Vec<u8> {
    let mut exts = Vec::with_capacity(96);

    // Extension: server_name (SNI) для доменных имён (не для голых IP).
    let sni_clean = sni.trim().trim_start_matches('[').trim_end_matches(']');
    if !sni_clean.is_empty() && sni_clean.parse::<std::net::IpAddr>().is_err() && sni_clean.len() <= 253 {
        let name_bytes = sni_clean.as_bytes();
        let list_len = (1 + 2 + name_bytes.len()) as u16;
        let ext_len = 2 + list_len;
        exts.extend_from_slice(&0x0000u16.to_be_bytes());
        exts.extend_from_slice(&ext_len.to_be_bytes());
        exts.extend_from_slice(&list_len.to_be_bytes());
        exts.push(0x00); // host_name
        exts.extend_from_slice(&(name_bytes.len() as u16).to_be_bytes());
        exts.extend_from_slice(name_bytes);
    }

    // Extension: supported_versions (TLS 1.3 + TLS 1.2)
    exts.extend_from_slice(&[0x00, 0x2b, 0x00, 0x05, 0x04, 0x03, 0x04, 0x03, 0x03]);
    // Extension: supported_groups (x25519, secp256r1)
    exts.extend_from_slice(&[0x00, 0x0a, 0x00, 0x06, 0x00, 0x04, 0x00, 0x1d, 0x00, 0x17]);
    // Extension: signature_algorithms
    exts.extend_from_slice(&[
        0x00, 0x0d, 0x00, 0x08, 0x00, 0x06, 0x04, 0x03, 0x08, 0x04, 0x04, 0x01,
    ]);
    // Extension: ec_point_formats
    exts.extend_from_slice(&[0x00, 0x0b, 0x00, 0x02, 0x01, 0x00]);

    let mut body = Vec::with_capacity(64 + exts.len());
    body.extend_from_slice(&[0x03, 0x03]); // legacy_version = TLS 1.2
    let rand = uuid::Uuid::new_v4();
    body.extend_from_slice(rand.as_bytes());
    body.extend_from_slice(rand.as_bytes()); // 32 bytes random
    body.push(0x00); // session_id length = 0
    // cipher_suites (TLS 1.3 + modern TLS 1.2)
    let suites: &[u8] = &[
        0x13, 0x01, 0x13, 0x02, 0x13, 0x03, 0xc0, 0x2b, 0xc0, 0x2f, 0xcc, 0xa9, 0xcc, 0xa8,
    ];
    body.extend_from_slice(&(suites.len() as u16).to_be_bytes());
    body.extend_from_slice(suites);
    body.extend_from_slice(&[0x01, 0x00]); // compression_methods = [null]
    body.extend_from_slice(&(exts.len() as u16).to_be_bytes());
    body.extend_from_slice(&exts);

    let mut handshake = Vec::with_capacity(4 + body.len());
    handshake.push(0x01); // ClientHello
    let bl = body.len() as u32;
    handshake.push(((bl >> 16) & 0xff) as u8);
    handshake.push(((bl >> 8) & 0xff) as u8);
    handshake.push((bl & 0xff) as u8);
    handshake.extend_from_slice(&body);

    let mut record = Vec::with_capacity(5 + handshake.len());
    record.extend_from_slice(&[0x16, 0x03, 0x01]); // Handshake, TLS 1.0 record layer
    record.extend_from_slice(&(handshake.len() as u16).to_be_bytes());
    record.extend_from_slice(&handshake);
    record
}

/// Честный TLS ServerHello пинг: сначала завершает TCP handshake (пропуская локальный SYN-ACK
/// стороннего TUN-драйвера), затем замеряет реальный сетевой раундтрип отправки `ClientHello`
/// с `SNI` и получения первого ответного байта от удалённого сервера.
pub async fn ping_tls_handshake(
    host: &str,
    port: u16,
    sni: Option<&str>,
    timeout: Duration,
) -> Option<u32> {
    let target = format!("{host}:{port}");
    let fut = async {
        let mut stream = TcpStream::connect(&target).await.ok()?;
        let _ = stream.set_nodelay(true);
        let hello = build_tls_client_hello(sni.unwrap_or(host));
        let start = Instant::now();
        stream.write_all(&hello).await.ok()?;
        stream.flush().await.ok()?;
        let mut buf = [0u8; 64];
        let n = stream.read(&mut buf).await.ok()?;
        if n == 0 {
            return None;
        }
        Some(start.elapsed().as_millis().max(1) as u32)
    };
    tokio::time::timeout(timeout, fut).await.ok().flatten()
}

/// Проверяет, что заголовок HTTP-ответа начинается со статуса `expected_code` (например, `204`).
pub fn is_expected_http_status(header: &str, expected_code: u16) -> bool {
    let Some(first_line) = header.lines().next() else {
        return false;
    };
    let mut parts = first_line.split_whitespace();
    let Some(version) = parts.next() else {
        return false;
    };
    let Some(code) = parts.next() else {
        return false;
    };
    (version == "HTTP/1.1" || version == "HTTP/1.0") && code == expected_code.to_string()
}

/// Сырой HTTP/1.1 `GET /generate_204` поверх TCP с проверкой статуса `204 No Content`.
/// Используется для честного замера без лишнего оверхеда и в тестах с локальным mock-сервером.
pub async fn probe_http_204_direct(
    addr: SocketAddr,
    host_header: &str,
    path: &str,
    timeout: Duration,
) -> Option<u32> {
    let fut = async {
        let mut stream = TcpStream::connect(addr).await.ok()?;
        let _ = stream.set_nodelay(true);
        let req = format!(
            "GET {path} HTTP/1.1\r\nHost: {host_header}\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n"
        );
        let start = Instant::now();
        stream.write_all(req.as_bytes()).await.ok()?;
        stream.flush().await.ok()?;

        let mut buf = [0u8; 512];
        let mut collected = Vec::with_capacity(512);
        loop {
            let n = stream.read(&mut buf).await.ok()?;
            if n == 0 {
                break;
            }
            collected.extend_from_slice(&buf[..n]);
            if collected.windows(4).any(|w| w == b"\r\n\r\n") || collected.len() >= 4096 {
                break;
            }
        }
        let header = String::from_utf8_lossy(&collected);
        if is_expected_http_status(&header, 204) {
            Some(start.elapsed().as_millis().max(1) as u32)
        } else {
            None
        }
    };

    tokio::time::timeout(timeout, fut).await.ok().flatten()
}

/// Логика надёжного замера: primary (`www.gstatic.com`), фоллбэк (`cp.cloudflare.com`),
/// повторный тёплый замер при задержке выше 250 мс.
pub async fn reliable_probe<F, Fut>(mut sample: F) -> Option<u32>
where
    F: FnMut(&'static str) -> Fut,
    Fut: std::future::Future<Output = Option<u32>>,
{
    let mut host = PING_PRIMARY_HOST;
    let mut ms = sample(host).await;
    if ms.is_none() {
        host = PING_FALLBACK_HOST;
        ms = sample(host).await;
    }
    if let Some(first) = ms
        && first > WARM_RETRY_THRESHOLD_MS
            && let Some(warm) = sample(host).await {
                return Some(first.min(warm));
            }
    ms
}

/// Выполняет реальный HTTPS `GET /generate_204` через локальный HTTP-прокси батч-ядра.
pub async fn probe_via_http_proxy(
    proxy_port: u16,
    auth: Option<(&str, &str)>,
    mode: PingMode,
    timeout: Duration,
) -> Option<u32> {
    let proxy_url = format!("http://127.0.0.1:{proxy_port}");
    let mut proxy = reqwest::Proxy::all(&proxy_url).ok()?;
    if let Some((user, pass)) = auth {
        proxy = proxy.basic_auth(user, pass);
    }

    let pool_idle = if mode == PingMode::VpnReuse { 1 } else { 0 };
    let client = reqwest::Client::builder()
        .proxy(proxy)
        .timeout(timeout)
        .pool_max_idle_per_host(pool_idle)
        .build()
        .ok()?;

    let send_once = |url: &str| {
        let mut req = client.get(url).header("Cache-Control", "no-cache");
        if mode == PingMode::VpnFull {
            req = req.header("Connection", "close");
        }
        req.send()
    };

    reliable_probe(|host| {
        let url = format!("https://{host}{PING_PATH}");
        async move {
            if mode == PingMode::VpnReuse {
                let warm = send_once(&url).await.ok()?;
                if warm.status().as_u16() != 204 {
                    return None;
                }
                // Дочитываем тело ответа, чтобы соединение вернулось в keep-alive пул.
                let _ = warm.bytes().await;
            }
            let start = Instant::now();
            let resp = send_once(&url).await.ok()?;
            if resp.status().as_u16() == 204 {
                let _ = resp.bytes().await;
                Some(start.elapsed().as_millis().max(1) as u32)
            } else {
                None
            }
        }
    })
    .await
}

/// Параллельно выполняет список асинхронных пинг-задач с ограничением через `Semaphore`.
pub async fn run_parallel_with_limit<T, F, Fut>(
    items: Vec<T>,
    concurrency: usize,
    worker: F,
) -> Vec<PingResult>
where
    T: Send + 'static,
    F: Fn(T) -> Fut + Send + Sync + 'static,
    Fut: std::future::Future<Output = PingResult> + Send + 'static,
{
    let sem = Arc::new(Semaphore::new(concurrency.max(1)));
    let worker = Arc::new(worker);
    let mut handles = Vec::with_capacity(items.len());

    for item in items {
        let permit_sem = Arc::clone(&sem);
        let w = Arc::clone(&worker);
        handles.push(tokio::spawn(async move {
            let _permit = permit_sem.acquire_owned().await.ok();
            w(item).await
        }));
    }

    let mut results = Vec::with_capacity(handles.len());
    for handle in handles {
        if let Ok(res) = handle.await {
            results.push(res);
        }
    }
    results.sort_by_key(|r| r.index);
    results
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::net::TcpListener;

    #[test]
    fn http_status_204_strict_check() {
        assert!(is_expected_http_status("HTTP/1.1 204 No Content\r\n\r\n", 204));
        assert!(!is_expected_http_status("HTTP/1.1 200 OK\r\n\r\n", 204));
        assert!(!is_expected_http_status("HTTP/1.1 302 Found\r\n\r\n", 204));
        assert!(!is_expected_http_status("HTTP/1.1 502 Bad Gateway\r\n\r\n", 204));
    }

    #[test]
    fn singbox_ping_batch_puts_all_nodes_into_one_config() {
        let slots = vec![
            (
                PingBatchSlot {
                    index: 0,
                    tag: "n0".to_owned(),
                    listen_port: 20001,
                },
                json!({ "type": "trojan", "server": "a.example.org", "server_port": 443, "password": "p1" }),
            ),
            (
                PingBatchSlot {
                    index: 1,
                    tag: "n1".to_owned(),
                    listen_port: 20002,
                },
                json!({ "type": "trojan", "server": "b.example.org", "server_port": 443, "password": "p2" }),
            ),
        ];
        let cfg = build_singbox_ping_batch_config(&slots, "gudini", "secret").expect("batch json");
        let parsed: Value = serde_json::from_str(&cfg).expect("json");
        assert_eq!(parsed["inbounds"].as_array().expect("in").len(), 2);
        assert_eq!(parsed["outbounds"].as_array().expect("out").len(), 2);
        assert_eq!(parsed["route"]["rules"].as_array().expect("rules").len(), 2);
        assert_eq!(parsed["route"]["rules"][0]["inbound"][0], "in-n0");
        assert_eq!(parsed["route"]["rules"][0]["outbound"], "n0");
        assert_eq!(parsed["route"]["rules"][1]["outbound"], "n1");
    }

    #[tokio::test]
    async fn real_delay_probe_against_local_mock_204_and_non_204() {
        // Mock 1: возвращает HTTP/1.1 204 No Content
        let ok_listener = TcpListener::bind("127.0.0.1:0").await.expect("bind ok");
        let ok_addr = ok_listener.local_addr().expect("addr ok");
        tokio::spawn(async move {
            if let Ok((mut socket, _)) = ok_listener.accept().await {
                let mut buf = [0u8; 512];
                let _ = socket.read(&mut buf).await;
                let _ = socket
                    .write_all(b"HTTP/1.1 204 No Content\r\nContent-Length: 0\r\n\r\n")
                    .await;
            }
        });

        let ms = probe_http_204_direct(ok_addr, PING_PRIMARY_HOST, PING_PATH, Duration::from_secs(2))
            .await;
        assert!(ms.is_some(), "expected Some(ms) for HTTP 204");

        // Mock 2: возвращает HTTP/1.1 200 OK (должен быть отклонён)
        let bad_listener = TcpListener::bind("127.0.0.1:0").await.expect("bind bad");
        let bad_addr = bad_listener.local_addr().expect("addr bad");
        tokio::spawn(async move {
            if let Ok((mut socket, _)) = bad_listener.accept().await {
                let mut buf = [0u8; 512];
                let _ = socket.read(&mut buf).await;
                let _ = socket
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok")
                    .await;
            }
        });
        assert!(
            probe_http_204_direct(bad_addr, PING_PRIMARY_HOST, PING_PATH, Duration::from_secs(2))
                .await
                .is_none()
        );
    }

    #[tokio::test]
    async fn reliable_probe_fallbacks_and_warms() {
        let calls = AtomicUsize::new(0);
        let fallback_ms = reliable_probe(|host| {
            let n = calls.fetch_add(1, Ordering::SeqCst);
            async move {
                if n == 0 {
                    None
                } else if host == PING_FALLBACK_HOST {
                    Some(54)
                } else {
                    None
                }
            }
        })
        .await;
        assert_eq!(fallback_ms, Some(54));

        let warm_calls = AtomicUsize::new(0);
        let warmed = reliable_probe(|_| {
            let n = warm_calls.fetch_add(1, Ordering::SeqCst);
            async move { Some(if n == 0 { 380 } else { 172 }) }
        })
        .await;
        assert_eq!(warmed, Some(172));
    }
}
