//! Модульная подсистема протоколов, импорта подписок и генерации конфигов ядер
//! (`sing-box`, `xray`, `mihomo`) со 100% обратной совместимостью с GudiniVPN 1.8.3.

pub mod codegen_bridges;
pub mod codegen_singbox;
pub mod import;
pub mod uri;

use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub use codegen_bridges::{
    BridgeEndpoint, build_mihomo_wg_bridge_config, build_xray_xhttp_bridge_config,
    build_xray_xhttp_bridge_config_with_options, socks5_singbox_outbound,
};
pub use codegen_singbox::{SingBoxBuildOptions, build_singbox_config};
pub use import::{
    FetchedSubscription, MAX_IMPORTED_NODES, MAX_SUBSCRIPTION_BYTES, config_to_link,
    decode_subscription, fetch_subscription_url, is_subscription_url, parse_wireguard_ini,
};
pub use uri::{
    AWG_FIELDS, canonical_link, decode_base64_lenient, format_host_port, parse_node,
    percent_escape, percent_unescape,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProtocolKind {
    Vless,
    Vmess,
    Trojan,
    Shadowsocks,
    Hysteria2,
    WireGuard,
    AmneziaWg,
    Socks5,
    Http,
}

impl ProtocolKind {
    pub fn from_scheme(scheme: &str) -> Option<Self> {
        match scheme.to_ascii_lowercase().as_str() {
            "vless" => Some(Self::Vless),
            "vmess" => Some(Self::Vmess),
            "trojan" => Some(Self::Trojan),
            "ss" | "shadowsocks" => Some(Self::Shadowsocks),
            "hy2" | "hysteria2" => Some(Self::Hysteria2),
            "wg" | "wireguard" => Some(Self::WireGuard),
            "awg" | "amneziawg" => Some(Self::AmneziaWg),
            "socks5" | "socks" => Some(Self::Socks5),
            "http" => Some(Self::Http),
            _ => None,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Vless => "VLESS",
            Self::Vmess => "VMess",
            Self::Trojan => "Trojan",
            Self::Shadowsocks => "Shadowsocks",
            Self::Hysteria2 => "Hysteria2",
            Self::WireGuard => "WireGuard",
            Self::AmneziaWg => "AmneziaWG",
            Self::Socks5 => "SOCKS5",
            Self::Http => "HTTP",
        }
    }

    pub fn is_udp_only(self) -> bool {
        matches!(self, Self::Hysteria2 | Self::WireGuard | Self::AmneziaWg)
    }
}

/// Ключи, значения которых обязаны маскироваться в `Debug`-выводе и логах.
const SENSITIVE_KEYS: &[&str] = &[
    "uuid",
    "id",
    "password",
    "private-key",
    "private_key",
    "pre-shared-key",
    "pre_shared_key",
    "obfs-password",
    "x-hwid",
    "secret",
];

fn redact_json(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut out = Map::with_capacity(map.len());
            for (k, v) in map {
                let lower = k.to_ascii_lowercase();
                if SENSITIVE_KEYS.iter().any(|s| *s == lower) {
                    out.insert(k.clone(), Value::String("***".to_owned()));
                } else {
                    out.insert(k.clone(), redact_json(v));
                }
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(redact_json).collect()),
        other => other.clone(),
    }
}

fn mask_uri_for_debug(uri: &str) -> String {
    let Some((scheme, rest)) = uri.split_once("://") else {
        return "***".to_owned();
    };
    let (body, frag) = match rest.split_once('#') {
        Some((b, f)) => (b, Some(f)),
        None => (rest, None),
    };
    let masked_body = if let Some((_, host_and_more)) = body.rsplit_once('@') {
        let host_part = host_and_more.split('?').next().unwrap_or(host_and_more);
        if body.contains('?') {
            format!("***@{host_part}?***")
        } else {
            format!("***@{host_part}")
        }
    } else {
        "***".to_owned()
    };
    match frag {
        Some(f) => format!("{scheme}://{masked_body}#{f}"),
        None => format!("{scheme}://{masked_body}"),
    }
}

/// Спецификация локального SOCKS5-моста Xray для транспорта XHTTP / SplitHTTP.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct XhttpBridgeSpec {
    pub host: String,
    pub port: u16,
    pub uuid: String,
    pub stream_settings: Value,
}

