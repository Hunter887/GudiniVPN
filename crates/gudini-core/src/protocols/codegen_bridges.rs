//! Генерация stdin-конфигураций локальных SOCKS5-мостов для:
//! - `xray.exe` (`xhttp` / `splithttp`, `luma:<secret>`)
//! - `mihomo.exe` (`wireguard` / `amneziawg`, `gudini:<secret>`)

use std::net::IpAddr;

use serde_json::{Map, Value, json};

use crate::error::Result;
use crate::protocols::{WireGuardBridgeSpec, XhttpBridgeSpec};

#[derive(Debug, Clone)]
pub struct BridgeEndpoint {
    pub tag: String,
    pub listen_port: u16,
    pub username: String,
    pub password: String,
    pub server_ip: IpAddr,
}

/// Создаёт `socks` outbound в конфиге `sing-box`, указывающий на локальный мост.
pub fn socks5_singbox_outbound(tag: &str, port: u16, username: &str, password: &str) -> Value {
    json!({
        "type": "socks",
        "tag": tag,
        "server": "127.0.0.1",
        "server_port": port,
        "version": "5",
        "username": username,
        "password": password
    })
}

/// Генерирует JSON-конфиг для `xray run -config stdin:` (один или несколько XHTTP-мостов).
pub fn build_xray_xhttp_bridge_config(entries: &[(BridgeEndpoint, &XhttpBridgeSpec)]) -> Result<String> {
    build_xray_xhttp_bridge_config_with_options(entries, false)
}

/// Генерирует JSON-конфиг для `xray run -config stdin:` с опциональной TLS Fragmentation против ТСПУ/DPI.
pub fn build_xray_xhttp_bridge_config_with_options(
    entries: &[(BridgeEndpoint, &XhttpBridgeSpec)],
    tls_fragment: bool,
) -> Result<String> {
    let mut inbounds = Vec::with_capacity(entries.len());
    let mut outbounds = Vec::with_capacity(entries.len() + usize::from(tls_fragment));
    let mut rules = Vec::with_capacity(entries.len());

    for (endpoint, spec) in entries {
        let in_tag = format!("in-{}", endpoint.tag);
        let mut stream_settings = spec.stream_settings.clone();
        if tls_fragment
            && let Some(ss) = stream_settings.as_object_mut() {
                let sockopt = ss
                    .entry("sockopt".to_owned())
                    .or_insert_with(|| json!({}));
                if let Some(so) = sockopt.as_object_mut() {
                    so.insert("dialerProxy".to_owned(), json!("fragment"));
                }
            }
        inbounds.push(json!({
            "tag": in_tag,
            "listen": "127.0.0.1",
            "port": endpoint.listen_port,
            "protocol": "socks",
            "settings": {
                "auth": "password",
                "accounts": [{
                    "user": endpoint.username,
                    "pass": endpoint.password
                }],
                "udp": true,
                "ip": "127.0.0.1"
            }
        }));
        outbounds.push(json!({
            "tag": endpoint.tag,
            "protocol": "vless",
            "settings": {
                "address": endpoint.server_ip.to_string(),
                "port": spec.port,
                "id": spec.uuid,
                "encryption": "none"
            },
            "streamSettings": stream_settings
        }));
        rules.push(json!({
            "type": "field",
            "inboundTag": [in_tag],
            "outboundTag": endpoint.tag
        }));
    }

    if tls_fragment {
        outbounds.push(json!({
            "tag": "fragment",
            "protocol": "freedom",
            "settings": {
                "fragment": {
                    "packets": "tlshello",
                    "length": "10-50",
                    "interval": "5-15"
                }
            }
        }));
    }

    let root = json!({
        "log": { "loglevel": "warning" },
        "inbounds": inbounds,
        "outbounds": outbounds,
        "routing": { "rules": rules }
    });
    Ok(serde_json::to_string(&root)?)
}

/// Генерирует YAML-конфиг для `mihomo -d . -f -` (WireGuard / AmneziaWG мост).
pub fn build_mihomo_wg_bridge_config(
    endpoint: &BridgeEndpoint,
    spec: &WireGuardBridgeSpec,
    bind_interface: Option<&str>,
) -> Result<String> {
    let mut proxy = Map::new();
    proxy.insert("type".to_owned(), json!("wireguard"));
    proxy.insert("name".to_owned(), json!("awg-node"));
    proxy.insert("server".to_owned(), json!(endpoint.server_ip.to_string()));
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
    if let Some(iface) = bind_interface
        && !iface.is_empty() {
            proxy.insert("interface-name".to_owned(), json!(iface));
        }

    let root = json!({
        "socks-port": endpoint.listen_port,
        "bind-address": "127.0.0.1",
        "allow-lan": false,
        "authentication": [format!("{}:{}", endpoint.username, endpoint.password)],
        "mode": "rule",
        "log-level": "silent",
        "ipv6": true,
        "proxies": [Value::Object(proxy)],
        "rules": ["MATCH,awg-node"],
        "profile": { "store-selected": false }
    });

    serde_yaml_ng::to_string(&root)
        .map_err(|e| crate::error::GudiniError::Format(format!("Ошибка сериализации YAML mihomo: {e}")))
}
