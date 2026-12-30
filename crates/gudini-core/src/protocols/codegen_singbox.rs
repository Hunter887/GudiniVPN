//! Сборка полного JSON-конфига `sing-box` 1.14.9, 1-в-1 совместимого с
//! `legacy/Network.cs`, `legacy/Rules.cs`, `legacy/RuleDialog.cs` и `legacy/Misc.cs`.

use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use std::path::PathBuf;

use serde_json::{Map, Value, json};

use crate::config::{
    NetworkOptions, RULE_KINDS, RouteProfile, RouteRule, builtin_bundle_domains,
};
use crate::error::Result;

pub const DEFAULT_MIXED_PORT: u16 = 7897;
pub const TUN_INTERFACE_NAME: &str = "Gudini";
pub const TUN_IPV4_CIDR: &str = "172.29.235.1/30";
pub const TUN_IPV6_CIDR: &str = "fdac:4041:77::1/126";

const AI_DOMAINS: &[&str] = &[
    "gemini.google.com",
    "aistudio.google.com",
    "makersuite.google.com",
    "generativelanguage.googleapis.com",
    "alkalimakersuite-pa.clients6.google.com",
    "cloudcode-pa.googleapis.com",
    "daily-cloudcode-pa.sandbox.googleapis.com",
    "autopush-cloudcode-pa.sandbox.googleapis.com",
    "antigravity.google",
    "ai.google.dev",
    "deepmind.google",
    "labs.google",
    "notebooklm.google.com",
    "aisandbox-pa.googleapis.com",
    "chatgpt.com",
    "openai.com",
    "oaistatic.com",
    "oaiusercontent.com",
    "claude.ai",
    "anthropic.com",
    "cursor.sh",
    "cursorapi.com",
];

fn apply_anti_dpi_to_outbound(obj: &mut Map<String, Value>, net: &NetworkOptions) {
    let kind = obj.get("type").and_then(Value::as_str).unwrap_or("");
    if !matches!(kind, "vless" | "vmess" | "trojan") {
        return;
    }
    if net.TlsFragment
        && let Some(tls_obj) = obj.get_mut("tls").and_then(Value::as_object_mut)
            && tls_obj.get("enabled").and_then(Value::as_bool) == Some(true) {
                tls_obj.insert("fragment".to_owned(), json!(true));
                tls_obj.insert("fragment_fallback_delay".to_owned(), json!("500ms"));
            }
    if !net.UtlsFingerprint.is_empty()
        && let Some(tls_obj) = obj.get_mut("tls").and_then(Value::as_object_mut)
            && tls_obj.get("enabled").and_then(Value::as_bool) == Some(true) {
                tls_obj.insert(
                    "utls".to_owned(),
                    json!({
                        "enabled": true,
                        "fingerprint": net.UtlsFingerprint
                    }),
                );
            }
    let is_vision = obj.get("flow").and_then(Value::as_str) == Some("xtls-rprx-vision");
    if net.Mux && !is_vision {
        obj.insert(
            "multiplex".to_owned(),
            json!({
                "enabled": true,
                "protocol": "smux",
                "max_connections": 4,
                "min_streams": 4,
                "padding": true
            }),
        );
    }
}

#[derive(Debug, Clone)]
pub struct SingBoxBuildOptions {
    pub network: NetworkOptions,
    pub route_profile: RouteProfile,
    pub mixed_port: u16,
    pub server_ip: Option<IpAddr>,
    pub physical_adapter: Option<String>,
    pub remote_fallback: u8,
    pub lan_addresses: Vec<String>,
    pub own_exe_path: Option<String>,
    pub geo_dir: PathBuf,
    pub clash_api: Option<(u16, String)>,
    /// Дополнительные outbounds, привязанные к правилам: `(server_favorite_key, outbound_json)`.
    pub extra_outbounds: Vec<(String, Value)>,
    /// Выделенный outbound для Gemini / AI Studio / Antigravity / Claude / ChatGPT.
    pub ai_outbound: Option<Value>,
    /// IP-адреса серверов мостов (XHTTP / WG), которые нужно исключить из TUN для защиты от петли.
    pub route_exclude_ips: Vec<IpAddr>,
}

impl Default for SingBoxBuildOptions {
    fn default() -> Self {
        Self {
            network: NetworkOptions::default(),
            route_profile: RouteProfile::default(),
            mixed_port: DEFAULT_MIXED_PORT,
            server_ip: None,
            physical_adapter: None,
            remote_fallback: 0,
            lan_addresses: Vec::new(),
            own_exe_path: None,
            geo_dir: PathBuf::from("Geo"),
            clash_api: None,
            extra_outbounds: Vec::new(),
            ai_outbound: None,
            route_exclude_ips: Vec::new(),
        }
    }
}

