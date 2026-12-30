//! Оболочка Tauri v2 для GudiniVPN v2.
//!
//! Архитектура Zero-RAM в фоне (Destroy-on-Close):
//! - весь стейт живёт в `AppRuntime` (`gudini-core`);
//! - при закрытии окна в трей (`ToTray = true`) WebView-окно полностью уничтожается (`destroy`),
//!   освобождая память WebView2;
//! - при клике по трею окно пересоздаётся с Mica (Win11) / Acrylic (Win10) и мгновенно
//!   гидрируется через `get_app_snapshot`.

mod commands;
mod updates;
mod icon;
mod orchestrator;
mod platform;

use std::fs::OpenOptions;
use std::sync::atomic::{AtomicBool, Ordering};
use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

use gudini_core::state::ConnectionStatus;
use tauri::{
    AppHandle, Emitter, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent,
    menu::{MenuBuilder, MenuItemBuilder},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tracing::{info, warn};
use tracing_subscriber::EnvFilter;

use crate::orchestrator::AppRuntime;

const MAIN_WINDOW_LABEL: &str = "main";
const TRAY_OPEN_ID: &str = "open";
const TRAY_TOGGLE_ID: &str = "toggle";
const TRAY_COPY_PROXY_ID: &str = "copy_proxy";
const TRAY_RESTART_ID: &str = "restart";
const TRAY_EXIT_ID: &str = "exit";
// Exit, restart and update must never launch competing shutdown sequences.
static SHUTTING_DOWN: AtomicBool = AtomicBool::new(false);

fn begin_shutdown() -> bool {
    !SHUTTING_DOWN.swap(true, Ordering::AcqRel)
}

const WEBVIEW_LOW_MEM_ARGS: &str =
    "--disable-features=msWebOOUI,msPdfOOUI --disk-cache-size=1048576";

fn append_startup_log(message: &str) {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let line = format!("[{ts}] {message}\n");

    let primary = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|dir| dir.join("startup-error.log")));

    if let Some(path) = primary
        && let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) {
            let _ = file.write_all(line.as_bytes());
            return;
        }

    let fallback = std::env::temp_dir().join("gudini-startup-error.log");
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&fallback) {
        let _ = file.write_all(line.as_bytes());
    }
}

