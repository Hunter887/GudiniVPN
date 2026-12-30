//! Центральный оркестратор `gudini-app`:
//! - хранит весь стейт в Rust (`Zero-RAM Destroy-on-Close`);
//! - двойной режим запуска (Windows-служба `GudiniVpnService` без UAC или локальный Portable Fallback);
//! - фоновый поллер `ClashApiClient` (1 раз в сек, запись `traffic.json` раз в 45 сек и при отключении,
//!   `app.emit` вызывается только если главное окно открыто).

use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gudini_core::autopilot::{
    AutopilotDecision, AutopilotHealthSample, AutopilotNodeCandidate, AutopilotStateMachine,
    AutopilotStatusDto, plan_autopilot_start,
};
use gudini_core::config::{Preferences, load_preferences, save_preferences};
use gudini_core::cores::{
    ClashApiClient, CoreBinaryKind, CoreSession, JobObject, LogRingBuffer, compute_speed_point,
    spawn_stdin_process, validate_singbox_config,
};
use gudini_core::diagnostics::{AdvisorInput, SmartAdvice, analyze_and_suggest, diagnose_network};
use gudini_core::error::{GudiniError, Result};
use gudini_core::flags::FlagStore;
use gudini_core::protocols::{
    BridgeEndpoint, OutboundTarget, ParseContext, SingBoxBuildOptions,
    build_mihomo_wg_bridge_config, build_singbox_config,
    build_xray_xhttp_bridge_config_with_options, parse_node, socks5_singbox_outbound,
};
use gudini_core::routing::{
    IconCache, PROXY_GUARD_FILE_NAME, SystemProxyGuard, recover_crashed_proxy_guard,
};
use gudini_core::service_ipc::{
    BridgeStartSpec, SERVICE_PIPE_NAME, ServiceRequest, ServiceResponse,
    is_current_process_elevated, is_service_available, send_service_request,
};
use gudini_core::state::{ConnectionStatus, CoreState};
use gudini_core::storage::{
    DataPaths, Edition, ProfileLibrary, TrafficHistory, TrafficVolume, load_library, load_traffic,
    save_traffic,
};
use serde::Serialize;
use tokio::sync::{Mutex, RwLock};
use tracing::{info, warn};
use uuid::Uuid;

use gudini_core::protocols::codegen_singbox::DEFAULT_MIXED_PORT;
const TRAFFIC_FLUSH_INTERVAL: Duration = Duration::from_secs(45);
const EMBEDDED_FLAGS_BIN: &[u8] = include_bytes!("../../../flags.bin");

#[derive(Debug, Clone, Serialize)]
pub struct ClipboardCandidate {
    pub raw: String,
    pub is_subscription: bool,
    pub label: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AdvisorReportDto {
    pub autopilot: AutopilotStatusDto,
    pub advices: Vec<SmartAdvice>,
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn today_key() -> String {
    // Компактный расчёт YYYY-MM-DD UTC (без тяжёлого chrono).
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}")
}

// Keep sockets bound while assigning the other ports for the same session.
fn reserve_local_port(preferred: u16) -> Result<TcpListener> {
    let bind = |port| TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port));
    if preferred != 0 {
        for port in preferred..=preferred.saturating_add(10) {
            if let Ok(listener) = bind(port) {
                return Ok(listener);
            }
        }
    }
    Ok(bind(0)?)
}

async fn wait_for_local_proxy(api: &ClashApiClient, port: u16) -> Result<()> {
    // Loopback only. No external website or tunnel probe during startup.
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            if api.fetch_totals().await.is_ok()
                && tokio::net::TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port))
                    .await
                    .is_ok()
            {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .map_err(|_| {
        GudiniError::CoreLaunch(format!(
            "Локальный прокси Gudini не запустился на порту {port}. Повторите подключение."
        ))
    })
}

fn low_memory(total: u64) -> bool {
    total > 0 && total <= 8 * 1024 * 1024 * 1024
}

fn recommend_lite() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        // SAFETY: this structure contains integers only. Windows requires its size before filling it.
        let mut info: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
        info.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if unsafe { GlobalMemoryStatusEx(&mut info) } != 0 {
            return low_memory(info.ullTotalPhys);
        }
    }
    false
}

pub(crate) fn detect_edition() -> Edition {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
        && (dir.join("Data").is_dir() || dir.join(".portable").exists())
    {
        return Edition::Portable;
    }
    Edition::Installed
}

#[derive(Clone)]
pub struct AppRuntime {
    #[cfg(windows)]
    guard: Arc<Mutex<Option<gudini_core::kill_switch::KillSwitch>>>,
    pub paths: DataPaths,
    pub core_dir: PathBuf,
    pub service_exe: PathBuf,
    pub flags: Arc<FlagStore>,
    pub state: Arc<RwLock<CoreState>>,
    pub prefs: Arc<RwLock<Preferences>>,
    pub library: Arc<RwLock<ProfileLibrary>>,
    pub traffic: Arc<RwLock<TrafficHistory>>,
    pub icon_cache: Arc<RwLock<IconCache>>,
    pub logs: Arc<RwLock<LogRingBuffer>>,
    pub ping_gate: Arc<Mutex<()>>,
    adapter_routes: Arc<Mutex<std::collections::HashMap<String, (String, Instant)>>>,
    pub refresh_gate: Arc<Mutex<()>>,
    lifecycle: Arc<Mutex<()>>,
    pub local_session: Arc<Mutex<Option<CoreSession>>>,
    pub using_service: Arc<RwLock<bool>>,
    pub proxy_guard: Arc<Mutex<Option<SystemProxyGuard>>>,
    pub clash_api: Arc<Mutex<Option<ClashApiClient>>>,
    pub latencies_ms: Arc<RwLock<std::collections::HashMap<String, Option<u32>>>>,
    pub autopilot: Arc<Mutex<AutopilotStateMachine>>,
}

