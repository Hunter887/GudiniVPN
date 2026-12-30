//! Тесты подсистемы протоколов, импорта и генерации конфигов (перенос `TestNodeImports()`
//! из `legacy/Protocols.cs` + крайние случаи + опциональный тест `sing-box check -c stdin`).

use std::net::IpAddr;
use std::path::Path;

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64_STANDARD};
use serde_json::{Value, json};

use crate::config::{NetworkOptions, RouteProfile, RouteRule};
use crate::protocols::*;
use crate::storage::favorite_key;

fn test_ctx() -> ParseContext {
    ParseContext {
        legacy_hwid: false,
        hwid_override: Some("0123456789abcdef0123456789abcdef".to_owned()),
    }
}

#[test]
fn mixed_base64_subscription_imports_nine_unique_nodes() {
    let ctx = test_ctx();
    let id = "11111111-2222-4444-8888-555555555555";
    let vm_json = json!({
        "v": "2",
        "ps": "🇯🇵 Tokyo",
        "add": "example.org",
        "port": "443",
        "id": id,
        "aid": "0",
        "net": "ws",
        "path": "/test",
        "host": "example.org",
        "tls": "tls"
    });
    let vm = format!("vmess://{}", BASE64_STANDARD.encode(vm_json.to_string()));
    let ss = format!(
        "ss://{}#🇩🇪 Berlin",
        BASE64_STANDARD.encode("aes-128-gcm:sample@example.org:443")
    );
    let key = BASE64_STANDARD.encode([7u8; 32]);
    let ini = format!(
        "[Interface]\r\nPrivateKey = {key}\r\nAddress = 10.91.0.2/32\r\n[Peer]\r\nPublicKey = {key}\r\nEndpoint = example.org:51820\r\nAllowedIPs = 0.0.0.0/0"
    );
    let wg = decode_subscription(&ini, &ctx).expect("wg ini").remove(0);
    let awg_ini = ini.replace("[Peer]", "Jc = 3\nJmin = 15\nJmax = 40\n[Peer]");
    let awg = decode_subscription(&awg_ini, &ctx).expect("awg ini").remove(0);

    let mixed = [
        "invalid://example.org",
        &vm,
        &ss,
        "trojan://demo@example.org:443#🇫🇷 Paris",
        "hy2://demo@example.org:443?sni=example.org#🇸🇪 Stockholm",
        "socks5://example.org:1080#🇪🇪 Tallinn",
        "http://example.org:8000#🇫🇮 Helsinki",
        &format!("{wg}#🇳🇱 Amsterdam"),
        &format!("{awg}#🇮🇹 Milan"),
        &format!("vless://{id}@example.org:443?security=tls#🇵🇱 Warsaw"),
        &vm, // дубликат
    ]
    .join("\n");

    // Проверяем URL-safe base64 без padding
    let b64_no_pad = BASE64_STANDARD
        .encode(mixed.as_bytes())
        .trim_end_matches('=')
        .replace('+', "-")
        .replace('/', "_");

    let nodes = decode_subscription(&b64_no_pad, &ctx).expect("mixed sub");
    assert_eq!(nodes.len(), 9, "got nodes: {nodes:?}");
    for link in &nodes {
        let parsed = parse_node(link, &ctx).expect("reparse canonical");
        assert_eq!(parsed.host, "example.org");
        assert_eq!(canonical_link(link).expect("idempotent canonical"), *link);
    }
}