fn apply_native_vibrancy(window: &tauri::WebviewWindow, lite: bool) {
    #[cfg(target_os = "windows")]
    {
        if lite {
            let _ = window_vibrancy::clear_acrylic(window);
            let _ = window_vibrancy::clear_mica(window);
            return;
        }
        if let Err(mica_err) = window_vibrancy::apply_mica(window, Some(true)) {
            warn!(error = %mica_err, "Mica недоступна, пробуем Acrylic");
            if let Err(acrylic_err) =
                window_vibrancy::apply_acrylic(window, Some((18, 16, 28, 195)))
            {
                warn!(error = %acrylic_err, "Acrylic также недоступна");
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
    }
}

fn apply_dwm_rounded_corners(window: &tauri::WebviewWindow) {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "dwmapi")]
        unsafe extern "system" {
            fn DwmSetWindowAttribute(
                hwnd: isize,
                dwattribute: u32,
                pvattribute: *const std::ffi::c_void,
                cbattribute: u32,
            ) -> i32;
        }
        const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
        const DWMWCP_ROUND: u32 = 2;
        if let Ok(hwnd) = window.hwnd() {
            let pref: u32 = DWMWCP_ROUND;
            unsafe {
                let _ = DwmSetWindowAttribute(
                    hwnd.0 as isize,
                    DWMWA_WINDOW_CORNER_PREFERENCE,
                    &pref as *const u32 as *const std::ffi::c_void,
                    std::mem::size_of::<u32>() as u32,
                );
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
    }
}

pub fn sync_runtime_icons(app: &AppHandle, runtime: &AppRuntime) {
    let (accent_pref, hue, status, latency) = match (runtime.prefs.try_read(), runtime.state.try_read()) {
        (Ok(p), Ok(s)) => (p.Accent.clone(), s.active_accent_hue, s.status, s.active_latency_ms),
        _ => return,
    };
    let rgb = icon::resolve_accent_rgb(&accent_pref, hue, status, latency);
    let connected = status == ConnectionStatus::Connected;
    icon::sync_dynamic_icons(app, rgb, connected);
}

pub fn open_or_focus_main_window(app: &AppHandle) -> tauri::Result<()> {
    if let Some(existing) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        let _ = existing.unminimize();
        let _ = existing.show();
        let _ = existing.set_focus();
        return Ok(());
    }

    let window =
        WebviewWindowBuilder::new(app, MAIN_WINDOW_LABEL, WebviewUrl::App("index.html".into()))
            .title("GudiniVPN")
            .inner_size(380.0, 580.0)
            .min_inner_size(360.0, 540.0)
            .center()
            .resizable(true)
            .decorations(false)
            .transparent(true)
            .shadow(true)
            .visible(true)
            .additional_browser_args(WEBVIEW_LOW_MEM_ARGS)
            .build()?;

    let runtime = app.state::<AppRuntime>();
    let lite = runtime.prefs.try_read().map(|p| {
        p.PerformanceMode.is_lite(runtime.state.try_read().map(|s| s.lite_recommended).unwrap_or(true))
    }).unwrap_or(true);
    apply_native_vibrancy(&window, lite);
    apply_dwm_rounded_corners(&window);
    if let Some(runtime) = app.try_state::<AppRuntime>() {
        sync_runtime_icons(app, runtime.inner());
    }
    let _ = window.show();
    let _ = window.set_focus();

    let app_handle = app.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::CloseRequested { api, .. } => {
            let runtime = app_handle.state::<AppRuntime>().inner().clone();
            if SHUTTING_DOWN.load(Ordering::Acquire) { api.prevent_close(); return; }
            let should_destroy = runtime
                .state
                .try_read()
                .map(|s| s.to_tray)
                .unwrap_or(true);

            if should_destroy {
                api.prevent_close();
                if let Some(win) = app_handle.get_webview_window(MAIN_WINDOW_LABEL) {
                    if let Err(err) = win.destroy() {
                        warn!(error = %err, "Не удалось уничтожить WebView-окно");
                    } else {
                        info!("Окно уничтожено (Zero-RAM в трее)");
                    }
                }
            }
        }
        WindowEvent::Focused(true) => {
            let runtime = app_handle.state::<AppRuntime>().inner().clone();
            let handle = app_handle.clone();
            tauri::async_runtime::spawn(async move {
                if let Some(candidate) = runtime.check_clipboard_candidate().await
                    && handle.get_webview_window(MAIN_WINDOW_LABEL).is_some() {
                        let _ = handle.emit("clipboard-candidate", &candidate);
                    }
            });
        }
        _ => {}
    });

    Ok(())
}

fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let open_item = MenuItemBuilder::with_id(TRAY_OPEN_ID, "Открыть GudiniVPN").build(app)?;
    let toggle_item =
        MenuItemBuilder::with_id(TRAY_TOGGLE_ID, "Подключить / Отключить").build(app)?;
    let copy_item = MenuItemBuilder::with_id(
        TRAY_COPY_PROXY_ID,
        "Скопировать прокси для терминала",
    )
    .build(app)?;
    let restart_item = MenuItemBuilder::with_id(TRAY_RESTART_ID, "Рестарт").build(app)?;
    let exit_item = MenuItemBuilder::with_id(TRAY_EXIT_ID, "Выход").build(app)?;
    let menu = MenuBuilder::new(app)
        .item(&open_item)
        .item(&toggle_item)
        .item(&copy_item)
        .separator()
        .item(&restart_item)
        .item(&exit_item)
        .build()?;

    let mut builder = TrayIconBuilder::with_id("gudini-tray")
        .tooltip("GudiniVPN")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            _ if SHUTTING_DOWN.load(Ordering::Acquire) => {}
            TRAY_OPEN_ID => {
                if let Err(err) = open_or_focus_main_window(app) {
                    warn!(error = %err, "Ошибка открытия окна из трея");
                }
            }
            TRAY_TOGGLE_ID => {
                let runtime = app.state::<AppRuntime>().inner().clone();
                tauri::async_runtime::spawn(async move {
                    let status = runtime.state.read().await.status;
                    if status == ConnectionStatus::Connected
                        || status == ConnectionStatus::Interrupted
                        || status == ConnectionStatus::Connecting
                    {
                        runtime.disconnect().await;
                    } else if let Err(err) = runtime.connect().await {
                        warn!(error = %err, "Ошибка подключения из трея");
                    }
                });
            }
            TRAY_COPY_PROXY_ID => {
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = commands::copy_terminal_proxy(
                        Some("powershell".to_owned()), handle.state::<AppRuntime>()
                    ).await;
                });
            }
            TRAY_RESTART_ID | TRAY_EXIT_ID => {
                if !begin_shutdown() {
                    return;
                }
                let restart = event.id().as_ref() == TRAY_RESTART_ID;
                let runtime = app.state::<AppRuntime>().inner().clone();
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    runtime.disconnect().await;
                    if restart {
                        handle.request_restart();
                    } else {
                        handle.exit(0);
                    }
                });
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
                && let Err(err) = open_or_focus_main_window(tray.app_handle()) {
                    warn!(error = %err, "Ошибка восстановления окна из трея");
                }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }

    builder.build(app)?;
    Ok(())
}