struct Prepared {
    mixed_socket: TcpListener,
    clash_socket: TcpListener,
    bridge_socket: Option<TcpListener>,
    bridges_ipc: Vec<BridgeStartSpec>,
    singbox_config: String,
    clash_secret: String,
    api: ClashApiClient,
    mixed_port: u16,
    clash_port: u16,
}

impl AppRuntime {
    pub fn initialize() -> Self {
        let edition = detect_edition();
        let paths = DataPaths::resolve(edition)
            .unwrap_or_else(|_| DataPaths::from_root(PathBuf::from("Data")));

        // Восстанавливаем системный прокси Windows, если прошлый запуск упал.
        let guard_path = paths.root.join(PROXY_GUARD_FILE_NAME);
        if let Ok(true) = recover_crashed_proxy_guard(&guard_path) {
            info!("Восстановлен системный прокси Windows после предыдущего сбоя");
        }

        Self::from_paths(paths)
    }

    pub(crate) fn from_paths(paths: DataPaths) -> Self {
        let is_fresh = paths.is_fresh_install();
        let prefs = load_preferences(&paths.settings_json, is_fresh).unwrap_or_default();
        let library = load_library(&paths).unwrap_or_default();
        let traffic = load_traffic(&paths.traffic_json).unwrap_or_default();

        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from("."));
        let core_dir = exe_dir.join("core");
        let service_exe = exe_dir.join("gudini-service.exe");

        let external_flags = exe_dir.join("flags.bin");
        let flags = if external_flags.exists() {
            FlagStore::from_file(&external_flags)
                .or_else(|_| FlagStore::from_bytes(EMBEDDED_FLAGS_BIN))
                .unwrap_or_default()
        } else {
            FlagStore::from_bytes(EMBEDDED_FLAGS_BIN).unwrap_or_default()
        };

        let mut core_state = CoreState {
            lite_recommended: recommend_lite(),
            mode: prefs.Network.mode_label().to_owned(),
            to_tray: prefs.ToTray,
            #[cfg(windows)]
            can_install_service: gudini_core::service_ipc::installed_service_path(&service_exe),
            is_elevated: is_current_process_elevated(),
            ..CoreState::default()
        };

        Self::apply_active_server_metadata(&mut core_state, &library, &flags);

