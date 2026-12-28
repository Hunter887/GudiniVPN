//! Tauri IPC команды для Svelte 5 UI (`gudini-app`).
//! Бинарные PNG (флаги и иконки приложений) передаются через `tauri::ipc::Response` (без Base64).

use gudini_core::config::{Preferences, RouteRule, normalize_routes, save_preferences};
use gudini_core::cores::{
    ClashFlow, CoreBinaryKind, CoreManifestEntry, CoreVerificationStatus, JobObject, LogEntry,
    LogRingBuffer, spawn_stdin_process, verify_core_binary,
};
use gudini_core::diagnostics::{
    ExitCheckReport, NetworkDiagnosis, RepairReport, ServiceProbeResult, check_exit_ip,
    diagnose_network, generate_qr_svg, probe_service_pulse, repair_network,
};
use gudini_core::ping::{
    DEFAULT_PING_CONCURRENCY, PingBatchResponse, PingBatchSlot, PingMode, PingResult,
    build_singbox_ping_batch_config, ping_tls_handshake, probe_via_http_proxy,
    run_parallel_with_limit,
};
use gudini_core::protocols::{
    OutboundTarget, ParseContext, decode_subscription, fetch_subscription_url, is_subscription_url,
    parse_node,
};
use gudini_core::routing::{
    AppEntry, PROXY_GUARD_FILE_NAME, SmartPreset, build_smart_preset, discover_running_apps,
    hash_app_path,
};
use gudini_core::service_ipc::{SERVICE_PIPE_NAME, ServiceRequest, ServiceResponse, send_service_request};
use gudini_core::state::AppSnapshot;
use gudini_core::storage::{BackupData, Profile, ProfileLibrary, pack_backup, save_library, unpack_backup};
use serde::Serialize;
use tauri::State;
use tauri::ipc::Response as IpcResponse;

use crate::orchestrator::{AppRuntime, ClipboardCandidate};
use crate::platform::{
    launch_service_install_elevated, pick_file_dialog, save_file_dialog, write_clipboard_text,
};

#[derive(Debug, Clone, Serialize)]
pub struct ServerItemDto {
    pub index: usize,
    pub favorite_key: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub protocol: String,
    pub transport: String,
    pub country_code: String,
    pub country_name: String,
    pub raw_uri: String,
    pub accent_hex: String,
    pub latency_ms: Option<u32>,
    pub udp_only: bool,
    pub favorite: bool,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProfileDto {
    pub index: usize,
    pub name: String,
    pub input: String,
    pub server_count: usize,
    pub upload: u64,
    pub download: u64,
    pub total: u64,
    pub expires: i64,
    pub active: bool,
}

#[tauri::command]
pub async fn get_app_snapshot(runtime: State<'_, AppRuntime>) -> Result<AppSnapshot, String> {
    runtime.refresh_environment_flags().await;
    Ok(runtime.state.read().await.snapshot())
}

#[tauri::command]
pub async fn get_profiles(runtime: State<'_, AppRuntime>) -> Result<Vec<ProfileDto>, String> {
    let lib = runtime.library.read().await;
    let out = lib
        .items
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let name = if !p.alias.trim().is_empty() {
                p.alias.clone()
            } else if !p.title.trim().is_empty() {
                p.title.clone()
            } else {
                p.input.clone()
            };
            ProfileDto {
                index: i,
                name,
                input: p.input.clone(),
                server_count: p.list.len().max(usize::from(!p.input.is_empty())),
                upload: p.upload,
                download: p.download,
                total: p.total,
                expires: p.expires,
                active: i as i32 == lib.active,
            }
        })
        .collect();
    Ok(out)
}

#[tauri::command]
pub async fn get_servers(runtime: State<'_, AppRuntime>) -> Result<Vec<ServerItemDto>, String> {
    let lib = runtime.library.read().await;
    let latencies = runtime.latencies_ms.read().await;
    let Some(profile) = usize::try_from(lib.active)
        .ok()
        .and_then(|i| lib.items.get(i))
    else {
        return Ok(Vec::new());
    };
    let ctx = ParseContext {
        legacy_hwid: profile.hwid,
        hwid_override: None,
    };
    let raw_list: Vec<&String> = if profile.list.is_empty() && !profile.input.is_empty() {
        vec![&profile.input]
    } else {
        profile.list.iter().collect()
    };

    let mut out = Vec::with_capacity(raw_list.len());
    for (idx, raw) in raw_list.into_iter().enumerate() {
        if let Ok(node) = parse_node(raw, &ctx) {
            let title_source = if node.name.trim().is_empty() {
                node.host.as_str()
            } else {
                node.name.as_str()
            };
            let (code, cleaned) = runtime.flags.detect_country_with_host(title_source, &node.host);
            let accent = runtime.flags.accent_for(&code);
            let lat = latencies.get(&node.favorite_key).copied().flatten();
            let fav = profile.favorites.contains(&node.favorite_key);
            out.push(ServerItemDto {
                index: idx,
                favorite_key: node.favorite_key,
                name: if cleaned.is_empty() {
                    node.host.clone()
                } else {
                    cleaned
                },
                host: node.host,
                port: node.port,
                protocol: node.protocol.display_name().to_owned(),
                transport: node.transport_label,
                country_name: runtime.flags.country_name(&code).to_owned(),
                country_code: code,
                raw_uri: raw.clone(),
                accent_hex: accent.hex,
                latency_ms: lat,
                udp_only: node.protocol.is_udp_only(),
                favorite: fav,
                active: idx as i32 == profile.index,
            });
        }
    }
    Ok(out)
}