pub fn run() {
    std::panic::set_hook(Box::new(|info| {
        append_startup_log(&format!("PANIC: {info}"));
    }));

    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();

    let runtime = AppRuntime::initialize();
    let poller_runtime = runtime.clone();

    let app_result = tauri::Builder::default()
        .manage(runtime)
        .invoke_handler(tauri::generate_handler![
            updates::check_app_update,
            updates::install_app_update,
            commands::get_app_snapshot,
            commands::get_profiles,
            commands::get_servers,
            commands::select_profile,
            commands::select_server,
            commands::import_subscription,
            commands::connect_vpn,
            commands::disconnect_vpn,
            commands::set_network_mode,
            commands::apply_smart_preset,
            commands::get_settings,
            commands::save_settings,
            commands::get_logs,
            commands::get_connections,
            commands::ping_all_servers,
            commands::list_running_apps,
            commands::diagnose_network_cmd,
            commands::repair_network_cmd,
            commands::get_flag_png,
            commands::get_app_icon_png,
            commands::check_clipboard_import,
            commands::copy_terminal_proxy,
            commands::install_service_elevated,
            commands::toggle_favorite,
            commands::refresh_profile,
            commands::rename_profile,
            commands::delete_profile,
            commands::generate_qr_svg_cmd,
            commands::probe_services_cmd,
            commands::check_exit_ip_cmd,
            commands::pick_exe_file_cmd,
            commands::export_backup_gudini_cmd,
            commands::import_backup_gudini_cmd,
            commands::upsert_route_rule_cmd,
            commands::remove_route_rule_cmd,
            commands::select_route_profile_cmd,
            commands::get_core_binaries_status_cmd,
            commands::open_core_folder_cmd,
            commands::get_advisor_report_cmd,
            commands::apply_advice_action_cmd,
        ])
        .setup(move |app| {
            if let Err(err) = setup_tray(app.handle()) {
                append_startup_log(&format!("setup_tray error: {err}"));
                warn!(error = %err, "Не удалось создать иконку в трее, продолжаем запуск окна");
            }
            if let Err(err) = open_or_focus_main_window(app.handle()) {
                append_startup_log(&format!("open_or_focus_main_window error: {err}"));
                return Err(err.into());
            }
            if let Some(rt) = app.try_state::<AppRuntime>() {
                sync_runtime_icons(app.handle(), rt.inner());
            }
            commands::start_automation(poller_runtime.clone(), app.handle().clone());
            poller_runtime.spawn_telemetry_poller(app.handle().clone());
            Ok(())
        })
        .build(tauri::generate_context!());

    let app = match app_result {
        Ok(app) => app,
        Err(err) => {
            append_startup_log(&format!("tauri build/setup error: {err}"));
            tracing::error!(error = %err, "Критическая ошибка инициализации GudiniVPN");
            return;
        }
    };

    app.run(|app_handle, event| {
        if let RunEvent::ExitRequested { api, code, .. } = event {
            // При уничтожении последнего окна (Destroy-on-Close) процесс остаётся жить в трее.
            let stay_in_tray = code.is_none()
                && app_handle
                    .state::<AppRuntime>()
                    .state
                    .try_read()
                    .map(|s| s.to_tray)
                    .unwrap_or(true);
            if code.is_none() {
                api.prevent_exit();
                if !stay_in_tray && begin_shutdown() {
                    let runtime = app_handle.state::<AppRuntime>().inner().clone();
                    let handle = app_handle.clone();
                    tauri::async_runtime::spawn(async move {
                        runtime.disconnect().await;
                        handle.exit(0);
                    });
                }
            }
        }
    });
}