#[test]
fn structured_imports_clash_yaml_singbox_xray_sip008() {
    let ctx = test_ctx();
    let id = "11111111-2222-4444-8888-555555555555";

    let clash_yaml = format!(
        "proxies:\n  - {{name: Berlin, type: ss, server: example.org, port: 443, cipher: aes-128-gcm, password: demo}}\n  - name: Tokyo\n    server: example.org\n    port: 443\n    type: vmess\n    uuid: {id}\n    network: ws\n    tls: true\n    ws-opts: {{path: /test}}"
    );
    let clash = decode_subscription(&clash_yaml, &ctx).expect("clash yaml");
    assert_eq!(clash.len(), 2);
    assert!(clash[1].contains("security=tls"));

    let sb_json = json!({
        "outbounds": [
            { "type": "direct" },
            { "type": "trojan", "server": "example.org", "server_port": 443, "password": "demo", "tls": { "enabled": true } }
        ]
    })
    .to_string();
    let sb = decode_subscription(&sb_json, &ctx).expect("sing-box json");
    assert_eq!(sb.len(), 1);
    assert!(sb[0].starts_with("trojan://"));

    let xray_json = json!({
        "outbounds": [{
            "protocol": "vless",
            "settings": { "vnext": [{ "address": "example.org", "port": 443, "users": [{ "id": id }] }] },
            "streamSettings": { "network": "tcp", "security": "tls" }
        }]
    })
    .to_string();
    let xr = decode_subscription(&xray_json, &ctx).expect("xray json");
    assert_eq!(xr.len(), 1);
    assert!(xr[0].starts_with("vless://"));

    let sip008 = json!({
        "servers": [{
            "server": "example.org",
            "server_port": 8388,
            "method": "aes-256-gcm",
            "password": "secret",
            "remarks": "Amsterdam"
        }]
    })
    .to_string();
    let s8 = decode_subscription(&sip008, &ctx).expect("sip008");
    assert_eq!(s8.len(), 1);
    assert!(s8[0].starts_with("ss://"));
}

#[test]
fn vless_transports_xhttp_and_hwid_injection() {
    let ctx = test_ctx();
    let id = "11111111-2222-4444-8888-555555555555";
    let pbk = "A".repeat(43);

    for q in [
        format!("type=tcp&security=reality&flow=xtls-rprx-vision&sni=example.org&pbk={pbk}&sid=1234"),
        "security=tls&type=ws&path=%2Fa&host=example.org".to_owned(),
        "type=grpc&security=tls&serviceName=test".to_owned(),
        "type=httpupgrade&security=tls".to_owned(),
        "type=tcp".to_owned(),
        "type=h2&security=tls&host=example.org".to_owned(),
    ] {
        let uri = format!("vless://{id}@example.org:443?{q}#Test");
        let node = parse_node(&uri, &ctx).expect("vless variant");
        assert_eq!(node.protocol, ProtocolKind::Vless);
    }

    // XHTTP режимы + автоподстановка x-hwid
    for mode in ["auto", "packet-up", "stream-up", "stream-one"] {
        let uri = format!(
            "vless://{id}@example.org:443?type=xhttp&mode={mode}&security=tls&path=%2Fx&hwid=1&extra=%7B%22noGRPCHeader%22%3Atrue%7D#X"
        );
        let node = parse_node(&uri, &ctx).expect("xhttp mode");
        match &node.outbound {
            OutboundTarget::XhttpBridge { bridge, .. } => {
                let s = serde_json::to_string(&bridge.stream_settings).expect("serialize");
                assert!(s.contains("0123456789abcdef0123456789abcdef"));
                assert!(s.contains("noGRPCHeader"));
            }
            other => panic!("expected XhttpBridge, got {other:?}"),
        }
    }

    // downloadSettings должен отклоняться
    let bad = format!(
        "vless://{id}@example.org:443?type=xhttp&security=tls&extra=%7B%22downloadSettings%22%3A%7B%7D%7D"
    );
    assert!(parse_node(&bad, &ctx).is_err());
}

#[test]
fn edge_cases_ipv6_unicode_fragment_and_favorite_key_stability() {
    let ctx = test_ctx();
    let id = "11111111-2222-4444-8888-555555555555";
    let raw = format!(
        "vless://{id}@[::1]:443?type=grpc&security=tls&sni=example.org&serviceName=%D0%BF%D1%83%D1%82%D1%8C%2F1&spx=%2Fhello%20world#%F0%9F%87%A9%F0%9F%87%AA%20%D0%91%D0%B5%D1%80%D0%BB%D0%B8%D0%BD"
    );
    let node = parse_node(&raw, &ctx).expect("ipv6 unicode vless");
    assert_eq!(node.host, "::1");
    assert_eq!(node.port, 443);
    assert_eq!(node.name, "🇩🇪 Берлин");
    assert_eq!(
        node.favorite_key,
        favorite_key(&node.canonical_uri).expect("fav key")
    );
    let sb = match node.outbound {
        OutboundTarget::SingBox(v) => v,
        other => panic!("expected SingBox, got {other:?}"),
    };
    assert_eq!(sb["transport"]["service_name"], "путь/1");
}