impl fmt::Debug for XhttpBridgeSpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("XhttpBridgeSpec")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("uuid", &"***")
            .field("stream_settings", &redact_json(&self.stream_settings))
            .finish()
    }
}

/// Спецификация локального SOCKS5-моста Mihomo для WireGuard / AmneziaWG.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireGuardBridgeSpec {
    pub server: String,
    pub server_port: u16,
    pub mtu: u16,
    pub private_key: String,
    pub public_key: String,
    pub pre_shared_key: Option<String>,
    pub ip: Option<String>,
    pub ipv6: Option<String>,
    pub allowed_ips: Vec<String>,
    pub persistent_keepalive: u16,
    pub reserved: Option<Vec<u8>>,
    pub amnezia_wg_option: Option<Map<String, Value>>,
}

impl fmt::Debug for WireGuardBridgeSpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WireGuardBridgeSpec")
            .field("server", &self.server)
            .field("server_port", &self.server_port)
            .field("mtu", &self.mtu)
            .field("private_key", &"***")
            .field("public_key", &self.public_key)
            .field(
                "pre_shared_key",
                &self.pre_shared_key.as_ref().map(|_| "***"),
            )
            .field("ip", &self.ip)
            .field("ipv6", &self.ipv6)
            .field("allowed_ips", &self.allowed_ips)
            .field("persistent_keepalive", &self.persistent_keepalive)
            .field("reserved", &self.reserved)
            .field("amnezia_wg_option", &self.amnezia_wg_option)
            .finish()
    }
}

/// Итоговое описание outbound-узла для `sing-box` либо через локальный SOCKS5-мост.
#[derive(Clone, PartialEq, Eq)]
pub enum OutboundTarget {
    SingBox(Value),
    XhttpBridge {
        outbound_placeholder: Value,
        bridge: XhttpBridgeSpec,
    },
    WireGuardBridge(WireGuardBridgeSpec),
}

impl OutboundTarget {
    pub fn is_xhttp(&self) -> bool {
        matches!(self, Self::XhttpBridge { .. })
    }

    pub fn is_wireguard(&self) -> bool {
        matches!(self, Self::WireGuardBridge(_))
    }

    pub fn is_insecure_plain(&self) -> bool {
        match self {
            Self::SingBox(v) => {
                let ty = v.get("type").and_then(Value::as_str).unwrap_or("");
                matches!(ty, "vless" | "vmess" | "trojan") && v.get("tls").is_none()
            }
            _ => false,
        }
    }
}

impl fmt::Debug for OutboundTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SingBox(v) => f.debug_tuple("SingBox").field(&redact_json(v)).finish(),
            Self::XhttpBridge {
                outbound_placeholder,
                bridge,
            } => f
                .debug_struct("XhttpBridge")
                .field("outbound_placeholder", &redact_json(outbound_placeholder))
                .field("bridge", bridge)
                .finish(),
            Self::WireGuardBridge(spec) => f.debug_tuple("WireGuardBridge").field(spec).finish(),
        }
    }
}

/// Разобранный и провалидированный узел VPN.
#[derive(Clone, PartialEq, Eq)]
pub struct ParsedNode {
    pub canonical_uri: String,
    pub protocol: ProtocolKind,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub transport_label: String,
    pub favorite_key: String,
    pub outbound: OutboundTarget,
}

impl fmt::Debug for ParsedNode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ParsedNode")
            .field("canonical_uri", &mask_uri_for_debug(&self.canonical_uri))
            .field("protocol", &self.protocol)
            .field("name", &self.name)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("transport_label", &self.transport_label)
            .field("favorite_key", &self.favorite_key)
            .field("outbound", &self.outbound)
            .finish()
    }
}

/// Контекст парсинга узлов (управляет автоподстановкой `x-hwid` для XHTTP).
#[derive(Debug, Clone, Default)]
pub struct ParseContext {
    pub legacy_hwid: bool,
    pub hwid_override: Option<String>,
}

impl ParseContext {
    pub fn resolve_hwid(&self, domain: &str) -> crate::error::Result<String> {
        if let Some(custom) = &self.hwid_override {
            return Ok(custom.clone());
        }
        crate::storage::hwid_for_domain(domain)
    }
}

#[cfg(test)]
mod tests;