#[tauri::command]
pub async fn select_profile(
    index: usize,
    app: tauri::AppHandle,
    runtime: State<'_, AppRuntime>,
) -> Result<(), String> {
    let updated: ProfileLibrary = {
        let mut lib = runtime.library.write().await;
        if index >= lib.items.len() {
            return Err("Профиль не найден.".to_owned());
        }
        lib.active = index as i32;
        lib.clone()
    };
    save_library(&runtime.paths, &updated).map_err(|e| e.to_string())?;
    let mut st = runtime.state.write().await;
    AppRuntime::apply_active_server_metadata(&mut st, &updated, &runtime.flags);
    drop(st);
    crate::sync_runtime_icons(&app, runtime.inner());
    Ok(())
}

#[tauri::command]
pub async fn select_server(
    index: usize,
    app: tauri::AppHandle,
    runtime: State<'_, AppRuntime>,
) -> Result<(), String> {
    let updated: ProfileLibrary = {
        let mut lib = runtime.library.write().await;
        let active_idx = usize::try_from(lib.active)
            .map_err(|_| "Нет активного профиля.".to_owned())?;
        let profile = lib
            .items
            .get_mut(active_idx)
            .ok_or_else(|| "Нет активного профиля.".to_owned())?;
        if !profile.list.is_empty() && index >= profile.list.len() {
            return Err("Сервер не найден.".to_owned());
        }
        profile.index = index as i32;
        lib.clone()
    };
    save_library(&runtime.paths, &updated).map_err(|e| e.to_string())?;
    let active_lat = {
        let lib = &updated;
        if let Some(profile) = usize::try_from(lib.active)
            .ok()
            .and_then(|i| lib.items.get(i))
        {
            let raw = if profile.list.is_empty() && !profile.input.is_empty() {
                Some(&profile.input)
            } else {
                usize::try_from(profile.index)
                    .ok()
                    .and_then(|i| profile.list.get(i))
            };
            if let Some(uri) = raw {
                let ctx = ParseContext {
                    legacy_hwid: profile.hwid,
                    hwid_override: None,
                };
                if let Ok(node) = parse_node(uri, &ctx) {
                    runtime
                        .latencies_ms
                        .read()
                        .await
                        .get(&node.favorite_key)
                        .copied()
                        .flatten()
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        }
    };
    let mut st = runtime.state.write().await;
    AppRuntime::apply_active_server_metadata(&mut st, &updated, &runtime.flags);
    st.active_latency_ms = active_lat.map(|v| v as i32);
    drop(st);
    crate::sync_runtime_icons(&app, runtime.inner());
    Ok(())
}

#[tauri::command]
pub async fn import_subscription(
    input: String,
    alias: Option<String>,
    runtime: State<'_, AppRuntime>,
) -> Result<usize, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("Вставьте ссылку или ключ.".to_owned());
    }
    let clean_alias = alias.unwrap_or_default().trim().to_owned();

    if is_subscription_url(trimmed) {
        let fetched = fetch_subscription_url(trimmed)
            .await
            .map_err(|e| e.to_string())?;
        let count = fetched.nodes.len();
        let updated: ProfileLibrary = {
            let mut lib = runtime.library.write().await;
            if let Some((pos, existing)) = lib
                .items
                .iter_mut()
                .enumerate()
                .find(|(_, p)| p.input == trimmed)
            {
                existing.list = fetched.nodes;
                if let Some(title) = fetched.title {
                    existing.title = title;
                } else if existing.title.trim().is_empty() {
                    existing.title = format!("Подписка · {count} серверов");
                }
                if !clean_alias.is_empty() {
                    existing.alias = clean_alias;
                }
                existing.upload = fetched.upload;
                existing.download = fetched.download;
                existing.total = fetched.total;
                existing.expires = fetched.expires;
                existing.next_refresh = fetched.next_refresh;
                if existing.index < 0 || existing.index as usize >= existing.list.len() {
                    existing.index = 0;
                }
                lib.active = pos as i32;
            } else {
                let profile = Profile {
                    input: trimmed.to_owned(),
                    title: fetched
                        .title
                        .unwrap_or_else(|| format!("Подписка · {count} серверов")),
                    alias: clean_alias,
                    list: fetched.nodes,
                    index: 0,
                    hwid: false,
                    upload: fetched.upload,
                    download: fetched.download,
                    total: fetched.total,
                    expires: fetched.expires,
                    next_refresh: fetched.next_refresh,
                    ..Profile::default()
                };
                lib.items.push(profile);
                lib.active = (lib.items.len() - 1) as i32;
            }
            lib.clone()
        };
        save_library(&runtime.paths, &updated).map_err(|e| e.to_string())?;
        let mut st = runtime.state.write().await;
        AppRuntime::apply_active_server_metadata(&mut st, &updated, &runtime.flags);
        return Ok(count);
    }

    let nodes = decode_subscription(trimmed, &ParseContext::default()).map_err(|e| e.to_string())?;
    let count = nodes.len();
    let updated: ProfileLibrary = {
        let mut lib = runtime.library.write().await;
        let profile = if count == 1 {
            Profile {
                input: nodes[0].clone(),
                alias: clean_alias,
                index: 0,
                ..Profile::default()
            }
        } else {
            Profile {
                input: format!("local://{}", uuid::Uuid::new_v4().simple()),
                title: format!("Импорт · {count} серверов"),
                alias: clean_alias,
                list: nodes,
                index: 0,
                ..Profile::default()
            }
        };
        lib.items.push(profile);
        lib.active = (lib.items.len() - 1) as i32;
        lib.clone()
    };
    save_library(&runtime.paths, &updated).map_err(|e| e.to_string())?;
    let mut st = runtime.state.write().await;
    AppRuntime::apply_active_server_metadata(&mut st, &updated, &runtime.flags);
    Ok(count)
}