#[test]
fn generates_singbox_configs_for_tun_proxy_custom_rules_and_kill_switch() {
    let ctx = test_ctx();
    let node = parse_node(
        "vless://11111111-2222-4444-8888-555555555555@example.org:443?security=tls&type=tcp#DE",
        &ctx,
    )
    .expect("node");
    let primary = match node.outbound {
        OutboundTarget::SingBox(v) => v,
        _ => panic!("expected sing-box outbound"),
    };
    let ip: IpAddr = "192.0.2.1".parse().expect("ip");

    // 1. TUN + AI-DNS + LAN + Clash API
    let mut opts = SingBoxBuildOptions::default();
    opts.network = NetworkOptions {
        Tun: true,
        Proxy: false,
        Ai: true,
        Ru: true,
        Lan: true,
        ..Default::default()
    };
    opts.server_ip = Some(ip);
    opts.lan_addresses = vec!["192.168.10.8".to_owned()];
    opts.clash_api = Some((9090, "secret-token".to_owned()));
    let tun_json = build_singbox_config(primary.clone(), &opts).expect("tun config");
    let tun_val: Value = serde_json::from_str(&tun_json).expect("json");
    assert_eq!(tun_val["inbounds"][0]["interface_name"], "Gudini");
    assert_eq!(tun_val["route"]["auto_detect_interface"], true);
    assert_eq!(tun_val["inbounds"][0]["address"][0], "172.29.235.1/30");
    assert_eq!(tun_val["inbounds"][0]["address"][1], "fdac:4041:77::1/126");
    assert_eq!(
        tun_val["experimental"]["clash_api"]["external_controller"],
        "127.0.0.1:9090"
    );
    assert!(tun_json.contains("hijack-dns"));
    assert!(tun_json.contains("gemini.google.com"));
    assert!(tun_json.contains("source_ip_cidr"));

    // 2. System Proxy (без TUN и без правил маршрутизации)
    let mut proxy_opts = opts.clone();
    proxy_opts.network.Tun = false;
    proxy_opts.network.Proxy = true;
    proxy_opts.network.Lan = false;
    proxy_opts.route_profile = RouteProfile {
        name: "Custom".to_owned(),
        custom: true,
        direct_default: true,
        ru_vpn: false,
        entries: vec![RouteRule {
            kind: "set".to_owned(),
            target: "YouTube".to_owned(),
            action: "vpn".to_owned(),
            title: None,
            server: None,
        }],
    };
    let proxy_json = build_singbox_config(primary.clone(), &proxy_opts).expect("proxy config");
    assert!(!proxy_json.contains("auto_route"));
    let proxy_val: Value = serde_json::from_str(&proxy_json).unwrap();
    assert_eq!(proxy_val["route"]["auto_detect_interface"], false);
    assert!(!proxy_json.contains("googlevideo.com"));

    // 3. Custom Rules + Kill Switch (direct превращается в reject, bypass outbound не создаётся)
    let mut ks_opts = opts.clone();
    ks_opts.network.Kill = true;
    ks_opts.network.Lan = false;
    ks_opts.route_profile = RouteProfile {
        name: "KS".to_owned(),
        custom: true,
        direct_default: true,
        ru_vpn: false,
        entries: vec![
            RouteRule {
                kind: "set".to_owned(),
                target: "YouTube".to_owned(),
                action: "vpn".to_owned(),
                title: None,
                server: None,
            },
            RouteRule {
                kind: "domain".to_owned(),
                target: "wink.ru".to_owned(),
                action: "direct".to_owned(),
                title: None,
                server: None,
            },
        ],
    };
    let ks_json = build_singbox_config(primary.clone(), &ks_opts).expect("ks config");
    assert!(ks_json.contains("googlevideo.com"));
    assert!(!ks_json.contains("\"bypass\""));
    assert!(ks_json.contains("\"reject\""));

    // Опциональный интеграционный тест: если core/sing-box.exe лежит рядом, прогоняем `check -c stdin`.
    let sb_exe = Path::new("../../core/sing-box.exe");
    if sb_exe.exists() {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let mut child = Command::new(sb_exe)
            .args(["check", "-c", "stdin", "--disable-color"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn sing-box check");
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(tun_json.as_bytes()).expect("write stdin");
        }
        let status = child.wait().expect("wait sing-box");
        assert!(status.success(), "sing-box check failed with {status}");
    }
}

#[test]
fn generates_xray_and_mihomo_bridge_configs() {
    let ctx = test_ctx();
    let x_node = parse_node(
        "vless://11111111-2222-4444-8888-555555555555@example.org:443?type=xhttp&security=tls&hwid=1",
        &ctx,
    )
    .expect("xhttp node");
    let x_spec = match &x_node.outbound {
        OutboundTarget::XhttpBridge { bridge, .. } => bridge,
        _ => panic!("expected XhttpBridge"),
    };
    let ep = BridgeEndpoint {
        tag: "vpn".to_owned(),
        listen_port: 10808,
        username: "luma".to_owned(),
        password: "pw".to_owned(),
        server_ip: "192.0.2.10".parse().expect("ip"),
    };
    let xray_json = build_xray_xhttp_bridge_config(&[(ep.clone(), x_spec)]).expect("xray json");
    assert!(xray_json.contains("10808"));
    assert!(xray_json.contains("192.0.2.10"));
    assert!(xray_json.contains("xhttp"));

    let key = BASE64_STANDARD.encode([9u8; 32]);
    let awg_uri = format!(
        "awg://{}@example.org:51820?publickey={}&address=10.0.0.2/32&jc=3&jmin=10&jmax=50",
        percent_escape(&key),
        percent_escape(&key)
    );
    let awg_node = parse_node(&awg_uri, &ctx).expect("awg node");
    let wg_spec = match &awg_node.outbound {
        OutboundTarget::WireGuardBridge(s) => s,
        _ => panic!("expected WireGuardBridge"),
    };
    let mihomo_yaml = build_mihomo_wg_bridge_config(
        &BridgeEndpoint {
            username: "gudini".to_owned(),
            ..ep
        },
        wg_spec,
        Some("Ethernet"),
    )
    .expect("mihomo yaml");
    assert!(mihomo_yaml.contains("amnezia-wg-option"));
    assert!(mihomo_yaml.contains("awg-node"));
    assert!(mihomo_yaml.contains("interface-name: Ethernet"));

    // Замена outbound в sing-box на SOCKS5-мост + route_exclude_address
    let bridge_out = socks5_singbox_outbound("vpn", 10808, "luma", "pw");
    let mut opts = SingBoxBuildOptions::default();
    opts.route_exclude_ips = vec!["192.0.2.10".parse().expect("ip")];
    let sb = build_singbox_config(bridge_out, &opts).expect("singbox bridge");
    assert!(sb.contains("192.0.2.10/32"));
    assert!(sb.contains("\"route_exclude_address\""));
}

#[test]
fn debug_masks_sensitive_fields() {
    let uri = "vless://11111111-2222-4444-8888-555555555555@example.org:443?type=xhttp&security=tls&pbk=SECRETKEY#Berlin";
    let ctx = ParseContext {
        legacy_hwid: true,
        hwid_override: Some("deadbeef0123456789abcdef01234567".to_owned()),
    };
    let node = parse_node(uri, &ctx).expect("parse vless xhttp");
    let dbg = format!("{node:?}");
    assert!(!dbg.contains("11111111-2222-4444-8888-555555555555"));
    assert!(!dbg.contains("deadbeef0123456789abcdef01234567"));
    assert!(!dbg.contains("SECRETKEY"));
    assert!(dbg.contains("***"));
    assert!(dbg.contains("Berlin"));
}

#[test]
fn generates_gemini_antigravity_ai_unlock_with_dedicated_outbound() {
    let ctx = test_ctx();
    let main_node = parse_node(
        "vless://11111111-2222-4444-8888-555555555555@fi.example.org:443?security=tls&sni=fi.example.org#FI",
        &ctx,
    )
    .expect("main node");
    let ai_node = parse_node(
        "vless://22222222-3333-4444-8888-666666666666@us.example.org:443?security=tls&sni=us.example.org#US",
        &ctx,
    )
    .expect("ai node");
    let primary = match main_node.outbound {
        OutboundTarget::SingBox(v) => v,
        _ => panic!("expected sing-box"),
    };
    let ai_out = match ai_node.outbound {
        OutboundTarget::SingBox(v) => v,
        _ => panic!("expected sing-box"),
    };
    let mut opts = SingBoxBuildOptions::default();
    opts.network.Ai = true;
    opts.route_profile.custom = true;
    opts.route_profile.direct_default = true;
    opts.ai_outbound = Some(ai_out);
    let json_str = build_singbox_config(primary, &opts).expect("ai config");
    assert!(json_str.contains("cloudcode-pa.googleapis.com"));
    assert!(json_str.contains("antigravity.google"));
    assert!(json_str.contains("aistudio.google.com"));
    assert!(json_str.contains("claude.ai"));
    assert!(json_str.contains("\"tag\":\"ai\""));
    assert!(json_str.contains("\"detour\":\"ai\""));
    assert!(json_str.contains("\"outbound\":\"ai\""));
    assert!(json_str.contains("\"strategy\":\"ipv4_only\""));
    let route_ai_pos = json_str.find("\"outbound\":\"ai\"").expect("ai route");
    let direct_pos = json_str.find("\"outbound\":\"bypass\"").expect("bypass route");
    assert!(route_ai_pos < direct_pos, "AI rule must precede direct_default");
}

#[test]
fn generates_zero_leak_shield_and_anti_dpi_config() {
    let ctx = test_ctx();
    let node = parse_node(
        "vless://11111111-2222-4444-8888-555555555555@de.example.org:443?security=tls&sni=de.example.org#DE",
        &ctx,
    )
    .expect("node");
    let primary = match node.outbound {
        OutboundTarget::SingBox(v) => v,
        _ => panic!("expected sing-box"),
    };
    let mut opts = SingBoxBuildOptions::default();
    opts.network.Tun = true;
    opts.network.StrictShield = true;
    opts.network.TlsFragment = true;
    opts.network.UtlsFingerprint = "firefox".to_owned();
    opts.network.Mux = true;
    let json_str = build_singbox_config(primary, &opts).expect("shield config");
    assert!(json_str.contains("\"independent_cache\":true"));
    assert!(json_str.contains("\"port\":853"));
    assert!(json_str.contains("3478"));
    assert!(json_str.contains("19302"));
    assert!(json_str.contains("\"fragment\":true"));
    assert!(json_str.contains("\"fragment_fallback_delay\":\"500ms\""));
    assert!(json_str.contains("\"fingerprint\":\"firefox\""));
    assert!(json_str.contains("\"protocol\":\"smux\""));
    assert!(json_str.contains("\"padding\":true"));
}

#[test]
fn generates_xray_bridge_with_tls_fragment() {
    let ctx = test_ctx();
    let x_node = parse_node(
        "vless://11111111-2222-4444-8888-555555555555@example.org:443?type=xhttp&security=tls&hwid=1",
        &ctx,
    )
    .expect("xhttp node");
    let x_spec = match &x_node.outbound {
        OutboundTarget::XhttpBridge { bridge, .. } => bridge,
        _ => panic!("expected XhttpBridge"),
    };
    let ep = BridgeEndpoint {
        tag: "vpn".to_owned(),
        listen_port: 10809,
        username: "luma".to_owned(),
        password: "pw".to_owned(),
        server_ip: "192.0.2.10".parse().expect("ip"),
    };
    let xray_json =
        build_xray_xhttp_bridge_config_with_options(&[(ep, x_spec)], true).expect("xray frag");
    assert!(xray_json.contains("\"dialerProxy\":\"fragment\""));
    assert!(xray_json.contains("\"packets\":\"tlshello\""));
    assert!(xray_json.contains("\"length\":\"10-50\""));
}

#[test]
fn real_cores_validate_generated_configs_via_stdin() {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let core_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../core");
    let sb_exe = core_dir.join("sing-box.exe");
    let xray_exe = core_dir.join("xray.exe");
    let mihomo_exe = core_dir.join("mihomo.exe");

    let ctx = test_ctx();

    // 1. sing-box check -c stdin (TUN + Gemini/Antigravity AI Unlock + Zero-Leak Shield + Anti-DPI)
    if sb_exe.exists() {
        let node = parse_node(
            "vless://11111111-2222-4444-8888-555555555555@de.example.org:443?security=tls&sni=de.example.org#DE",
            &ctx,
        )
        .expect("parse vless");
        let ai_node = parse_node(
            "vless://22222222-3333-4444-8888-666666666666@us.example.org:443?security=tls&sni=us.example.org#US",
            &ctx,
        )
        .expect("parse ai vless");
        let primary = match node.outbound {
            OutboundTarget::SingBox(v) => v,
            _ => panic!("expected sing-box"),
        };
        let ai_out = match ai_node.outbound {
            OutboundTarget::SingBox(v) => v,
            _ => panic!("expected sing-box"),
        };
        let mut opts = SingBoxBuildOptions::default();
        opts.network.Tun = true;
        opts.network.Ai = true;
        opts.network.StrictShield = true;
        opts.network.TlsFragment = true;
        opts.network.UtlsFingerprint = "chrome".to_owned();
        opts.network.Mux = true;
        opts.ai_outbound = Some(ai_out);
        let cfg = build_singbox_config(primary, &opts).expect("build full sing-box cfg");

        let mut child = Command::new(&sb_exe)
            .args(["check", "-c", "stdin", "--disable-color"])
            .current_dir(&core_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn sing-box check");
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(cfg.as_bytes()).expect("write sing-box stdin");
        }
        let out = child.wait_with_output().expect("wait sing-box");
        assert!(
            out.status.success(),
            "sing-box check failed ({}): stdout={} stderr={}",
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }

    // 2. xray run -test -config stdin: (XHTTP мост + TLS Fragmentation)
    if xray_exe.exists() {
        let x_node = parse_node(
            "vless://11111111-2222-4444-8888-555555555555@example.org:443?type=xhttp&security=tls&sni=example.org&hwid=1",
            &ctx,
        )
        .expect("parse xhttp");
        let x_spec = match &x_node.outbound {
            OutboundTarget::XhttpBridge { bridge, .. } => bridge,
            _ => panic!("expected XhttpBridge"),
        };
        let ep = BridgeEndpoint {
            tag: "vpn".to_owned(),
            listen_port: 10811,
            username: "luma".to_owned(),
            password: "pw".to_owned(),
            server_ip: "192.0.2.10".parse().expect("ip"),
        };
        let xray_cfg =
            build_xray_xhttp_bridge_config_with_options(&[(ep, x_spec)], true).expect("xray cfg");

        let mut child = Command::new(&xray_exe)
            .args(["run", "-test", "-config", "stdin:"])
            .current_dir(&core_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn xray -test");
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(xray_cfg.as_bytes()).expect("write xray stdin");
        }
        let out = child.wait_with_output().expect("wait xray");
        assert!(
            out.status.success(),
            "xray -test failed ({}): stdout={} stderr={}",
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }

    // 3. mihomo -t (AmneziaWG мост YAML)
    if mihomo_exe.exists() {
        let key = BASE64_STANDARD.encode([9u8; 32]);
        let awg_uri = format!(
            "awg://{}@192.0.2.20:51820?publickey={}&address=10.0.0.2/32&jc=3&jmin=10&jmax=50",
            percent_escape(&key),
            percent_escape(&key)
        );
        let awg_node = parse_node(&awg_uri, &ctx).expect("awg node");
        let wg_spec = match &awg_node.outbound {
            OutboundTarget::WireGuardBridge(s) => s,
            _ => panic!("expected WireGuardBridge"),
        };
        let ep = BridgeEndpoint {
            tag: "vpn".to_owned(),
            listen_port: 10812,
            username: "gudini".to_owned(),
            password: "pw".to_owned(),
            server_ip: "192.0.2.20".parse().expect("ip"),
        };
        let yaml = build_mihomo_wg_bridge_config(&ep, wg_spec, None).expect("mihomo yaml");
        let tmp_dir = std::env::temp_dir().join(format!("gudini-mh-test-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&tmp_dir).expect("mkdir tmp mihomo");
        let yaml_path = tmp_dir.join("config.yaml");
        std::fs::write(&yaml_path, yaml.as_bytes()).expect("write yaml");

        let out = Command::new(&mihomo_exe)
            .args(["-t", "-d"])
            .arg(&tmp_dir)
            .arg("-f")
            .arg(&yaml_path)
            .output()
            .expect("run mihomo -t");
        let _ = std::fs::remove_dir_all(&tmp_dir);
        assert!(
            out.status.success(),
            "mihomo -t failed ({}): stdout={} stderr={}",
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
