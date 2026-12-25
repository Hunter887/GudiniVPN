//! Самодиагностика сети, экстренный сброс («Починить сеть»),
//! матрица доступности сервисов («Service Pulse»), проверка выходного IP и оффлайн QR SVG.

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::error::{GudiniError, Result};
use crate::routing::{force_disable_windows_proxy, read_windows_proxy_state, recover_crashed_proxy_guard};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const PROXY_ENV_VARS: &[&str] = &[
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "ALL_PROXY",
    "http_proxy",
    "https_proxy",
    "all_proxy",
];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkDiagnosis {
    pub env_proxy_vars: Vec<(String, String)>,
    pub orphaned_proxy_guard: bool,
    pub windows_proxy_enabled: bool,
    pub windows_proxy_server: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepairReport {
    pub restored_from_guard: bool,
    pub proxy_reset: bool,
    pub dns_flushed: bool,
    pub env_warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceProbeResult {
    pub name: String,
    pub url: String,
    pub ok: bool,
    pub status_code: Option<u16>,
    pub latency_ms: Option<u32>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExitCheckReport {
    pub ip: Option<String>,
    pub country: Option<String>,
    pub org: Option<String>,
    pub via_proxy: bool,
    pub dns_ok: bool,
    #[serde(default)]
    pub dns_resolvers: Vec<String>,
    #[serde(default)]
    pub dns_leak_detected: Option<bool>,
    #[serde(default)]
    pub dns_leak_summary: Option<String>,
    pub error: Option<String>,
}

pub fn find_proxy_env_vars() -> Vec<(String, String)> {
    let mut found = Vec::new();
    for &key in PROXY_ENV_VARS {
        if let Ok(val) = std::env::var(key)
            && !val.trim().is_empty() {
                found.push((key.to_owned(), val));
            }
    }
    found
}

/// Проверяет потенциальные конфликты системного прокси, зависший `proxy_guard.json` и env-переменные.
pub fn diagnose_network(guard_path: &Path) -> NetworkDiagnosis {
    let (windows_proxy_enabled, windows_proxy_server) = read_windows_proxy_state();
    NetworkDiagnosis {
        env_proxy_vars: find_proxy_env_vars(),
        orphaned_proxy_guard: guard_path.exists(),
        windows_proxy_enabled,
        windows_proxy_server,
    }
}

/// Экстренный сброс сети («Починить сеть»):
/// 1. Восстанавливает или сбрасывает системный прокси Windows.
/// 2. Очищает DNS-кэш (`ipconfig /flushdns`).
/// 3. Сообщает о конфликтующих переменных окружения `HTTP_PROXY` / `HTTPS_PROXY` / `ALL_PROXY`.
pub fn repair_network(guard_path: &Path) -> Result<RepairReport> {
    let restored_from_guard = recover_crashed_proxy_guard(guard_path).unwrap_or(false);
    let proxy_reset = force_disable_windows_proxy().is_ok();

    let dns_flushed = {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            Command::new("ipconfig")
                .arg("/flushdns")
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .map(|out| out.status.success())
                .unwrap_or(false)
        }
        #[cfg(not(windows))]
        {
            let _ = Command::new("true");
            false
        }
    };

    let env_warnings = find_proxy_env_vars()
        .into_iter()
        .map(|(k, v)| format!("Обнаружена переменная окружения {k}={v}"))
        .collect();

    Ok(RepairReport {
        restored_from_guard,
        proxy_reset,
        dns_flushed,
        env_warnings,
    })
}

fn build_probe_client(proxy_port: Option<u16>) -> std::result::Result<reqwest::Client, reqwest::Error> {
    let mut builder = reqwest::Client::builder()
        .timeout(Duration::from_secs(6))
        .redirect(reqwest::redirect::Policy::limited(3))
        .user_agent("GudiniVPN/2.0");
    if let Some(port) = proxy_port {
        let proxy = reqwest::Proxy::all(format!("http://127.0.0.1:{port}"))?;
        builder = builder.proxy(proxy);
    }
    builder.build()
}

async fn probe_single_service(client: reqwest::Client, name: &str, url: &str) -> ServiceProbeResult {
    let started = Instant::now();
    match client.get(url).send().await {
        Ok(resp) => {
            let status = resp.status().as_u16();
            let ms = started.elapsed().as_millis().min(u32::MAX as u128) as u32;
            ServiceProbeResult {
                name: name.to_owned(),
                url: url.to_owned(),
                ok: status < 500,
                status_code: Some(status),
                latency_ms: Some(ms),
                error: None,
            }
        }
        Err(err) => ServiceProbeResult {
            name: name.to_owned(),
            url: url.to_owned(),
            ok: false,
            status_code: None,
            latency_ms: None,
            error: Some(err.to_string()),
        },
    }
}

/// Проверяет реальную доступность 5 ключевых площадок (запускается ТОЛЬКО по явному клику пользователя).
pub async fn probe_service_pulse(proxy_port: Option<u16>) -> Vec<ServiceProbeResult> {
    let Ok(client) = build_probe_client(proxy_port) else {
        return Vec::new();
    };
    let (yt, dc, gpt, gh, tg) = tokio::join!(
        probe_single_service(client.clone(), "YouTube", "https://www.youtube.com/generate_204"),
        probe_single_service(client.clone(), "Discord", "https://discord.com/api/v10/gateway"),
        probe_single_service(client.clone(), "ChatGPT", "https://chatgpt.com"),
        probe_single_service(client.clone(), "GitHub", "https://api.github.com"),
        probe_single_service(client, "Telegram Web", "https://web.telegram.org"),
    );
    vec![yt, dc, gpt, gh, tg]
}

/// Проверяет внешний IP, страну, провайдера и выполняет параллельный DNS Leak Test
/// (`ipwho.is` + Cloudflare `/cdn-cgi/trace` + Google DoH `o-o.myaddr.l.google.com`).
pub async fn check_exit_ip(proxy_port: Option<u16>) -> ExitCheckReport {
    let via_proxy = proxy_port.is_some();
    let client = match build_probe_client(proxy_port) {
        Ok(c) => c,
        Err(err) => {
            return ExitCheckReport {
                via_proxy,
                error: Some(err.to_string()),
                ..ExitCheckReport::default()
            };
        }
    };

    let ip_fut = async {
        match client.get("https://ipwho.is/").send().await {
            Ok(resp) => {
                let status = resp.status();
                if !status.is_success() {
                    return (
                        None,
                        None,
                        None,
                        None,
                        true,
                        Some(format!("HTTP {}", status.as_u16())),
                    );
                }
                match resp.json::<serde_json::Value>().await {
                    Ok(json) => {
                        let ip = json.get("ip").and_then(|v| v.as_str()).map(str::to_owned);
                        let country = json
                            .get("country")
                            .and_then(|v| v.as_str())
                            .map(str::to_owned);
                        let country_code = json
                            .get("country_code")
                            .and_then(|v| v.as_str())
                            .map(str::to_ascii_uppercase);
                        let org = json
                            .get("connection")
                            .and_then(|c| c.get("isp").or_else(|| c.get("org")))
                            .and_then(|v| v.as_str())
                            .map(str::to_owned);
                        (ip, country, country_code, org, true, None)
                    }
                    Err(err) => (
                        None,
                        None,
                        None,
                        None,
                        true,
                        Some(format!("Ошибка чтения JSON: {err}")),
                    ),
                }
            }
            Err(err) => (None, None, None, None, false, Some(err.to_string())),
        }
    };

    let cf_fut = async {
        let resp = client
            .get("https://1.1.1.1/cdn-cgi/trace")
            .send()
            .await
            .ok()?;
        let body = resp.text().await.ok()?;
        let mut loc = None;
        let mut ip = None;
        for line in body.lines() {
            if let Some(v) = line.strip_prefix("loc=") {
                loc = Some(v.trim().to_ascii_uppercase());
            } else if let Some(v) = line.strip_prefix("ip=") {
                ip = Some(v.trim().to_owned());
            }
        }
        Some((loc, ip))
    };

    let google_dns_fut = async {
        let resp = client
            .get("https://dns.google/resolve?name=o-o.myaddr.l.google.com&type=TXT")
            .send()
            .await
            .ok()?;
        let json = resp.json::<serde_json::Value>().await.ok()?;
        let answers = json.get("Answer")?.as_array()?;
        let mut out = Vec::new();
        for ans in answers {
            if let Some(data) = ans.get("data").and_then(|v| v.as_str()) {
                let clean = data.trim().trim_matches('"').to_owned();
                if !clean.is_empty() && !clean.starts_with("edns0-client-subnet") {
                    out.push(clean);
                }
            }
        }
        if out.is_empty() { None } else { Some(out) }
    };

    let ((ip, country, country_code, org, dns_ok, error), cf_trace, google_txt) =
        tokio::join!(ip_fut, cf_fut, google_dns_fut);

    let mut dns_resolvers = Vec::new();
    let mut cf_loc = None;
    if let Some((loc, cf_ip)) = cf_trace {
        if let Some(ref l) = loc {
            dns_resolvers.push(format!("Cloudflare ({l})"));
        }
        if cf_ip.is_some() && ip.is_none() {
            // keep ipwho.is primary
        }
        cf_loc = loc;
    }
    if let Some(txts) = google_txt {
        for t in txts.into_iter().take(2) {
            dns_resolvers.push(format!("Google DoH ({t})"));
        }
    }

    let (dns_leak_detected, dns_leak_summary) = match (country_code.as_deref(), cf_loc.as_deref()) {
        (Some(c1), Some(c2)) if c1 != c2 => (
            Some(true),
            Some(format!("Расхождение стран: выход {c1}, Cloudflare trace {c2}")),
        ),
        (Some(_), Some(_)) => (Some(false), Some("Утечек DNS не обнаружено".to_owned())),
        _ if !dns_resolvers.is_empty() && dns_ok => {
            (Some(false), Some("Удалённый DoH активен без расхождений".to_owned()))
        }
        _ => (None, None),
    };

    ExitCheckReport {
        ip,
        country,
        org,
        via_proxy,
        dns_ok,
        dns_resolvers,
        dns_leak_detected,
        dns_leak_summary,
        error,
    }
}

/// Генерирует компактный 100% оффлайн SVG QR-код с `fill="currentColor"`.
pub fn generate_qr_svg(payload: &str) -> Result<String> {
    use qrcode::{Color, QrCode};
    use std::fmt::Write as _;

    let trimmed = payload.trim();
    if trimmed.is_empty() {
        return Err(GudiniError::Format("Пустая строка для генерации QR-кода.".to_owned()));
    }
    if trimmed.len() > 4096 {
        return Err(GudiniError::Format("Данные слишком длинные для QR-кода.".to_owned()));
    }
    let code = QrCode::new(trimmed.as_bytes())
        .map_err(|err| GudiniError::Format(format!("Не удалось создать QR-код: {err}")))?;
    let width = code.width();
    let colors = code.to_colors();
    let quiet = 2usize;
    let total = width + quiet * 2;

    let mut path_data = String::new();
    for y in 0..width {
        for x in 0..width {
            if colors[y * width + x] == Color::Dark {
                let _ = write!(&mut path_data, "M{},{}h1v1h-1z", x + quiet, y + quiet);
            }
        }
    }

    Ok(format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {total} {total}" shape-rendering="crispEdges" role="img" aria-label="QR код"><path fill="currentColor" d="{path_data}"/></svg>"#
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdviceSeverity {
    Info,
    Warning,
    Critical,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AdviceAction {
    EnableTlsFragment,
    OptimizeGaming,
    DisableOverheadMux,
    EnableAiUnlock,
    EnableStrictShieldSafeMtu,
    RepairNetwork,
    InstallService,
    SwitchToAutopilot,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmartAdvice {
    pub id: String,
    pub severity: AdviceSeverity,
    pub category: String,
    pub title: String,
    pub symptom: String,
    pub impact: String,
    pub action_label: String,
    pub action: AdviceAction,
}

#[derive(Debug, Clone, Default)]
pub struct AdvisorInput {
    pub network: crate::config::NetworkOptions,
    pub route_profile_custom: bool,
    pub tcp_latency_ms: Option<u32>,
    pub real_delay_ms: Option<u32>,
    pub active_protocol: Option<String>,
    pub active_transport: Option<String>,
    pub active_country_code: Option<String>,
    pub running_processes: Vec<String>,
    pub service_available: bool,
    pub is_elevated: bool,
    pub env_proxy_vars: Vec<(String, String)>,
    pub orphaned_proxy_guard: bool,
    pub dns_leak_detected: Option<bool>,
}

fn has_any_process(running: &[String], keywords: &[&str]) -> bool {
    running.iter().any(|p| {
        let lower = p.to_ascii_lowercase();
        keywords.iter().any(|kw| lower.contains(kw))
    })
}

/// Корреляционный советник: сопоставляет реальные метрики сети, запущенные процессы,
/// протокол активного узла и флаги настроек, возвращая конкретные рекомендации с действием в 1 клик.
pub fn analyze_and_suggest(input: &AdvisorInput) -> Vec<SmartAdvice> {
    let mut out = Vec::new();
    let net = &input.network;

    // 1. Корреляция ТСПУ: TCP проходит быстро, а TLS/HTTP 204 режется или > 400 ms.
    let tcp_fast = matches!(input.tcp_latency_ms, Some(ms) if ms < 200);
    let real_bad = match input.real_delay_ms {
        None => input.tcp_latency_ms.is_some(),
        Some(ms) => ms > 400,
    };
    if tcp_fast && real_bad && !net.TlsFragment {
        out.push(SmartAdvice {
            id: "tspu-tls-fragment".to_owned(),
            severity: AdviceSeverity::Critical,
            category: "ТСПУ / DPI".to_owned(),
            title: "Похоже на фильтрацию SNI со стороны ТСПУ".to_owned(),
            symptom: format!(
                "TCP-рукопожатие быстрое ({} ms), но HTTP 204 {} при выключенном TLS Fragmentation.",
                input.tcp_latency_ms.unwrap_or(0),
                input
                    .real_delay_ms
                    .map(|ms| format!("идёт {ms} ms"))
                    .unwrap_or_else(|| "уходит в таймаут".to_owned())
            ),
            impact: "Разбиение ClientHello помогает обойти блокировку SNI без смены сервера.".to_owned(),
            action_label: "Включить в 1 клик".to_owned(),
            action: AdviceAction::EnableTlsFragment,
        });
    }

    // 2. Корреляция Игр и джиттера.
    const GAME_KEYS: &[&str] = &[
        "steam",
        "epicgames",
        "riot",
        "valorant",
        "cs2",
        "dota",
        "fortnite",
        "battle.net",
        "battlenet",
        "eaapp",
        "ubisoft",
        "genshin",
        "minecraft",
    ];
    if has_any_process(&input.running_processes, GAME_KEYS)
        && (net.Mux || !input.route_profile_custom)
    {
        out.push(SmartAdvice {
            id: "gaming-jitter".to_owned(),
            severity: AdviceSeverity::Warning,
            category: "Игры и пинг".to_owned(),
            title: "Обнаружен игровой процесс — можно снизить джиттер".to_owned(),
            symptom: "В системе активна игра или лаунчер, при этом включён Multiplex (smux) или нет игрового сплита.".to_owned(),
            impact: "Отключение smux и игровой профиль убирают скачки пинга в UDP-матчах.".to_owned(),
            action_label: "Оптимизировать под игру".to_owned(),
            action: AdviceAction::OptimizeGaming,
        });
    }

    // 3. Корреляция избыточного оверхеда на VLESS Reality / Hysteria2.
    let proto_lower = input
        .active_protocol
        .as_deref()
        .unwrap_or("")
        .to_ascii_lowercase();
    let tr_lower = input
        .active_transport
        .as_deref()
        .unwrap_or("")
        .to_ascii_lowercase();
    let is_fast_modern = proto_lower.contains("hy2")
        || proto_lower.contains("hysteria")
        || tr_lower.contains("reality")
        || tr_lower.contains("vision")
        || (proto_lower.contains("vless") && tr_lower.contains("tcp"));
    if is_fast_modern && net.Mux && matches!(input.real_delay_ms, Some(ms) if ms <= 80) {
        out.push(SmartAdvice {
            id: "overhead-mux".to_owned(),
            severity: AdviceSeverity::Info,
            category: "Производительность".to_owned(),
            title: "Лишнее мультиплексирование на быстром узле".to_owned(),
            symptom: format!(
                "Активный узел ({}) отвечает за {} ms, но включён smux.",
                input.active_protocol.as_deref().unwrap_or("VLESS/HY2"),
                input.real_delay_ms.unwrap_or(0)
            ),
            impact: "Отключение Mux освобождает пропускную способность на Reality/Vision и QUIC.".to_owned(),
            action_label: "Отключить лишнее".to_owned(),
            action: AdviceAction::DisableOverheadMux,
        });
    }

    // 4. Корреляция AI / Antigravity.
    const AI_APPS: &[&str] = &["antigravity", "cursor", "code.exe", "chrome", "msedge", "firefox"];
    let is_cis_exit = matches!(
        input.active_country_code.as_deref().map(str::to_ascii_uppercase).as_deref(),
        Some("RU") | Some("BY")
    );
    let ai_needs_unlock = !net.Ai || (is_cis_exit && net.AiServer.is_none());
    if has_any_process(&input.running_processes, AI_APPS) && ai_needs_unlock {
        out.push(SmartAdvice {
            id: "ai-unlock".to_owned(),
            severity: AdviceSeverity::Warning,
            category: "AI / Antigravity".to_owned(),
            title: "Включите Gemini & Antigravity Unlock".to_owned(),
            symptom: if !net.Ai {
                "Запущена среда разработки или браузер, а отдельный маршрут для ИИ-сервисов выключен.".to_owned()
            } else {
                "Выбран выход RU/BY без выделенного AI-узла — возможна ошибка региона.".to_owned()
            },
            impact: "Форсированный DoH IPv4 без ECS стабилизирует AI Studio, Gemini, Antigravity, Claude и ChatGPT.".to_owned(),
            action_label: "Включить AI Unlock".to_owned(),
            action: AdviceAction::EnableAiUnlock,
        });
    }

    // 5. Корреляция MTU / WireGuard / AmneziaWG.
    let is_wg = proto_lower.contains("wg")
        || proto_lower.contains("wireguard")
        || proto_lower.contains("awg");
    if is_wg && (!net.StrictShield || !net.Retry) {
        out.push(SmartAdvice {
            id: "wg-mtu-shield".to_owned(),
            severity: AdviceSeverity::Info,
            category: "WireGuard / AWG".to_owned(),
            title: "Рекомендуется безопасный профиль MTU и Zero-Leak".to_owned(),
            symptom: "Активный протокол WG/AWG на PPPoE или мобильных сетях чувствителен к фрагментации и утечкам DNS.".to_owned(),
            impact: "Включает строгий Zero-Leak Shield и устойчивый авто-повтор при обрывах.".to_owned(),
            action_label: "Включить защиту".to_owned(),
            action: AdviceAction::EnableStrictShieldSafeMtu,
        });
    }

    // 6. Корреляция DNS / системного прокси.
    if !input.env_proxy_vars.is_empty()
        || input.orphaned_proxy_guard
        || input.dns_leak_detected == Some(true)
    {
        let mut details = Vec::new();
        if !input.env_proxy_vars.is_empty() {
            details.push("конфликт переменных HTTP_PROXY/HTTPS_PROXY".to_owned());
        }
        if input.orphaned_proxy_guard {
            details.push("остаток proxy_guard.json от сбоя".to_owned());
        }
        if input.dns_leak_detected == Some(true) {
            details.push("расхождение страны DNS и выходного IP".to_owned());
        }
        out.push(SmartAdvice {
            id: "dns-proxy-conflict".to_owned(),
            severity: AdviceSeverity::Critical,
            category: "Сеть / DNS".to_owned(),
            title: "Обнаружен конфликт прокси или DNS".to_owned(),
            symptom: format!("Зафиксировано: {}.", details.join(", ")),
            impact: "Сброс системного прокси и очистка DNS-кэша вернут корректную маршрутизацию.".to_owned(),
            action_label: "Исправить конфликт".to_owned(),
            action: AdviceAction::RepairNetwork,
        });
    }

    // 7. Корреляция службы TUN.
    if net.Tun && !input.service_available && !input.is_elevated {
        out.push(SmartAdvice {
            id: "tun-service-missing".to_owned(),
            severity: AdviceSeverity::Warning,
            category: "Служба Windows".to_owned(),
            title: "Установите службу GudiniVpnService для TUN без UAC".to_owned(),
            symptom: "Выбран режим TUN, но фоновая служба не установлена и нет прав администратора.".to_owned(),
            impact: "Разовая установка уберёт запросы UAC и ускорит запуск туннеля до ~0.2 сек.".to_owned(),
            action_label: "Установить службу".to_owned(),
            action: AdviceAction::InstallService,
        });
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnose_detects_orphaned_proxy_guard() {
        let dir = std::env::temp_dir().join(format!("gudini-diag-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let guard = dir.join("proxy_guard.json");
        assert!(!diagnose_network(&guard).orphaned_proxy_guard);
        std::fs::write(&guard, b"{}").expect("write");
        assert!(diagnose_network(&guard).orphaned_proxy_guard);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn generates_compact_qr_svg() {
        let svg = generate_qr_svg("vless://test@example.com:443#DE").expect("qr svg");
        assert!(svg.starts_with("<svg "));
        assert!(svg.contains("viewBox="));
        assert!(svg.contains("<path fill=\"currentColor\""));
    }

    #[test]
    fn advisor_clean_input_returns_no_false_positives() {
        let mut input = AdvisorInput::default();
        input.network.Tun = true;
        input.network.Ai = true;
        input.network.StrictShield = true;
        input.network.Mux = false;
        input.service_available = true;
        input.active_country_code = Some("DE".to_owned());
        input.real_delay_ms = Some(55);
        input.tcp_latency_ms = Some(40);
        assert!(analyze_and_suggest(&input).is_empty());
    }

    #[test]
    fn advisor_detects_tspu_sni_filtering() {
        let mut input = AdvisorInput::default();
        input.tcp_latency_ms = Some(48);
        input.real_delay_ms = None;
        input.network.TlsFragment = false;
        let res = analyze_and_suggest(&input);
        assert!(res.iter().any(|a| a.action == AdviceAction::EnableTlsFragment));
    }

    #[test]
    fn advisor_detects_gaming_and_overhead_mux() {
        let mut input = AdvisorInput::default();
        input.running_processes = vec!["steam.exe".to_owned()];
        input.network.Mux = true;
        input.route_profile_custom = false;
        input.active_protocol = Some("hy2".to_owned());
        input.real_delay_ms = Some(42);
        let res = analyze_and_suggest(&input);
        assert!(res.iter().any(|a| a.action == AdviceAction::OptimizeGaming));
        assert!(res.iter().any(|a| a.action == AdviceAction::DisableOverheadMux));
    }

    #[test]
    fn advisor_detects_ai_unlock_and_wg_shield_and_conflicts_and_service() {
        let mut input = AdvisorInput::default();
        input.running_processes = vec!["Antigravity.exe".to_owned()];
        input.network.Ai = false;
        input.active_protocol = Some("awg".to_owned());
        input.network.StrictShield = false;
        input.network.Tun = true;
        input.service_available = false;
        input.is_elevated = false;
        input.env_proxy_vars = vec![("HTTP_PROXY".to_owned(), "http://127.0.0.1:9999".to_owned())];
        let res = analyze_and_suggest(&input);
        assert!(res.iter().any(|a| a.action == AdviceAction::EnableAiUnlock));
        assert!(res.iter().any(|a| a.action == AdviceAction::EnableStrictShieldSafeMtu));
        assert!(res.iter().any(|a| a.action == AdviceAction::RepairNetwork));
        assert!(res.iter().any(|a| a.action == AdviceAction::InstallService));
    }
}