#[tauri::command]
pub async fn connect_vpn(
    app: tauri::AppHandle,
    runtime: State<'_, AppRuntime>,
) -> Result<(), String> {
    let res = runtime.connect().await.map_err(|e| e.to_string());
    crate::sync_runtime_icons(&app, runtime.inner());
    res
}

#[tauri::command]
pub async fn disconnect_vpn(
    app: tauri::AppHandle,
    runtime: State<'_, AppRuntime>,
) -> Result<(), String> {
    runtime.disconnect().await;
    crate::sync_runtime_icons(&app, runtime.inner());
    Ok(())
}

#[tauri::command]
pub async fn set_network_mode(mode: String, runtime: State<'_, AppRuntime>) -> Result<(), String> {
    let prefs_copy = {
        let mut prefs = runtime.prefs.write().await;
        match mode.as_str() {
            "tun" => {
                prefs.Network.AutoNetwork = false;
                prefs.Network.Tun = true;
                prefs.Network.Proxy = false;
            }
            "proxy" => {
                prefs.Network.AutoNetwork = false;
                prefs.Network.Tun = false;
                prefs.Network.Proxy = true;
            }
            "local" | "auto" => {
                prefs.Network.AutoNetwork = true;
                prefs.Network.StrictShield = true;
                prefs.Network.Tun = false;
                prefs.Network.Proxy = false;
            }
            _ => return Err("Неизвестный сетевой режим.".to_owned()),
        }
        prefs.Network.normalize();
        let label = prefs.Network.mode_label().to_owned();
        runtime.state.write().await.mode = label;
        prefs.clone()
    };
    save_preferences(&runtime.paths.settings_json, &prefs_copy).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn apply_smart_preset(
    preset: SmartPreset,
    selected_apps: Vec<String>,
    runtime: State<'_, AppRuntime>,
) -> Result<(), String> {
    let profile = build_smart_preset(preset, &selected_apps);
    let prefs_copy = {
        let mut prefs = runtime.prefs.write().await;
        *prefs.Routing.selected_mut() = profile;
        prefs.clone()
    };
    save_preferences(&runtime.paths.settings_json, &prefs_copy).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_settings(runtime: State<'_, AppRuntime>) -> Result<Preferences, String> {
    Ok(runtime.prefs.read().await.clone())
}

#[tauri::command]
pub async fn save_settings(
    mut settings: Preferences,
    app: tauri::AppHandle,
    runtime: State<'_, AppRuntime>,
) -> Result<(), String> {
    settings.Network.normalize();
    settings.normalize_theme();
    gudini_core::config::normalize_routes(&mut settings).map_err(|e| e.to_string())?;
    save_preferences(&runtime.paths.settings_json, &settings).map_err(|e| e.to_string())?;
    {
        let mut st = runtime.state.write().await;
        st.to_tray = settings.ToTray;
        st.mode = settings.Network.mode_label().to_owned();
    }
    let recommended = runtime.state.read().await.lite_recommended;
    let lite = settings.PerformanceMode.is_lite(recommended);
    let was_lite = runtime.prefs.read().await.PerformanceMode.is_lite(recommended);
    *runtime.prefs.write().await = settings;
    if lite != was_lite {
        use tauri::Manager;
        if let Some(window) = app.get_webview_window("main") {
            crate::apply_native_vibrancy(&window, lite);
        }
    }
    crate::sync_runtime_icons(&app, runtime.inner());
    Ok(())
}

#[tauri::command]
pub async fn get_logs(runtime: State<'_, AppRuntime>) -> Result<Vec<LogEntry>, String> {
    if *runtime.using_service.read().await
        && let Ok(ServiceResponse::Logs { entries }) =
            send_service_request(SERVICE_PIPE_NAME, &ServiceRequest::GetLogs).await
        {
            return Ok(entries);
        }
    Ok(runtime.logs.read().await.entries())
}

#[tauri::command]
pub async fn get_connections(runtime: State<'_, AppRuntime>) -> Result<Vec<ClashFlow>, String> {
    let api_opt = runtime.clash_api.lock().await.clone();
    let Some(api) = api_opt else {
        return Ok(Vec::new());
    };
    let snap = api.fetch_connections().await.map_err(|e| e.to_string())?;
    Ok(snap.connections.unwrap_or_default())
}

#[tauri::command]
pub async fn ping_all_servers(
    only_index: Option<usize>,
    expected_key: Option<String>,
    runtime: State<'_, AppRuntime>,
) -> Result<PingBatchResponse, String> {
    let (items, legacy_hwid) = {
        let lib = runtime.library.read().await;
        let Some(p) = usize::try_from(lib.active)
            .ok()
            .and_then(|i| lib.items.get(i))
        else {
            return Ok(PingBatchResponse {
                results: Vec::new(),
                method: "tls".to_owned(),
                warning: None,
            });
        };
        let list = if p.list.is_empty() && !p.input.is_empty() {
            vec![p.input.clone()]
        } else {
            p.list.clone()
        };
        (list, p.hwid)
    };

    let ctx = ParseContext {
        legacy_hwid,
        hwid_override: None,
    };
    let parsed_nodes: Vec<(usize, gudini_core::protocols::ParsedNode)> = items
        .iter()
        .enumerate()
        .filter(|(i, _)| only_index.is_none_or(|idx| idx == *i))
        .filter_map(|(i, raw)| parse_node(raw, &ctx).ok().map(|n| (i, n)))
        .filter(|(_, n)| expected_key.as_ref().is_none_or(|key| key == &n.favorite_key))
        .collect();

    let key_by_index: std::collections::HashMap<usize, String> = parsed_nodes
        .iter()
        .map(|(i, n)| (*i, n.favorite_key.clone()))
        .collect();

    let singbox_exe = runtime.core_dir.join("sing-box.exe");
    let ping_mode = PingMode::from_i32(runtime.prefs.read().await.PingMethod);

    let extract_sni = |node: &gudini_core::protocols::ParsedNode| -> Option<String> {
        let query = node
            .canonical_uri
            .split_once('?')
            .map(|(_, rest)| rest.split('#').next().unwrap_or(rest))
            .unwrap_or("");
        query
            .split('&')
            .find_map(|pair| {
                let (k, v) = pair.split_once('=')?;
                if k.eq_ignore_ascii_case("sni") && !v.trim().is_empty() {
                    Some(v.trim().to_owned())
                } else {
                    None
                }
            })
            .or_else(|| Some(node.host.clone()))
    };

    // 1. Полноценный Core 204 батч-замер, если рядом есть `core/sing-box.exe`
    let (results, method, warning) = if singbox_exe.exists() && ping_mode != PingMode::Tcp {
        let mut slots = Vec::new();
        let mut bridge_or_udp_indices = Vec::new();
        for (idx, node) in &parsed_nodes {
            if node.protocol.is_udp_only() {
                bridge_or_udp_indices.push((*idx, true, None, None));
                continue;
            }
            if let OutboundTarget::SingBox(val) = &node.outbound
                && let Ok(listener) = std::net::TcpListener::bind("127.0.0.1:0")
                    && let Ok(addr) = listener.local_addr() {
                        drop(listener);
                        slots.push((
                            PingBatchSlot {
                                index: *idx,
                                tag: format!("n{idx}"),
                                listen_port: addr.port(),
                            },
                            val.clone(),
                        ));
                        continue;
                    }
            let sni = extract_sni(node);
            bridge_or_udp_indices.push((*idx, false, Some((node.host.clone(), node.port)), sni));
        }

        let mut core_results = Vec::new();
        let batch_user = "gudini";
        let batch_pass = uuid::Uuid::new_v4().simple().to_string();

        if !slots.is_empty()
            && let (Ok(cfg), Ok(job)) = (
                build_singbox_ping_batch_config(&slots, batch_user, &batch_pass),
                JobObject::new(),
            ) {
                let logs = std::sync::Arc::new(tokio::sync::RwLock::new(LogRingBuffer::default()));
                let spawned = spawn_stdin_process(
                    &singbox_exe,
                    &["run", "-c", "stdin", "--disable-color"],
                    Some(&runtime.core_dir),
                    &cfg,
                    &job,
                    "sing-box-ping",
                    logs,
                )
                .await;

                if let Ok(mut child) = spawned {
                    // Короткое ожидание готовности первого локального порта (до 1.5 сек).
                    let probe_port = slots[0].0.listen_port;
                    for _ in 0..30 {
                        if tokio::net::TcpStream::connect(("127.0.0.1", probe_port))
                            .await
                            .is_ok()
                        {
                            break;
                        }
                        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                    }

                    let work: Vec<(usize, u16, String)> = slots
                        .iter()
                        .map(|(s, _)| (s.index, s.listen_port, batch_pass.clone()))
                        .collect();

                    core_results = run_parallel_with_limit(
                        work,
                        DEFAULT_PING_CONCURRENCY,
                        move |(idx, port, pass)| async move {
                            let ms = probe_via_http_proxy(
                                port,
                                Some(("gudini", &pass)),
                                ping_mode,
                                std::time::Duration::from_millis(4500),
                            )
                            .await;
                            PingResult {
                                index: idx,
                                latency_ms: ms,
                                udp_only: false,
                                method: "core_204".to_owned(),
                            }
                        },
                    )
                    .await;

                    let _ = child.kill().await;
                    let _ = child.wait().await;
                }
            }

        // Остальные узлы (UDP-only или мосты без sing-box)
        let extra = run_parallel_with_limit(
            bridge_or_udp_indices,
            DEFAULT_PING_CONCURRENCY,
            |(idx, udp_only, hp, sni)| async move {
                if udp_only {
                    return PingResult {
                        index: idx,
                        latency_ms: None,
                        udp_only: true,
                        method: "udp".to_owned(),
                    };
                }
                let ms = match hp {
                    Some((host, port)) => {
                        ping_tls_handshake(
                            &host,
                            port,
                            sni.as_deref(),
                            std::time::Duration::from_millis(3500),
                        )
                        .await
                    }
                    None => None,
                };
                PingResult {
                    index: idx,
                    latency_ms: ms,
                    udp_only: false,
                    method: "tls".to_owned(),
                }
            },
        )
        .await;

        let mut merged = core_results;
        merged.extend(extra);
        merged.sort_by_key(|r| r.index);
        (merged, "core_204".to_owned(), None)
    } else {
        // 2. Честный TLS ServerHello фоллбэк (пропускает локальный TCP SYN-ACK стороннего TUN).
        let work: Vec<(usize, String, u16, Option<String>, bool)> = parsed_nodes
            .into_iter()
            .map(|(i, n)| {
                let sni = extract_sni(&n);
                (i, n.host, n.port, sni, n.protocol.is_udp_only())
            })
            .collect();

        let tls_results = run_parallel_with_limit(
            work,
            DEFAULT_PING_CONCURRENCY,
            |(idx, host, port, sni, udp_only)| async move {
                if udp_only {
                    return PingResult {
                        index: idx,
                        latency_ms: None,
                        udp_only: true,
                        method: "udp".to_owned(),
                    };
                }
                let ms = ping_tls_handshake(
                    &host,
                    port,
                    sni.as_deref(),
                    std::time::Duration::from_millis(3500),
                )
                .await;
                PingResult {
                    index: idx,
                    latency_ms: ms,
                    udp_only: false,
                    method: "tls".to_owned(),
                }
            },
        )
        .await;

        let warn = if !singbox_exe.exists() {
            Some("Ядра в core/ не найдены — показан реальный TLS ServerHello отклик узлов.".to_owned())
        } else {
            None
        };
        (tls_results, "tls".to_owned(), warn)
    };

    let mut lat_map = runtime.latencies_ms.write().await;
    for r in &results {
        if let Some(key) = key_by_index.get(&r.index) {
            lat_map.insert(key.clone(), r.latency_ms);
        }
    }
    let active_lat = {
        let lib = runtime.library.read().await;
        usize::try_from(lib.active)
            .ok()
            .and_then(|i| lib.items.get(i))
            .and_then(|p| usize::try_from(p.index).ok())
            .and_then(|idx| key_by_index.get(&idx))
            .and_then(|k| lat_map.get(k).copied().flatten())
    };
    drop(lat_map);
    if active_lat.is_some() {
        runtime.state.write().await.active_latency_ms = active_lat.map(|v| v as i32);
    }

    Ok(PingBatchResponse {
        results,
        method,
        warning,
    })
}

#[tauri::command]
pub fn list_running_apps() -> Vec<AppEntry> {
    discover_running_apps()
}

#[tauri::command]
pub fn diagnose_network_cmd(runtime: State<'_, AppRuntime>) -> NetworkDiagnosis {
    let guard_path = runtime.paths.root.join(PROXY_GUARD_FILE_NAME);
    diagnose_network(&guard_path)
}

#[tauri::command]
pub async fn repair_network_cmd(runtime: State<'_, AppRuntime>) -> Result<RepairReport, String> {
    runtime.disconnect().await;
    let guard_path = runtime.paths.root.join(PROXY_GUARD_FILE_NAME);
    if *runtime.using_service.read().await
        && let Ok(ServiceResponse::Repaired { report }) = send_service_request(
            SERVICE_PIPE_NAME,
            &ServiceRequest::RepairNetwork {
                guard_path: guard_path.to_string_lossy().into_owned(),
            },
        )
        .await
        {
            return Ok(report);
        }
    repair_network(&guard_path).map_err(|e| e.to_string())
}

/// Возвращает сырые PNG-байты флага через `tauri::ipc::Response` (без Base64 overhead).
#[tauri::command]
pub fn get_flag_png(code: String, runtime: State<'_, AppRuntime>) -> IpcResponse {
    let bytes = runtime.flags.png_for(&code).unwrap_or(&[]).to_vec();
    IpcResponse::new(bytes)
}

/// Возвращает кэшированные (или лениво извлечённые через WinAPI) PNG-байты иконки приложения.
#[tauri::command]
pub async fn get_app_icon_png(
    path_hash: String,
    exe_path: Option<String>,
    runtime: State<'_, AppRuntime>,
) -> Result<IpcResponse, String> {
    let bytes = runtime
        .icon_cache
        .write()
        .await
        .resolve_or_extract(&path_hash, exe_path.as_deref())
        .unwrap_or_default();
    Ok(IpcResponse::new(bytes))
}

#[tauri::command]
pub async fn check_clipboard_import(
    runtime: State<'_, AppRuntime>,
) -> Result<Option<ClipboardCandidate>, String> {
    Ok(runtime.check_clipboard_candidate().await)
}

#[tauri::command]
pub async fn copy_terminal_proxy(shell: Option<String>, runtime: State<'_, AppRuntime>) -> Result<String, String> {
    let port = runtime.state.read().await.mixed_port
        .ok_or("Сначала подключитесь к серверу Gudini.")?;
    let addr = format!("http://127.0.0.1:{port}");
    let text = match shell.as_deref() {
        Some("cmd") => format!("set HTTP_PROXY={addr}&& set HTTPS_PROXY={addr}"),
        Some("bash") => format!("export HTTP_PROXY=\"{addr}\" HTTPS_PROXY=\"{addr}\""),
        Some("git") => format!("git config --global http.proxy {addr}"),
        _ => format!("$env:HTTP_PROXY=\"{addr}\"; $env:HTTPS_PROXY=\"{addr}\""),
    };
    write_clipboard_text(&text).map_err(|e| e.to_string())?;
    Ok(text)
}

#[derive(Debug, Clone, Serialize)]
pub struct CoreBinaryStatusDto {
    pub name: String,
    pub present: bool,
    pub valid_sha256: Option<bool>,
    pub status: String,
}

#[tauri::command]
pub fn get_core_binaries_status_cmd(runtime: State<'_, AppRuntime>) -> Vec<CoreBinaryStatusDto> {
    let mut expected = std::collections::HashMap::new();
    expected.insert(
        CoreBinaryKind::SingBox.file_name().to_owned(),
        "3b05bed4dcbfcaf2cea3de786486d8bcc0354582b104a31db67c3a7c27ff9b2c".to_owned(),
    );
    expected.insert(
        CoreBinaryKind::Xray.file_name().to_owned(),
        "1ca7a2cf61ba2c5d20b21a80d405b57933939751081cb289f07bd8ddf7cc3185".to_owned(),
    );
    expected.insert(
        CoreBinaryKind::Mihomo.file_name().to_owned(),
        "c9fd94ddd922bbf0151d046f3b3db4f4be02da9f8bfc32cf288acde0cd507f27".to_owned(),
    );

    let manifest_path = runtime.core_dir.join("manifest.json");
    if let Ok(raw) = std::fs::read_to_string(&manifest_path)
        && let Ok(entries) = serde_json::from_str::<Vec<CoreManifestEntry>>(&raw) {
            for e in entries {
                expected.insert(
                    e.kind.file_name().to_owned(),
                    e.sha256.trim().to_ascii_lowercase(),
                );
            }
        }

    [
        CoreBinaryKind::SingBox,
        CoreBinaryKind::Xray,
        CoreBinaryKind::Mihomo,
    ]
    .into_iter()
    .map(|kind| {
        let name = kind.file_name().to_owned();
        let path = runtime.core_dir.join(&name);
        let exp = expected.get(&name).map(String::as_str).unwrap_or("");
        match verify_core_binary(&path, exp) {
            Ok(CoreVerificationStatus::Valid) => CoreBinaryStatusDto {
                name,
                present: true,
                valid_sha256: Some(true),
                status: "valid".to_owned(),
            },
            Ok(CoreVerificationStatus::HashMismatch { .. }) => CoreBinaryStatusDto {
                name,
                present: true,
                valid_sha256: Some(false),
                status: "mismatch".to_owned(),
            },
            _ => CoreBinaryStatusDto {
                name,
                present: false,
                valid_sha256: None,
                status: "missing".to_owned(),
            },
        }
    })
    .collect()
}

#[tauri::command]
pub fn open_core_folder_cmd(runtime: State<'_, AppRuntime>) -> Result<(), String> {
    std::fs::create_dir_all(&runtime.core_dir)
        .map_err(|e| format!("Не удалось создать папку core: {e}"))?;
    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe")
            .arg(&runtime.core_dir)
            .spawn()
            .map_err(|e| format!("Не удалось открыть папку core: {e}"))?;
    }
    Ok(())
}

#[tauri::command]
pub fn install_service_elevated(runtime: State<'_, AppRuntime>) -> Result<(), String> {
    launch_service_install_elevated(&runtime.service_exe).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn toggle_favorite(index: usize, runtime: State<'_, AppRuntime>) -> Result<bool, String> {
    let (updated, now_fav) = {
        let mut lib = runtime.library.write().await;
        let active_idx = usize::try_from(lib.active)
            .map_err(|_| "Нет активного профиля.".to_owned())?;
        let profile = lib
            .items
            .get_mut(active_idx)
            .ok_or_else(|| "Нет активного профиля.".to_owned())?;
        let raw = if profile.list.is_empty() && index == 0 && !profile.input.is_empty() {
            profile.input.clone()
        } else {
            profile
                .list
                .get(index)
                .cloned()
                .ok_or_else(|| "Сервер не найден.".to_owned())?
        };
        let ctx = ParseContext {
            legacy_hwid: profile.hwid,
            hwid_override: None,
        };
        let node = parse_node(&raw, &ctx).map_err(|e| e.to_string())?;
        let key = node.favorite_key;
        let now_fav = if let Some(pos) = profile.favorites.iter().position(|f| f == &key) {
            profile.favorites.remove(pos);
            false
        } else {
            profile.favorites.push(key);
            true
        };
        (lib.clone(), now_fav)
    };
    save_library(&runtime.paths, &updated).map_err(|e| e.to_string())?;
    Ok(now_fav)
}

#[tauri::command]
pub async fn refresh_profile(index: usize, runtime: State<'_, AppRuntime>) -> Result<usize, String> {
    let url = {
        let lib = runtime.library.read().await;
        let profile = lib
            .items
            .get(index)
            .ok_or_else(|| "Профиль не найден.".to_owned())?;
        if !is_subscription_url(&profile.input) {
            return Err("Этот профиль не является обновляемой HTTPS-подпиской.".to_owned());
        }
        profile.input.clone()
    };

    let fetched = fetch_subscription_url(&url)
        .await
        .map_err(|e| e.to_string())?;
    let count = fetched.nodes.len();

    let updated = {
        let mut lib = runtime.library.write().await;
        let profile = lib
            .items
            .get_mut(index)
            .ok_or_else(|| "Профиль не найден.".to_owned())?;
        profile.list = fetched.nodes;
        if let Some(title) = fetched.title {
            profile.title = title;
        }
        profile.upload = fetched.upload;
        profile.download = fetched.download;
        profile.total = fetched.total;
        profile.expires = fetched.expires;
        profile.next_refresh = fetched.next_refresh;
        if profile.index < 0 || profile.index as usize >= profile.list.len() {
            profile.index = 0;
        }
        lib.clone()
    };
    save_library(&runtime.paths, &updated).map_err(|e| e.to_string())?;
    let mut st = runtime.state.write().await;
    AppRuntime::apply_active_server_metadata(&mut st, &updated, &runtime.flags);
    Ok(count)
}

#[tauri::command]
pub async fn rename_profile(
    index: usize,
    alias: String,
    runtime: State<'_, AppRuntime>,
) -> Result<(), String> {
    let updated = {
        let mut lib = runtime.library.write().await;
        let profile = lib
            .items
            .get_mut(index)
            .ok_or_else(|| "Профиль не найден.".to_owned())?;
        profile.alias = alias.trim().chars().take(80).collect();
        lib.clone()
    };
    save_library(&runtime.paths, &updated).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn delete_profile(index: usize, runtime: State<'_, AppRuntime>) -> Result<(), String> {
    let updated = {
        let mut lib = runtime.library.write().await;
        if index >= lib.items.len() {
            return Err("Профиль не найден.".to_owned());
        }
        lib.items.remove(index);
        if lib.items.is_empty() {
            lib.active = -1;
        } else if lib.active as usize >= lib.items.len() {
            lib.active = (lib.items.len() - 1) as i32;
        } else if (index as i32) < lib.active {
            lib.active -= 1;
        }
        lib.clone()
    };
    save_library(&runtime.paths, &updated).map_err(|e| e.to_string())?;
    let mut st = runtime.state.write().await;
    AppRuntime::apply_active_server_metadata(&mut st, &updated, &runtime.flags);
    Ok(())
}

#[tauri::command]
pub fn generate_qr_svg_cmd(payload: String) -> Result<String, String> {
    generate_qr_svg(&payload).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn probe_services_cmd(
    runtime: State<'_, AppRuntime>,
) -> Result<Vec<ServiceProbeResult>, String> {
    let proxy_port = runtime.state.read().await.mixed_port;
    Ok(probe_service_pulse(proxy_port).await)
}

#[tauri::command]
pub async fn check_exit_ip_cmd(
    runtime: State<'_, AppRuntime>,
) -> Result<ExitCheckReport, String> {
    let proxy_port = runtime.state.read().await.mixed_port;
    Ok(check_exit_ip(proxy_port).await)
}

#[tauri::command]
pub fn pick_exe_file_cmd() -> Result<Option<AppEntry>, String> {
    let Some(path) = pick_file_dialog(
        "Выберите приложение (.exe)",
        "Приложения Windows (*.exe)",
        "*.exe",
    ) else {
        return Ok(None);
    };
    let name = std::path::Path::new(&path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("App")
        .to_owned();
    let path_hash = hash_app_path(&path);
    Ok(Some(AppEntry {
        file_name: path,
        name,
        running: false,
        path_hash,
    }))
}

#[tauri::command]
pub async fn export_backup_gudini_cmd(
    runtime: State<'_, AppRuntime>,
) -> Result<Option<String>, String> {
    let Some(dest) = save_file_dialog(
        "Сохранить резервную копию Gudini",
        "Резервная копия Gudini (*.gudini)",
        "*.gudini",
        "Gudini-backup.gudini",
    ) else {
        return Ok(None);
    };
    let data = BackupData {
        version: 1,
        settings: runtime.prefs.read().await.clone(),
        profiles: runtime.library.read().await.clone(),
        startup: false,
    };
    let encrypted = pack_backup(&data).map_err(|e| e.to_string())?;
    std::fs::write(&dest, encrypted).map_err(|e| format!("Не удалось записать бэкап: {e}"))?;
    Ok(Some(dest))
}

#[tauri::command]
pub async fn import_backup_gudini_cmd(
    runtime: State<'_, AppRuntime>,
) -> Result<Option<String>, String> {
    let Some(src) = pick_file_dialog(
        "Восстановить из резервной копии Gudini",
        "Резервная копия Gudini (*.gudini)",
        "*.gudini",
    ) else {
        return Ok(None);
    };
    let bytes = std::fs::read(&src).map_err(|e| format!("Не удалось прочитать файл: {e}"))?;
    let data = unpack_backup(&bytes).map_err(|e| e.to_string())?;
    save_preferences(&runtime.paths.settings_json, &data.settings).map_err(|e| e.to_string())?;
    save_library(&runtime.paths, &data.profiles).map_err(|e| e.to_string())?;

    *runtime.prefs.write().await = data.settings.clone();
    *runtime.library.write().await = data.profiles.clone();
    let mut st = runtime.state.write().await;
    st.mode = data.settings.Network.mode_label().to_owned();
    st.to_tray = data.settings.ToTray;
    AppRuntime::apply_active_server_metadata(&mut st, &data.profiles, &runtime.flags);
    Ok(Some(src))
}

#[tauri::command]
pub async fn upsert_route_rule_cmd(
    kind: String,
    target: String,
    action: String,
    title: Option<String>,
    runtime: State<'_, AppRuntime>,
) -> Result<Preferences, String> {
    let clean_target = target.trim().to_owned();
    if clean_target.is_empty() {
        return Err("Пустая цель правила.".to_owned());
    }
    let prefs_copy = {
        let mut prefs = runtime.prefs.write().await;
        let profile = prefs.Routing.selected_mut();
        profile.custom = true;
        if let Some(existing) = profile
            .entries
            .iter_mut()
            .find(|r| r.kind == kind && r.target.eq_ignore_ascii_case(&clean_target))
        {
            existing.action = action;
            if title.is_some() {
                existing.title = title;
            }
        } else {
            profile.entries.push(RouteRule {
                kind,
                target: clean_target,
                action,
                title,
                server: None,
            });
        }
        normalize_routes(&mut prefs).map_err(|e| e.to_string())?;
        prefs.clone()
    };
    save_preferences(&runtime.paths.settings_json, &prefs_copy).map_err(|e| e.to_string())?;
    Ok(prefs_copy)
}

#[tauri::command]
pub async fn remove_route_rule_cmd(
    kind: String,
    target: String,
    runtime: State<'_, AppRuntime>,
) -> Result<Preferences, String> {
    let prefs_copy = {
        let mut prefs = runtime.prefs.write().await;
        let profile = prefs.Routing.selected_mut();
        profile
            .entries
            .retain(|r| !(r.kind == kind && r.target.eq_ignore_ascii_case(&target)));
        normalize_routes(&mut prefs).map_err(|e| e.to_string())?;
        prefs.clone()
    };
    save_preferences(&runtime.paths.settings_json, &prefs_copy).map_err(|e| e.to_string())?;
    Ok(prefs_copy)
}

#[tauri::command]
pub async fn select_route_profile_cmd(
    index: usize,
    runtime: State<'_, AppRuntime>,
) -> Result<Preferences, String> {
    let prefs_copy = {
        let mut prefs = runtime.prefs.write().await;
        if index >= prefs.Routing.profiles.len() {
            return Err("Профиль маршрутизации не найден.".to_owned());
        }
        prefs.Routing.current = index as i32;
        prefs.clone()
    };
    save_preferences(&runtime.paths.settings_json, &prefs_copy).map_err(|e| e.to_string())?;
    Ok(prefs_copy)
}

#[tauri::command]
pub async fn get_advisor_report_cmd(
    runtime: State<'_, AppRuntime>,
) -> Result<crate::orchestrator::AdvisorReportDto, String> {
    Ok(runtime.build_advisor_report().await)
}

#[tauri::command]
pub async fn apply_advice_action_cmd(
    action: gudini_core::diagnostics::AdviceAction,
    runtime: State<'_, AppRuntime>,
) -> Result<Preferences, String> {
    use gudini_core::diagnostics::AdviceAction;
    match action {
        AdviceAction::RepairNetwork => {
            let guard = runtime.paths.root.join(PROXY_GUARD_FILE_NAME);
            repair_network(&guard).map_err(|e| e.to_string())?;
            return Ok(runtime.prefs.read().await.clone());
        }
        AdviceAction::InstallService => {
            crate::platform::launch_service_install_elevated(&runtime.service_exe)
                .map_err(|e| e.to_string())?;
            return Ok(runtime.prefs.read().await.clone());
        }
        _ => {}
    }

    let prefs_copy = {
        let mut prefs = runtime.prefs.write().await;
        match action {
            AdviceAction::EnableTlsFragment => {
                prefs.Network.TlsFragment = true;
                prefs.Network.UtlsFingerprint = "randomized".to_owned();
            }
            AdviceAction::OptimizeGaming => {
                prefs.Network.Mux = false;
                let profile = prefs.Routing.selected_mut();
                *profile = build_smart_preset(SmartPreset::Gaming, &[]);
                normalize_routes(&mut prefs).map_err(|e| e.to_string())?;
            }
            AdviceAction::DisableOverheadMux => {
                prefs.Network.Mux = false;
            }
            AdviceAction::EnableAiUnlock => {
                prefs.Network.Ai = true;
            }
            AdviceAction::EnableStrictShieldSafeMtu => {
                prefs.Network.StrictShield = true;
                prefs.Network.Retry = true;
            }
            AdviceAction::SwitchToAutopilot => {
                prefs.Network.AutoNetwork = true;
                prefs.Network.StrictShield = true;
            }
            AdviceAction::RepairNetwork | AdviceAction::InstallService => unreachable!(),
        }
        prefs.Network.normalize();
        prefs.clone()
    };
    save_preferences(&runtime.paths.settings_json, &prefs_copy).map_err(|e| e.to_string())?;
    Ok(prefs_copy)
}