fn server_prefix(ip: IpAddr) -> String {
    match ip {
        IpAddr::V4(_) => format!("{ip}/32"),
        IpAddr::V6(_) => format!("{ip}/128"),
    }
}

fn resolver_order(net: &NetworkOptions) -> Vec<i32> {
    if net.Resolver == 4 {
        return vec![4];
    }
    let mut order = Vec::new();
    if net.Resolver != 0 {
        order.push(net.Resolver);
    }
    if net.Ru {
        order.push(3);
    }
    order.push(1);
    order.push(2);
    if net.Resolver == 0 {
        order.push(4);
    }
    let mut seen = HashSet::new();
    order.retain(|x| seen.insert(*x));
    order
}

fn is_geo(rule: &RouteRule) -> bool {
    rule.kind == "geosite" || rule.kind == "geoip"
}

fn geo_tag(rule: &RouteRule) -> String {
    format!("{}-{}", rule.kind, rule.target)
}

fn rule_field(kind: &str) -> &'static str {
    match kind {
        "app" => "process_path",
        "process" => "process_name",
        "cidr" => "ip_cidr",
        "keyword" => "domain_keyword",
        "geoip" | "geosite" => "rule_set",
        _ => "domain_suffix",
    }
}

/// Генерирует полный JSON-конфиг `sing-box`, совместимый с `sing-box.exe` 1.14.9.
pub fn build_singbox_config(mut primary_outbound: Value, opts: &SingBoxBuildOptions) -> Result<String> {
    let mut net = opts.network.clone();
    net.normalize();

    let mut inbounds: Vec<Value> = Vec::new();
    let mut rules: Vec<Value> = Vec::new();
    let mut bypass_hosts: Vec<String> = Vec::new();

    if opts.remote_fallback != 0
        && let Some(ip) = opts.server_ip {
            bypass_hosts.push(server_prefix(ip));
        }
    for &ip in &opts.route_exclude_ips {
        let prefix = server_prefix(ip);
        if !bypass_hosts.contains(&prefix) {
            bypass_hosts.push(prefix);
        }
    }

    if net.Tun {
        let mut tun = Map::new();
        tun.insert("type".to_owned(), json!("tun"));
        tun.insert("tag".to_owned(), json!("tun"));
        tun.insert("interface_name".to_owned(), json!(TUN_INTERFACE_NAME));
        tun.insert("address".to_owned(), json!([TUN_IPV4_CIDR, TUN_IPV6_CIDR]));
        tun.insert("auto_route".to_owned(), json!(true));
        tun.insert("strict_route".to_owned(), json!(true));
        tun.insert(
            "stack".to_owned(),
            json!(if opts.remote_fallback == 0 {
                "mixed"
            } else {
                "system"
            }),
        );
        tun.insert(
            "mtu".to_owned(),
            json!(if opts.remote_fallback == 0 {
                1400
            } else {
                1280
            }),
        );
        if !bypass_hosts.is_empty() {
            tun.insert("route_exclude_address".to_owned(), json!(bypass_hosts));
        }
        inbounds.push(Value::Object(tun));
    }

    inbounds.push(json!({
        "type": "mixed",
        "tag": "local",
        "listen": "127.0.0.1",
        "listen_port": opts.mixed_port
    }));

    if net.Lan {
        let mut unique_lan = Vec::new();
        for addr in &opts.lan_addresses {
            if !unique_lan.contains(addr) {
                unique_lan.push(addr.clone());
            }
        }
        for (idx, addr) in unique_lan.iter().enumerate() {
            let tag = format!("lan{idx}");
            inbounds.push(json!({
                "type": "mixed",
                "tag": tag,
                "listen": addr,
                "listen_port": opts.mixed_port
            }));
            rules.push(json!({
                "type": "logical",
                "mode": "and",
                "rules": [
                    { "inbound": tag },
                    { "source_ip_cidr": ["10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16"], "invert": true }
                ],
                "action": "reject"
            }));
        }
    }

    // Обновление адреса, интерфейса и Anti-DPI параметров основного outbound.
    if let Some(obj) = primary_outbound.as_object_mut() {
        obj.entry("tag".to_owned()).or_insert_with(|| json!("vpn"));
        if let Some(ip) = opts.server_ip {
            obj.insert("server".to_owned(), json!(ip.to_string()));
        }
        if opts.remote_fallback == 0
            && obj.get("type").and_then(Value::as_str) != Some("socks")
            && let Some(iface) = &opts.physical_adapter
                && !iface.is_empty() {
                    obj.insert("bind_interface".to_owned(), json!(iface));
                }
        apply_anti_dpi_to_outbound(obj, &net);
    }

    let mut outbounds: Vec<Value> = vec![primary_outbound];
    let mut ai_tag = "vpn";
    if net.Ai
        && let Some(mut ai_out) = opts.ai_outbound.clone() {
            if let Some(obj) = ai_out.as_object_mut() {
                obj.insert("tag".to_owned(), json!("ai"));
                if net.Tun && opts.remote_fallback == 0
                    && let Some(iface) = &opts.physical_adapter
                        && !iface.is_empty()
                            && obj.get("type").and_then(Value::as_str) != Some("socks")
                        {
                            obj.entry("bind_interface".to_owned())
                                .or_insert_with(|| json!(iface));
                        }
                apply_anti_dpi_to_outbound(obj, &net);
            }
            outbounds.push(ai_out);
            ai_tag = "ai";
        }
    let mut extra_tags: HashMap<String, String> = HashMap::new();
    let custom_tun = net.Tun && opts.route_profile.custom;

    if custom_tun {
        for (server_key, mut extra) in opts.extra_outbounds.iter().cloned() {
            let tag = extra
                .get("tag")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .unwrap_or_else(|| format!("rule-{}", extra_tags.len()));
            if let Some(obj) = extra.as_object_mut() {
                obj.insert("tag".to_owned(), json!(tag));
                if let Some(iface) = &opts.physical_adapter
                    && !iface.is_empty() && obj.get("type").and_then(Value::as_str) != Some("socks") {
                        obj.entry("bind_interface".to_owned())
                            .or_insert_with(|| json!(iface));
                    }
            }
            extra_tags.insert(server_key, tag);
            outbounds.push(extra);
        }
    }

    if net.Tun {
        rules.push(json!({
            "inbound": "tun",
            "port": 53,
            "action": "hijack-dns"
        }));
        if net.StrictShield {
            // Блокируем прямые DoT-запросы браузеров/ОС на 853 порт в обход нашего DNS-роутера.
            rules.push(json!({
                "inbound": "tun",
                "port": 853,
                "action": "reject"
            }));
            // Защита от WebRTC STUN-утечек вне туннеля.
            if net.Kill {
                rules.push(json!({
                    "inbound": "tun",
                    "network": "udp",
                    "port": [3478, 19302],
                    "action": "reject"
                }));
            } else {
                rules.push(json!({
                    "inbound": "tun",
                    "network": "udp",
                    "port": [3478, 19302],
                    "action": "route",
                    "outbound": "vpn"
                }));
            }
        }
    }

    if net.Ru || net.Ai || custom_tun {
        rules.push(json!({
            "action": "sniff",
            "sniffer": ["http", "tls", "quic"],
            "timeout": "350ms"
        }));
    }

    // Принудительная маршрутизация Gemini / AI Studio / Antigravity / Claude / ChatGPT ДО direct_default.
    if net.Ai {
        rules.push(json!({
            "domain_suffix": AI_DOMAINS,
            "action": "resolve",
            "server": "ai",
            "strategy": "ipv4_only"
        }));
        rules.push(json!({
            "domain_suffix": AI_DOMAINS,
            "action": "route",
            "outbound": ai_tag
        }));
    }

    let mut rule_sets: Vec<Value> = Vec::new();
    if custom_tun {
        // Защита health-check самого Gudini от обхода туннеля при `directDefault = true`.
        if let Some(exe) = &opts.own_exe_path
            && !exe.is_empty() {
                rules.push(json!({
                    "inbound": "tun",
                    "process_path": [exe],
                    "domain": ["www.gstatic.com", "cp.cloudflare.com"],
                    "action": "route",
                    "outbound": "vpn"
                }));
            }

        let mut need_bypass = false;
        let mut add_rule = |action: &str, field: Option<&str>, values: Option<Vec<String>>, tag: &str| {
            let reject = action == "block" || (action == "direct" && net.Kill);
            let mut r = Map::new();
            r.insert("inbound".to_owned(), json!("tun"));
            r.insert("action".to_owned(), json!(if reject { "reject" } else { "route" }));
            if let (Some(f), Some(v)) = (field, values) {
                r.insert(f.to_owned(), json!(v));
            }
            if !reject {
                let outbound = if action == "direct" {
                    need_bypass = true;
                    "bypass"
                } else {
                    tag
                };
                r.insert("outbound".to_owned(), json!(outbound));
            }
            rules.push(Value::Object(r));
        };

        for &kind in RULE_KINDS {
            for entry in opts.route_profile.entries.iter().filter(|e| e.kind == kind) {
                let values = if kind == "set" {
                    builtin_bundle_domains(&entry.target)
                        .map(|slice| slice.iter().map(|s| (*s).to_owned()).collect())
                        .unwrap_or_default()
                } else if is_geo(entry) {
                    vec![geo_tag(entry)]
                } else {
                    vec![entry.target.clone()]
                };
                let tag = if entry.action == "vpn" {
                    entry
                        .server
                        .as_ref()
                        .and_then(|s| extra_tags.get(s))
                        .map(String::as_str)
                        .unwrap_or("vpn")
                } else {
                    "vpn"
                };
                add_rule(&entry.action, Some(rule_field(kind)), Some(values), tag);
            }
        }

        if opts.route_profile.ru_vpn == opts.route_profile.direct_default {
            let action = if opts.route_profile.ru_vpn {
                "vpn"
            } else {
                "direct"
            };
            add_rule(
                action,
                Some("domain_suffix"),
                Some(vec!["ru".to_owned(), "xn--p1ai".to_owned(), "su".to_owned()]),
                "vpn",
            );
        }

        if opts.route_profile.direct_default {
            add_rule("direct", None, None, "vpn");
        }

        if need_bypass {
            outbounds.push(json!({ "type": "direct", "tag": "bypass" }));
        }

        for entry in opts.route_profile.entries.iter().filter(|e| is_geo(e)) {
            let tag = geo_tag(entry);
            let path = opts.geo_dir.join(format!("{tag}.srs"));
            rule_sets.push(json!({
                "type": "local",
                "format": "binary",
                "tag": tag,
                "path": path.to_string_lossy()
            }));
        }
    }

    // DNS-блок
    let mut provider = if opts.remote_fallback == 0 {
        resolver_order(&net).into_iter().next().unwrap_or(1)
    } else {
        i32::from(opts.remote_fallback)
    };
    if provider == 4 {
        provider = 1;
    }
    let (dns_server, dns_sni) = match provider {
        2 => ("8.8.8.8", "dns.google"),
        3 => ("77.88.8.8", "common.dot.dns.yandex.net"),
        _ => ("1.1.1.1", "cloudflare-dns.com"),
    };

    let mut dns_servers = vec![
        json!({
            "type": "https",
            "tag": "remote",
            "server": dns_server,
            "tls": { "enabled": true, "server_name": dns_sni },
            "detour": "vpn"
        }),
        json!({
            "type": "local",
            "tag": "bootstrap"
        }),
    ];
    let mut dns_rules = Vec::new();
    if net.Ai {
        // Форсированный DoH IPv4 без client_subnet (ECS) через ai_tag — защита от Region not supported.
        dns_servers.push(json!({
            "type": "https",
            "tag": "ai",
            "server": "8.8.8.8",
            "tls": { "enabled": true, "server_name": "dns.google" },
            "detour": ai_tag
        }));
        dns_rules.push(json!({
            "domain_suffix": AI_DOMAINS,
            "action": "route",
            "server": "ai",
            "strategy": "ipv4_only"
        }));
    }

    let mut dns_root = Map::new();
    dns_root.insert("servers".to_owned(), Value::Array(dns_servers));
    dns_root.insert("rules".to_owned(), Value::Array(dns_rules));
    dns_root.insert("reverse_mapping".to_owned(), json!(custom_tun));
    dns_root.insert("final".to_owned(), json!("remote"));
    dns_root.insert(
        "strategy".to_owned(),
        json!(if net.StrictShield || opts.remote_fallback != 0 {
            "ipv4_only"
        } else {
            "prefer_ipv4"
        }),
    );
    if net.StrictShield {
        dns_root.insert("independent_cache".to_owned(), json!(true));
    }

    let mut root = Map::new();
    root.insert("log".to_owned(), json!({ "level": "info" }));
    root.insert("dns".to_owned(), Value::Object(dns_root));
    root.insert("inbounds".to_owned(), Value::Array(inbounds));
    root.insert("outbounds".to_owned(), Value::Array(outbounds));
    root.insert(
        "route".to_owned(),
        json!({
            "rule_set": rule_sets,
            "auto_detect_interface": net.Tun,
            "default_domain_resolver": "bootstrap",
            "final": "vpn",
            "rules": rules
        }),
    );

    if let Some((api_port, api_secret)) = &opts.clash_api {
        root.insert(
            "experimental".to_owned(),
            json!({
                "clash_api": {
                    "external_controller": format!("127.0.0.1:{api_port}"),
                    "secret": api_secret
                }
            }),
        );
    }

    Ok(serde_json::to_string(&Value::Object(root))?)
}