        Self {
            #[cfg(windows)]
            guard: Arc::default(),
            paths,
            core_dir,
            service_exe,
            flags: Arc::new(flags),
            state: Arc::new(RwLock::new(core_state)),
            prefs: Arc::new(RwLock::new(prefs)),
            library: Arc::new(RwLock::new(library)),
            traffic: Arc::new(RwLock::new(traffic)),
            icon_cache: Arc::new(RwLock::new(IconCache::default())),
            logs: Arc::new(RwLock::new(LogRingBuffer::default())),
            ping_gate: Arc::default(),
            adapter_routes: Arc::default(),
            refresh_gate: Arc::default(),
            lifecycle: Arc::new(Mutex::new(())),
            local_session: Arc::new(Mutex::new(None)),
            using_service: Arc::new(RwLock::new(false)),
            proxy_guard: Arc::new(Mutex::new(None)),
            clash_api: Arc::new(Mutex::new(None)),
            latencies_ms: Arc::new(RwLock::new(std::collections::HashMap::new())),
            autopilot: Arc::new(Mutex::new(AutopilotStateMachine::new())),
        }
    }

    pub fn apply_active_server_metadata(
        state: &mut CoreState,
        library: &ProfileLibrary,
        flags: &FlagStore,
    ) {
        let Some(profile) = library
            .active
            .try_into()
            .ok()
            .and_then(|i: usize| library.items.get(i))
        else {
            state.active_server_name = None;
            state.active_country_code = None;
            state.active_accent_hue = None;
            state.active_accent_hex = None;
            return;
        };

        let uri = if !profile.list.is_empty() && profile.index >= 0 {
            profile.list.get(profile.index as usize)
        } else if !profile.input.is_empty() {
            Some(&profile.input)
        } else {
            None
        };

        if let Some(raw_uri) = uri {
            let ctx = ParseContext {
                legacy_hwid: profile.hwid,
                hwid_override: None,
            };
            if let Ok(node) = parse_node(raw_uri, &ctx) {
                let raw_title = if node.name.is_empty() {
                    profile.title.as_str()
                } else {
                    node.name.as_str()
                };
                let (code, cleaned) = flags.detect_country_with_host(raw_title, &node.host);
                let accent = flags.accent_for(&code);
                state.active_server_name = Some(if cleaned.is_empty() {
                    node.host
                } else {
                    cleaned
                });
                state.active_country_code = Some(code);
                state.active_accent_hue = Some(accent.hue);
                state.active_accent_hex = Some(accent.hex);
                return;
            }
        }

        state.active_server_name = None;
        state.active_country_code = None;
        state.active_accent_hue = None;
        state.active_accent_hex = None;
    }

    pub async fn refresh_environment_flags(&self) {
        let svc = matches!(detect_edition(), Edition::Installed)
            && is_service_available(SERVICE_PIPE_NAME).await;
        let elev = is_current_process_elevated();
        let mut st = self.state.write().await;
        st.service_available = svc;
        st.is_elevated = elev;
    }

    pub async fn active_uri_and_hwid(&self) -> Result<(String, bool)> {
        let lib = self.library.read().await;
        let idx = usize::try_from(lib.active)
            .map_err(|_| GudiniError::Format("Сначала выберите профиль подписки.".to_owned()))?;
        let profile = lib
            .items
            .get(idx)
            .ok_or_else(|| GudiniError::Format("Сначала выберите профиль подписки.".to_owned()))?;
        if !profile.list.is_empty() {
            let s_idx = usize::try_from(profile.index).map_err(|_| {
                GudiniError::Format("Выберите сервер в активной подписке.".to_owned())
            })?;
            let uri = profile.list.get(s_idx).ok_or_else(|| {
                GudiniError::Format("Выберите сервер в активной подписке.".to_owned())
            })?;
            Ok((uri.clone(), profile.hwid))
        } else if !profile.input.is_empty() {
            Ok((profile.input.clone(), profile.hwid))
        } else {
            Err(GudiniError::Format("Активный профиль пуст.".to_owned()))
        }
    }

    pub async fn connect(&self) -> Result<()> {
        let _lock = self.lifecycle.lock().await;
        if self.state.read().await.status == ConnectionStatus::Connected {
            return Ok(());
        }
        if self.state.read().await.status == ConnectionStatus::Interrupted {
            return Err(GudiniError::CoreLaunch(
                "Сначала отключите прерванный сеанс.".into(),
            ));
        }
        let result = self.start_session().await;
        if let Err(err) = &result {
            self.stop_session().await;
            let mut st = self.state.write().await;
            st.status = ConnectionStatus::Error;
            st.status_message = Some(err.to_string());
        }
        result
    }

    async fn start_session(&self) -> Result<()> {
        self.refresh_environment_flags().await;
        let (uri, legacy_hwid) = self.active_uri_and_hwid().await?;
        let prefs = self.prefs.read().await.clone();
        let mut net = prefs.Network.clone();
        net.normalize();

        let service_up = self.state.read().await.service_available;
        let elevated = self.state.read().await.is_elevated;

        // В режиме «Авто» (Self-Healing Autopilot) автоматически подбираем транспорт,
        // Zero-Leak Shield, быстрый DoH и лучший узел по скорингу без ошибок доступа.
        let mut active_uri = uri;
        let mut auto_summary: Option<String> = None;
        if net.AutoNetwork {
            let candidates = self.collect_autopilot_candidates().await;
            let plan = plan_autopilot_start(service_up, elevated, &candidates);
            net.AutoNetwork = false; // Preserve the resolved mode during config normalization.
            net.Tun = plan.use_tun;
            net.Proxy = plan.use_proxy;
            if net.Kill && !net.Tun {
                return Err(GudiniError::AccessDenied("Для Kill Switch нужен TUN. Установите службу Gudini или запустите от администратора.".into()));
            }
            if plan.enable_strict_shield {
                net.StrictShield = true;
            }
            if net.Resolver == 0 {
                net.Resolver = plan.resolver;
            }
            if let Some(best_idx) = plan.chosen_server_index {
                let mut lib = self.library.write().await;
                if let Some(profile) = usize::try_from(lib.active)
                    .ok()
                    .and_then(|i| lib.items.get_mut(i))
                    && let Some(best_uri) = profile.list.get(best_idx).cloned()
                {
                    profile.index = best_idx as i32;
                    active_uri = best_uri;
                }
            }
            auto_summary = Some(plan.summary.clone());
            self.logs
                .write()
                .await
                .push("autopilot", &plan.summary, now_ms());
            self.autopilot
                .lock()
                .await
                .record_manual_action(plan.summary, "Оптимальный старт режима «Авто»");
        }
        let uri = active_uri;

        // Portable fallback: для TUN без службы и без прав администратора просим установить службу.
        if net.Tun && !service_up && !elevated {
            let msg = if self.state.read().await.can_install_service {
                "Для режима TUN установите службу GudiniVPN или переключитесь в режим «Прокси»."
            } else {
                "Для TUN запустите Gudini от администратора или установите через setup.exe. Без повышения прав доступен режим «Прокси»."
            };
            let mut st = self.state.write().await;
            st.status = ConnectionStatus::Error;
            st.status_message = Some(msg.to_owned());
            return Err(GudiniError::AccessDenied(msg.to_owned()));
        }

        {
            let mut st = self.state.write().await;
            st.status = ConnectionStatus::Connecting;
            st.mode = net.mode_label().to_owned();
            st.status_message = auto_summary;
        }

        let Prepared {
            mixed_socket,
            clash_socket,
            bridge_socket,
            bridges_ipc,
            singbox_config,
            clash_secret,
            api,
            mixed_port,
            clash_port,
        } = self
            .prepare(
                &uri,
                legacy_hwid,
                &prefs,
                &net,
                DEFAULT_MIXED_PORT,
                self.adapter_for(&uri, net.AdapterFallback).await,
            )
            .await?;
        if service_up {
            if net.Kill
                && !matches!(send_service_request(SERVICE_PIPE_NAME,&ServiceRequest::Ping).await?,
                ServiceResponse::Pong {version} if version==env!("CARGO_PKG_VERSION"))
            {
                return Err(GudiniError::CoreLaunch(
                    "Для Kill Switch обновите службу через установщик Gudini.".into(),
                ));
            }
            drop((bridge_socket, mixed_socket, clash_socket));
            let req = ServiceRequest::StartTunnel {
                kill_switch: net.Kill,
                singbox_config,
                bridges: bridges_ipc,
                clash_port,
                clash_secret: clash_secret.clone(),
            };
            match send_service_request(SERVICE_PIPE_NAME, &req).await? {
                ServiceResponse::Started => {
                    *self.using_service.write().await = true;
                }
                ServiceResponse::Error { message } => {
                    let mut st = self.state.write().await;
                    st.status = ConnectionStatus::Error;
                    st.status_message = Some(message.clone());
                    return Err(GudiniError::CoreLaunch(message));
                }
                _ => {
                    return Err(GudiniError::CoreLaunch(
                        "Неожиданный ответ службы GudiniVpnService.".to_owned(),
                    ));
                }
            }
        } else {
            // Локальный запуск (Portable / System Proxy) с JobObject.
            #[cfg(windows)]
            let allowed: Vec<_> = std::iter::once(CoreBinaryKind::SingBox)
                .chain(bridges_ipc.iter().map(|b| b.kind))
                .collect();
            let session = self
                .launch_local(
                    Prepared {
                        mixed_socket,
                        clash_socket,
                        bridge_socket,
                        bridges_ipc,
                        singbox_config,
                        clash_secret,
                        api,
                        mixed_port,
                        clash_port,
                    },
                    Arc::clone(&self.logs),
                )
                .await?;
            let api = session.clash_api.clone();
            #[cfg(windows)]
            if net.Kill {
                *self.guard.lock().await = Some(
                    gudini_core::kill_switch::KillSwitch::arm(&self.core_dir, &allowed).await?,
                );
            }
            *self.local_session.lock().await = Some(session);
            *self.using_service.write().await = false;
            return self.finish_connect(api, mixed_port, net.Proxy).await;
        }

        self.finish_connect(api, mixed_port, net.Proxy).await
    }

    async fn adapter_for(&self, uri: &str, enabled: bool) -> Option<String> {
        if !enabled {
            return None;
        }
        let key = gudini_core::storage::favorite_key(uri).ok()?;
        let (name, when) = self.adapter_routes.lock().await.get(&key).cloned()?;
        if when.elapsed() > Duration::from_secs(300) {
            return None;
        }
        gudini_core::adapter::physical_default().filter(|alias| alias == &name)
    }

    async fn prepare(
        &self,
        uri: &str,
        legacy_hwid: bool,
        prefs: &Preferences,
        net: &gudini_core::config::NetworkOptions,
        preferred: u16,
        adapter: Option<String>,
    ) -> Result<Prepared> {
        let ctx = ParseContext {
            legacy_hwid,
            hwid_override: None,
        };
        let node = parse_node(uri, &ctx)?;
        let mixed_socket = reserve_local_port(preferred)?;
        let mixed_port = mixed_socket.local_addr()?.port();
        let clash_socket = reserve_local_port(0)?;
        let clash_port = clash_socket.local_addr()?.port();
        let mut bridge_socket = None;
        let clash_secret = Uuid::new_v4().simple().to_string();

        let mut bridges_ipc: Vec<BridgeStartSpec> = Vec::new();
        let mut route_exclude_ips = Vec::new();
        let primary_outbound = match &node.outbound {
            OutboundTarget::SingBox(v) => v.clone(),
            OutboundTarget::XhttpBridge { bridge, .. } => {
                let socket = reserve_local_port(0)?;
                let b_port = socket.local_addr()?.port();
                bridge_socket = Some(socket);
                let b_pass = Uuid::new_v4().simple().to_string();
                let ip = tokio::net::lookup_host((node.host.as_str(), node.port))
                    .await
                    .ok()
                    .and_then(|mut it| it.next())
                    .map(|a| a.ip())
                    .unwrap_or_else(|| "127.0.0.1".parse().expect("loopback"));
                route_exclude_ips.push(ip);
                let ep = BridgeEndpoint {
                    tag: "vpn".to_owned(),
                    listen_port: b_port,
                    username: "luma".to_owned(),
                    password: b_pass.clone(),
                    server_ip: ip,
                };
                let cfg =
                    build_xray_xhttp_bridge_config_with_options(&[(ep, bridge)], net.TlsFragment)?;
                let cfg = if let Some(alias) = adapter.as_ref() {
                    let mut v: serde_json::Value = serde_json::from_str(&cfg)?;
                    let idx = usize::from(net.TlsFragment);
                    v["outbounds"][idx]["streamSettings"]["sockopt"]["interface"] =
                        serde_json::json!(alias);
                    v.to_string()
                } else {
                    cfg
                };
                bridges_ipc.push(BridgeStartSpec {
                    kind: CoreBinaryKind::Xray,
                    config_payload: cfg,
                });
                socks5_singbox_outbound("vpn", b_port, "luma", &b_pass)
            }
            OutboundTarget::WireGuardBridge(spec) => {
                let socket = reserve_local_port(0)?;
                let b_port = socket.local_addr()?.port();
                bridge_socket = Some(socket);
                let b_pass = Uuid::new_v4().simple().to_string();
                let ip = tokio::net::lookup_host((node.host.as_str(), node.port))
                    .await
                    .ok()
                    .and_then(|mut it| it.next())
                    .map(|a| a.ip())
                    .unwrap_or_else(|| "127.0.0.1".parse().expect("loopback"));
                route_exclude_ips.push(ip);
                let ep = BridgeEndpoint {
                    tag: "vpn".to_owned(),
                    listen_port: b_port,
                    username: "gudini".to_owned(),
                    password: b_pass.clone(),
                    server_ip: ip,
                };
                let cfg = build_mihomo_wg_bridge_config(&ep, spec, adapter.as_deref())?;
                bridges_ipc.push(BridgeStartSpec {
                    kind: CoreBinaryKind::Mihomo,
                    config_payload: cfg,
                });
                socks5_singbox_outbound("vpn", b_port, "gudini", &b_pass)
            }
        };

        let mut ai_outbound = None;
        if net.Ai
            && let Some(ai_key) = net.AiServer.as_deref()
        {
            let lib = self.library.read().await;
            if let Some(profile) = usize::try_from(lib.active)
                .ok()
                .and_then(|i| lib.items.get(i))
            {
                let found_uri = profile.list.iter().find(|u| {
                    u.as_str() == ai_key
                        || gudini_core::storage::favorite_key(u).ok().as_deref() == Some(ai_key)
                });
                if let Some(raw_ai) = found_uri
                    && let Ok(ai_node) = parse_node(raw_ai, &ctx)
                    && let OutboundTarget::SingBox(v) = ai_node.outbound
                {
                    ai_outbound = Some(v);
                }
            }
        }

        let opts = SingBoxBuildOptions {
            network: net.clone(),
            route_profile: prefs.Routing.selected().clone(),
            mixed_port,
            server_ip: None,
            physical_adapter: adapter,
            remote_fallback: 0,
            lan_addresses: Vec::new(),
            own_exe_path: std::env::current_exe()
                .ok()
                .map(|p| p.to_string_lossy().into_owned()),
            geo_dir: self.paths.geo_dir.clone(),
            clash_api: Some((clash_port, clash_secret.clone())),
            extra_outbounds: Vec::new(),
            ai_outbound,
            route_exclude_ips,
        };
        let singbox_config = build_singbox_config(primary_outbound, &opts)?;

        let api = ClashApiClient::new(clash_port, clash_secret.clone())?;
        Ok(Prepared {
            mixed_socket,
            clash_socket,
            bridge_socket,
            bridges_ipc,
            singbox_config,
            clash_secret,
            api,
            mixed_port,
            clash_port,
        })
    }

    async fn launch_local(
        &self,
        plan: Prepared,
        logs: Arc<RwLock<LogRingBuffer>>,
    ) -> Result<CoreSession> {
        let Prepared {
            mixed_socket,
            clash_socket,
            bridge_socket,
            bridges_ipc,
            singbox_config,
            api,
            ..
        } = plan;
        let job = JobObject::new()?;
        drop(bridge_socket);
        let mut spawned_bridges = Vec::new();
        for b in bridges_ipc {
            let exe = self.core_dir.join(b.kind.file_name());
            let args: &[&str] = match b.kind {
                CoreBinaryKind::Xray => &["run", "-config", "stdin:"],
                CoreBinaryKind::Mihomo => &["-d", ".", "-f", "-"],
                _ => continue,
            };
            let child = spawn_stdin_process(
                &exe,
                args,
                Some(&self.core_dir),
                &b.config_payload,
                &job,
                b.kind.file_name(),
                Arc::clone(&logs),
            )
            .await?;
            spawned_bridges.push(child);
        }

        let sb_exe = self.core_dir.join(CoreBinaryKind::SingBox.file_name());
        validate_singbox_config(&sb_exe, &singbox_config, &job).await?;
        drop((mixed_socket, clash_socket));
        let sing_box = spawn_stdin_process(
            &sb_exe,
            &["run", "-c", "stdin", "--disable-color"],
            Some(&self.core_dir),
            &singbox_config,
            &job,
            "sing-box",
            Arc::clone(&logs),
        )
        .await?;

        Ok(CoreSession {
            job,
            sing_box,
            bridges: spawned_bridges,
            clash_api: api,
            logs,
        })
    }

    pub(crate) async fn probe_node(
        &self,
        uri: &str,
        hwid: bool,
        mode: gudini_core::ping::PingMode,
    ) -> Result<Option<u32>> {
        let enabled = self.prefs.read().await.Network.AdapterFallback;
        let cached = self.adapter_for(uri, enabled).await;
        let first = self.sample_node(uri, hwid, mode, cached.clone()).await?;
        if !enabled {
            return Ok(first);
        }
        let (value, adapter) = if first.is_some() {
            (first, cached)
        } else {
            let next = if cached.is_some() {
                None
            } else {
                let Some(alias) = gudini_core::adapter::physical_default() else {
                    return Ok(None);
                };
                Some(alias)
            };
            if !self.prefs.read().await.Network.AdapterFallback {
                return Ok(None);
            }
            (self.sample_node(uri, hwid, mode, next.clone()).await?, next)
        };
        if let Ok(key) = gudini_core::storage::favorite_key(uri) {
            let mut routes = self.adapter_routes.lock().await;
            routes.retain(|_, (_, when)| when.elapsed() < Duration::from_secs(300));
            if let (Some(alias), Some(_)) = (adapter, value) {
                routes.insert(key, (alias, Instant::now()));
            } else {
                routes.remove(&key);
            }
        }
        Ok(value)
    }

    async fn sample_node(
        &self,
        uri: &str,
        hwid: bool,
        mode: gudini_core::ping::PingMode,
        adapter: Option<String>,
    ) -> Result<Option<u32>> {
        let prefs = Preferences::default();
        let mut net = self.prefs.read().await.Network.clone();
        net.AutoNetwork = false;
        net.Tun = false;
        net.Proxy = false;
        net.Lan = false;
        net.Kill = false;
        net.Ai = false;
        net.normalize();
        let plan = self.prepare(uri, hwid, &prefs, &net, 0, adapter).await?;
        let port = plan.mixed_port;
        let mut session = self
            .launch_local(plan, Arc::new(RwLock::new(LogRingBuffer::default())))
            .await?;
        let result = async {
            wait_for_local_proxy(&session.clash_api, port).await?;
            Ok(
                gudini_core::ping::probe_via_http_proxy(port, None, mode, Duration::from_secs(5))
                    .await,
            )
        }
        .await;
        session.stop().await;
        result
    }

    async fn finish_connect(
        &self,
        api: ClashApiClient,
        mixed_port: u16,
        proxy: bool,
    ) -> Result<()> {
        wait_for_local_proxy(&api, mixed_port).await?;
        if proxy {
            let guard_path = self.paths.root.join(PROXY_GUARD_FILE_NAME);
            let proxy_addr = format!("127.0.0.1:{mixed_port}");
            let guard = SystemProxyGuard::enable(guard_path, &proxy_addr)?;
            *self.proxy_guard.lock().await = Some(guard);
        }

        *self.clash_api.lock().await = Some(api);

        let mut st = self.state.write().await;
        st.mixed_port = Some(mixed_port);
        st.status = ConnectionStatus::Connected;
        st.connected_since_ms = Some(now_ms());
        st.down_total_bytes = 0;
        st.up_total_bytes = 0;
        st.speed_history.clear();
        st.status_message = None;
        Ok(())
    }

    pub async fn disconnect(&self) {
        let _lock = self.lifecycle.lock().await;
        self.stop_session().await;
    }

    async fn stop_session(&self) {
        {
            let mut st = self.state.write().await;
            if st.status == ConnectionStatus::Disconnected {
                return;
            }
            st.mixed_port = None;
            st.status = ConnectionStatus::Disconnecting;
        }

        if let Some(mut guard) = self.proxy_guard.lock().await.take()
            && let Err(err) = guard.restore()
        {
            warn!(error = %err, "Не удалось восстановить системный прокси");
        }

        if *self.using_service.read().await {
            if !matches!(
                send_service_request(SERVICE_PIPE_NAME, &ServiceRequest::StopTunnel).await,
                Ok(ServiceResponse::Stopped)
            ) {
                let mut st = self.state.write().await;
                st.status = ConnectionStatus::Interrupted;
                st.status_message =
                    Some("Служба не подтвердила отключение. Повторите отключение.".into());
                return;
            }
            *self.using_service.write().await = false;
        }
        if let Some(mut session) = self.local_session.lock().await.take() {
            session.stop().await;
        }
        #[cfg(windows)]
        self.guard.lock().await.take();
        *self.clash_api.lock().await = None;

        // Гарантированный сброс трафика на диск при отключении.
        let traffic_snap = self.traffic.read().await.clone();
        let _ = save_traffic(&self.paths.traffic_json, &traffic_snap);

        let mut st = self.state.write().await;
        st.status = ConnectionStatus::Disconnected;
        st.status_message = None;
        st.connected_since_ms = None;
        st.speed_history.clear();
    }

    /// Проверяет буфер обмена на наличие валидной ссылки узла или HTTPS-подписки,
    /// которой ещё нет в активном профиле.
    pub async fn check_clipboard_candidate(&self) -> Option<ClipboardCandidate> {
        let text = crate::platform::read_clipboard_text()?;
        let trimmed = text.trim();
        if trimmed.is_empty() || trimmed.len() > 16_384 {
            return None;
        }
        let is_https = trimmed.starts_with("https://") && !trimmed.contains(char::is_whitespace);
        let is_node = !is_https && parse_node(trimmed, &ParseContext::default()).is_ok();
        if !is_https && !is_node {
            return None;
        }

        let lib = self.library.read().await;
        let already_exists = lib
            .items
            .iter()
            .any(|p| p.input == trimmed || p.list.iter().any(|item| item == trimmed));
        if already_exists {
            return None;
        }

        let label = if is_https {
            "Обнаружена ссылка на подписку".to_owned()
        } else {
            let proto = trimmed
                .split("://")
                .next()
                .unwrap_or("VPN")
                .to_ascii_uppercase();
            format!("Обнаружен ключ {proto}")
        };

        Some(ClipboardCandidate {
            raw: trimmed.to_owned(),
            is_subscription: is_https,
            label,
        })
    }

    /// Собирает список узлов активного профиля с кэшированными задержками для Автопилота.
    pub async fn collect_autopilot_candidates(&self) -> Vec<AutopilotNodeCandidate> {
        let lib = self.library.read().await;
        let lats = self.latencies_ms.read().await;
        let Some(profile) = usize::try_from(lib.active)
            .ok()
            .and_then(|i| lib.items.get(i))
        else {
            return Vec::new();
        };
        profile
            .list
            .iter()
            .enumerate()
            .map(|(index, raw_uri)| {
                let key = gudini_core::storage::favorite_key(raw_uri).unwrap_or_default();
                let latency_ms = lats.get(&key).copied().flatten();
                AutopilotNodeCandidate {
                    index,
                    favorite_key: key,
                    latency_ms,
                    jitter_ms: 0,
                    fail_count: 0,
                }
            })
            .collect()
    }

    /// Строит отчёт «Умный советник и Автопилот» на основе реальных метрик, процессов и конфига.
    pub async fn build_advisor_report(&self) -> AdvisorReportDto {
        let prefs = self.prefs.read().await.clone();
        let state = self.state.read().await.clone();
        let diag = diagnose_network(&self.paths.root.join(PROXY_GUARD_FILE_NAME));
        let running_processes: Vec<String> = gudini_core::routing::discover_running_apps()
            .into_iter()
            .filter(|a| a.running)
            .map(|a| a.file_name)
            .collect();

        let (active_protocol, active_transport) = match self.active_uri_and_hwid().await {
            Ok((uri, hwid)) => match parse_node(
                &uri,
                &ParseContext {
                    legacy_hwid: hwid,
                    hwid_override: None,
                },
            ) {
                Ok(n) => (
                    Some(n.protocol.display_name().to_owned()),
                    Some(n.canonical_uri.to_ascii_lowercase()),
                ),
                Err(_) => (None, None),
            },
            Err(_) => (None, None),
        };

        let real_delay_ms = state
            .active_latency_ms
            .and_then(|ms| u32::try_from(ms).ok());
        let input = AdvisorInput {
            network: prefs.Network.clone(),
            route_profile_custom: prefs.Routing.selected().custom,
            tcp_latency_ms: None,
            real_delay_ms,
            active_protocol,
            active_transport,
            active_country_code: state.active_country_code.clone(),
            running_processes,
            service_available: state.service_available,
            is_elevated: state.is_elevated,
            env_proxy_vars: diag.env_proxy_vars,
            orphaned_proxy_guard: diag.orphaned_proxy_guard,
            dns_leak_detected: None,
        };
        let advices = analyze_and_suggest(&input);
        let autopilot = self
            .autopilot
            .lock()
            .await
            .status_dto(prefs.Network.AutoNetwork, now_ms() / 1000);
        AdvisorReportDto { autopilot, advices }
    }

    /// Запускает фоновый поллер (1 раз в секунду).
    /// Пока окно уничтожено (`Destroy-on-Close`), НЕ вызывает `app.emit`,
    /// только обновляет `SpeedRingBuffer` и периодически (раз в 45 сек) сохраняет `traffic.json`.
    pub fn spawn_telemetry_poller(self, app_handle: tauri::AppHandle) {
        use tauri::{Emitter, Manager};

        tauri::async_runtime::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(1));
            let mut last_flush = Instant::now();
            let mut last_down = 0u64;
            let mut last_up = 0u64;
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            let mut last_sample_at: Option<Instant> = None;
            let mut last_icon_state: Option<([u8; 3], bool)> = None;
            let mut autopilot_tick: u64 = 0;
            let mut failed_samples = 0u8;

            loop {
                interval.tick().await;
                // Синхронизируем динамическую иконку трея и панели задач при любом изменении цвета или статуса
                {
                    let (accent_pref, hue, status, latency) = {
                        let p = self.prefs.read().await;
                        let s = self.state.read().await;
                        (
                            p.Accent.clone(),
                            s.active_accent_hue,
                            s.status,
                            s.active_latency_ms,
                        )
                    };
                    let rgb = crate::icon::resolve_accent_rgb(&accent_pref, hue, status, latency);
                    let connected = status == ConnectionStatus::Connected;
                    if last_icon_state != Some((rgb, connected)) {
                        crate::icon::sync_dynamic_icons(&app_handle, rgb, connected);
                        last_icon_state = Some((rgb, connected));
                    }
                }
                let api_opt = self.clash_api.lock().await.clone();
                let Some(api) = api_opt else {
                    failed_samples = 0;
                    last_down = 0;
                    last_up = 0;
                    last_sample_at = None;
                    continue;
                };

                match api.fetch_totals().await {
                    Ok(snap) => {
                        failed_samples = 0;
                        let now = Instant::now();
                        let elapsed_ms = last_sample_at
                            .map(|prev| now.duration_since(prev).as_millis() as u64)
                            .unwrap_or(1000);
                        let delta_down = snap.download_total.saturating_sub(last_down);
                        let delta_up = snap.upload_total.saturating_sub(last_up);
                        let point = compute_speed_point(
                            last_down,
                            last_up,
                            snap.download_total,
                            snap.upload_total,
                            elapsed_ms,
                            now_ms(),
                        );
                        last_down = snap.download_total;
                        last_up = snap.upload_total;
                        last_sample_at = Some(now);

                        // Обновление суточной статистики в памяти.
                        if delta_down > 0 || delta_up > 0 {
                            let day = today_key();
                            let mut hist = self.traffic.write().await;
                            let entry = hist.entry(day).or_insert(TrafficVolume { down: 0, up: 0 });
                            entry.down = entry.down.saturating_add(delta_down as i64);
                            entry.up = entry.up.saturating_add(delta_up as i64);
                        }

                        // Сброс на диск не чаще 1 раза в 45 сек.
                        if last_flush.elapsed() >= TRAFFIC_FLUSH_INTERVAL {
                            let copy = self.traffic.read().await.clone();
                            let _ = save_traffic(&self.paths.traffic_json, &copy);
                            last_flush = now;
                        }

                        let visible = app_handle
                            .get_webview_window("main")
                            .is_some_and(|w| !w.is_minimized().unwrap_or(false));
                        let snapshot = {
                            let mut st = self.state.write().await;
                            st.down_total_bytes = snap.download_total;
                            st.up_total_bytes = snap.upload_total;
                            st.speed_history.push(point);
                            visible.then(|| st.snapshot())
                        };

                        // Zero-RAM: отправляем событие ТОЛЬКО если окно реально существует.
                        if let Some(snapshot) = snapshot {
                            let _ = app_handle.emit("telemetry-tick", &snapshot);
                        }

                        // Периодическая проверка Автопилота (~каждые 7 сек) в режиме «Авто».
                        autopilot_tick = autopilot_tick.wrapping_add(1);
                        if autopilot_tick.is_multiple_of(7) {
                            let (auto_on, tls_frag, connected) = {
                                let p = self.prefs.read().await;
                                let s = self.state.read().await;
                                (
                                    p.Network.AutoNetwork,
                                    p.Network.TlsFragment,
                                    s.status == ConnectionStatus::Connected,
                                )
                            };
                            if auto_on && connected {
                                let candidates = self.collect_autopilot_candidates().await;
                                let current_idx = {
                                    let lib = self.library.read().await;
                                    usize::try_from(lib.active)
                                        .ok()
                                        .and_then(|i| {
                                            lib.items.get(i).map(|p| p.index.max(0) as usize)
                                        })
                                        .unwrap_or(0)
                                };
                                let real_delay_ms = self
                                    .state
                                    .read()
                                    .await
                                    .active_latency_ms
                                    .and_then(|v| u32::try_from(v).ok());
                                let sample = AutopilotHealthSample {
                                    now_secs: now_ms() / 1000,
                                    internet_reachable: true,
                                    tcp_latency_ms: None,
                                    real_delay_ms,
                                    current_server_index: current_idx,
                                    candidates,
                                    tls_fragment_enabled: tls_frag,
                                    clash_api_available: true,
                                };
                                let decision = self.autopilot.lock().await.evaluate(&sample);
                                match decision {
                                    AutopilotDecision::EnableTlsFragment { reason } => {
                                        let prefs_copy = {
                                            let mut p = self.prefs.write().await;
                                            p.Network.TlsFragment = true;
                                            p.Network.UtlsFingerprint = "randomized".to_owned();
                                            p.clone()
                                        };
                                        let _ = save_preferences(
                                            &self.paths.settings_json,
                                            &prefs_copy,
                                        );
                                        self.logs.write().await.push(
                                            "autopilot",
                                            &reason,
                                            now_ms(),
                                        );
                                        self.state.write().await.status_message = Some(reason);
                                    }
                                    AutopilotDecision::HotSwitchNode {
                                        target_index,
                                        reason,
                                        ..
                                    } => {
                                        {
                                            let mut lib = self.library.write().await;
                                            if let Some(profile) = usize::try_from(lib.active)
                                                .ok()
                                                .and_then(|i| lib.items.get_mut(i))
                                                && target_index < profile.list.len()
                                            {
                                                profile.index = target_index as i32;
                                            }
                                            let mut st = self.state.write().await;
                                            Self::apply_active_server_metadata(
                                                &mut st,
                                                &lib,
                                                &self.flags,
                                            );
                                            st.status_message = Some(reason.clone());
                                        }
                                        self.logs.write().await.push(
                                            "autopilot",
                                            &reason,
                                            now_ms(),
                                        );
                                    }
                                    AutopilotDecision::Hold { .. }
                                    | AutopilotDecision::WaitForInternet { .. } => {}
                                }
                            }
                        }
                    }
                    Err(err) => {
                        warn!(error = %err, "Clash API временно недоступен");
                        failed_samples = failed_samples.saturating_add(1);
                        if failed_samples >= 3 {
                            let _lock = self.lifecycle.lock().await;
                            if self.state.read().await.status != ConnectionStatus::Connected {
                                continue;
                            }
                            let stopped = if *self.using_service.read().await {
                                matches!(
                                    send_service_request(
                                        SERVICE_PIPE_NAME,
                                        &ServiceRequest::Status
                                    )
                                    .await,
                                    Ok(ServiceResponse::Status { running: false, .. })
                                )
                            } else {
                                self.local_session
                                    .lock()
                                    .await
                                    .as_mut()
                                    .is_some_and(CoreSession::has_exited)
                            };
                            if stopped {
                                let mut st = self.state.write().await;
                                st.status = ConnectionStatus::Interrupted;
                                st.connected_since_ms = None;
                                st.status_message = Some(
                                    "Ядро остановлено. Нажмите кнопку питания для отключения."
                                        .into(),
                                );
                                let _ = app_handle.emit("telemetry-tick", st.snapshot());
                            }
                        }
                    }
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lite_threshold_accounts_for_reserved_ram() {
        assert!(!low_memory(0));
        assert!(low_memory(7600 * 1024 * 1024));
        assert!(low_memory(8 << 30));
        assert!(!low_memory(16 << 30));
    }

    #[test]
    fn occupied_port_is_not_reused_or_closed() {
        let other = reserve_local_port(0).unwrap();
        let port = other.local_addr().unwrap().port();
        let selected = reserve_local_port(port).unwrap();
        assert_ne!(selected.local_addr().unwrap().port(), port);
        assert!(selected.local_addr().unwrap().ip().is_loopback());
        assert!(TcpListener::bind(other.local_addr().unwrap()).is_err());
        drop(other);
        assert_eq!(
            reserve_local_port(port)
                .unwrap()
                .local_addr()
                .unwrap()
                .port(),
            port
        );
    }
}
