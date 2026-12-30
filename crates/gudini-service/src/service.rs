//! Защищённый сервер Windows Named Pipe службы `GudiniVpnService`.
//!
//! Защита от LPE:
//! - все ядра резолвятся строго из доверенной папки `<service_exe_dir>\core`;
//! - перед каждым запуском сверяется SHA-256 хеш (через `core/manifest.json` или встроенные хеши v1.8.3);
//! - Named Pipe создаётся с `first_pipe_instance(true)` на первом инстансе и SDDL;
//! - каждый клиент проверяется через `GetNamedPipeClientProcessId` + `QueryFullProcessImageNameW`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;
use gudini_core::cores::{
    ClashApiClient, CoreBinaryKind, CoreSession, CoreVerificationStatus, JobObject, LogRingBuffer,
    spawn_stdin_process, validate_singbox_config, verify_core_binary,
};
use gudini_core::diagnostics::repair_network;
use gudini_core::service_ipc::{
    BridgeStartSpec, SERVICE_PIPE_NAME, ServiceRequest, ServiceResponse,
    create_pipe_server_with_sddl, read_frame, verify_pipe_client_process, write_frame,
};
use tokio::sync::{Mutex, RwLock};
use tracing::{error, info, warn};

/// Встроенные эталонные SHA-256 хеши ядер v1.8.3 (используются, если рядом нет `core/manifest.json`).
const LEGACY_SINGBOX_SHA256: &str =
    "3b05bed4dcbfcaf2cea3de786486d8bcc0354582b104a31db67c3a7c27ff9b2c";
const LEGACY_XRAY_SHA256: &str = "1ca7a2cf61ba2c5d20b21a80d405b57933939751081cb289f07bd8ddf7cc3185";
const LEGACY_MIHOMO_SHA256: &str =
    "c9fd94ddd922bbf0151d046f3b3db4f4be02da9f8bfc32cf288acde0cd507f27";

fn trusted_core_dir() -> Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let parent = exe
        .parent()
        .ok_or_else(|| anyhow::anyhow!("Не удалось определить папку службы."))?;
    Ok(parent.join("core"))
}

fn load_expected_hashes(core_dir: &Path) -> HashMap<String, String> {
    let mut map = HashMap::new();
    map.insert(
        CoreBinaryKind::SingBox.file_name().to_owned(),
        LEGACY_SINGBOX_SHA256.to_owned(),
    );
    map.insert(
        CoreBinaryKind::Xray.file_name().to_owned(),
        LEGACY_XRAY_SHA256.to_owned(),
    );
    map.insert(
        CoreBinaryKind::Mihomo.file_name().to_owned(),
        LEGACY_MIHOMO_SHA256.to_owned(),
    );

    let manifest_path = core_dir.join("manifest.json");
    if let Ok(raw) = std::fs::read_to_string(&manifest_path)
        && let Ok(entries) =
            serde_json::from_str::<Vec<gudini_core::cores::CoreManifestEntry>>(&raw)
    {
        for entry in entries {
            map.insert(
                entry.kind.file_name().to_owned(),
                entry.sha256.trim().to_ascii_lowercase(),
            );
        }
    }
    map
}

fn resolve_and_verify_core(core_dir: &Path, kind: CoreBinaryKind) -> gudini_core::Result<PathBuf> {
    let file_name = kind.file_name();
    let exe = core_dir.join(file_name);
    let hashes = load_expected_hashes(core_dir);
    let expected = hashes.get(file_name).ok_or_else(|| {
        gudini_core::GudiniError::CoreLaunch(format!(
            "Отсутствует эталонный SHA-256 для {file_name}."
        ))
    })?;
    match verify_core_binary(&exe, expected)? {
        CoreVerificationStatus::Valid => Ok(exe),
        CoreVerificationStatus::Missing => Err(gudini_core::GudiniError::CoreLaunch(format!(
            "Бинарник {file_name} не найден в доверенной папке core."
        ))),
        CoreVerificationStatus::HashMismatch { .. } => Err(gudini_core::GudiniError::AccessDenied(
            format!("Проверка целостности SHA-256 для {file_name} не пройдена."),
        )),
    }
}

struct ServiceState {
    #[cfg(windows)]
    guard: Option<gudini_core::kill_switch::KillSwitch>,
    core_dir: PathBuf,
    active: Option<(CoreSession, u16)>,
    logs: Arc<RwLock<LogRingBuffer>>,
}

impl ServiceState {
    fn new(core_dir: PathBuf) -> Self {
        Self {
            #[cfg(windows)]
            guard: None,
            core_dir,
            active: None,
            logs: Arc::new(RwLock::new(LogRingBuffer::default())),
        }
    }

    async fn stop_active(&mut self) {
        #[cfg(windows)]
        {
            self.guard.take();
        }
        if let Some((mut session, _)) = self.active.take() {
            session.stop().await;
        }
    }

    async fn start_tunnel(
        &mut self,
        kill_switch: bool,
        singbox_config: String,
        bridges: Vec<BridgeStartSpec>,
        clash_port: u16,
        clash_secret: String,
    ) -> gudini_core::Result<()> {
        self.stop_active().await;
        let mut allowed = vec![CoreBinaryKind::SingBox];

        let job = JobObject::new()?;
        let mut spawned_bridges = Vec::new();

        for bridge in bridges {
            allowed.push(bridge.kind);
            let exe = resolve_and_verify_core(&self.core_dir, bridge.kind)?;
            let args: &[&str] = match bridge.kind {
                CoreBinaryKind::Xray => &["run", "-config", "stdin:"],
                CoreBinaryKind::Mihomo => &["-d", ".", "-f", "-"],
                _ => {
                    return Err(gudini_core::GudiniError::CoreLaunch(
                        "Недопустимый тип моста.".to_owned(),
                    ));
                }
            };
            let child = spawn_stdin_process(
                &exe,
                args,
                Some(&self.core_dir),
                &bridge.config_payload,
                &job,
                bridge.kind.file_name(),
                Arc::clone(&self.logs),
            )
            .await?;
            spawned_bridges.push(child);
        }

        let singbox_exe = resolve_and_verify_core(&self.core_dir, CoreBinaryKind::SingBox)?;
        validate_singbox_config(&singbox_exe, &singbox_config, &job).await?;
        let sing_box = spawn_stdin_process(
            &singbox_exe,
            &["run", "-c", "stdin", "--disable-color"],
            Some(&self.core_dir),
            &singbox_config,
            &job,
            "sing-box",
            Arc::clone(&self.logs),
        )
        .await?;

        let clash_api = ClashApiClient::new(clash_port, clash_secret)?;
        #[cfg(windows)]
        if kill_switch {
            self.guard =
                Some(gudini_core::kill_switch::KillSwitch::arm(&self.core_dir, &allowed).await?);
        }
        self.active = Some((
            CoreSession {
                job,
                sing_box,
                bridges: spawned_bridges,
                clash_api,
                logs: Arc::clone(&self.logs),
            },
            clash_port,
        ));
        Ok(())
    }

    async fn handle_request(&mut self, req: ServiceRequest) -> ServiceResponse {
        match req {
            ServiceRequest::Ping => ServiceResponse::Pong {
                version: env!("CARGO_PKG_VERSION").to_owned(),
            },
            ServiceRequest::Status => {
                if let Some((session, port)) = &mut self.active {
                    if session.has_exited() {
                        // Keep the dynamic WFP guard until explicit StopTunnel.
                        ServiceResponse::Status {
                            running: false,
                            clash_port: None,
                        }
                    } else {
                        ServiceResponse::Status {
                            running: true,
                            clash_port: Some(*port),
                        }
                    }
                } else {
                    ServiceResponse::Status {
                        running: false,
                        clash_port: None,
                    }
                }
            }
            ServiceRequest::StartTunnel {
                kill_switch,
                singbox_config,
                bridges,
                clash_port,
                clash_secret,
            } => match self
                .start_tunnel(
                    kill_switch,
                    singbox_config,
                    bridges,
                    clash_port,
                    clash_secret,
                )
                .await
            {
                Ok(()) => ServiceResponse::Started,
                Err(err) => {
                    self.stop_active().await;
                    ServiceResponse::Error {
                        message: err.to_string(),
                    }
                }
            },
            ServiceRequest::StopTunnel => {
                self.stop_active().await;
                ServiceResponse::Stopped
            }
            ServiceRequest::GetLogs => {
                let entries = self.logs.read().await.entries();
                ServiceResponse::Logs { entries }
            }
            ServiceRequest::RepairNetwork { guard_path } => {
                self.stop_active().await;
                match repair_network(Path::new(&guard_path)) {
                    Ok(report) => ServiceResponse::Repaired { report },
                    Err(err) => ServiceResponse::Error {
                        message: err.to_string(),
                    },
                }
            }
        }
    }
}

#[cfg(windows)]
pub static STOP: tokio::sync::Notify = tokio::sync::Notify::const_new();

#[cfg(windows)]
pub async fn run_service_loop() -> Result<()> {
    use std::os::windows::io::AsRawHandle;

    let core_dir = trusted_core_dir()?;
    let service_dir = core_dir.parent().map(Path::to_path_buf);
    info!(
        pipe = SERVICE_PIPE_NAME,
        core_dir = %core_dir.display(),
        "Запуск защищённого Named Pipe сервера GudiniVpnService"
    );

    let state = Arc::new(Mutex::new(ServiceState::new(core_dir)));
    let mut first_instance = true;

    loop {
        let server = create_pipe_server_with_sddl(SERVICE_PIPE_NAME, first_instance)?;
        first_instance = false;

        tokio::select! {
            conn_res = server.connect() => {
                if let Err(err) = conn_res {
                    warn!(error = %err, "Ошибка принятия подключения Named Pipe");
                    continue;
                }
                let st = Arc::clone(&state);
                let allowed_dir = service_dir.clone();
                tokio::spawn(async move {
                    let mut pipe = server;
                    if let Err(err) = verify_pipe_client_process(pipe.as_raw_handle() as _, allowed_dir.as_deref()) {
                        warn!(error = %err, "Отклонён неавторизованный клиент Named Pipe");
                        let _ = write_frame(&mut pipe, &ServiceResponse::Error { message: err.to_string() }).await;
                        return;
                    }
                    match read_frame::<_, ServiceRequest>(&mut pipe).await {
                        Ok(req) => {
                            let resp = st.lock().await.handle_request(req).await;
                            if let Err(err) = write_frame(&mut pipe, &resp).await {
                                warn!(error = %err, "Ошибка отправки ответа IPC");
                            }
                        }
                        Err(err) => {
                            error!(error = %err, "Некорректный IPC-запрос");
                            let _ = write_frame(&mut pipe, &ServiceResponse::Error { message: err.to_string() }).await;
                        }
                    }
                });
            }
            _ = STOP.notified() => {
                state.lock().await.stop_active().await;
                break;
            }
            _ = tokio::signal::ctrl_c() => {
                info!("Получен сигнал остановки GudiniVpnService");
                state.lock().await.stop_active().await;
                break;
            }
        }
    }

    Ok(())
}

#[cfg(not(windows))]
pub async fn run_service_loop() -> Result<()> {
    anyhow::bail!("GudiniVpnService поддерживается только на Windows.")
}

#[cfg(windows)]
pub fn install_windows_service() -> Result<()> {
    use windows_sys::Win32::System::Services::{
        ChangeServiceConfigW, CloseServiceHandle, CreateServiceW, OpenSCManagerW, OpenServiceW,
        SC_MANAGER_CREATE_SERVICE, SERVICE_AUTO_START, SERVICE_CHANGE_CONFIG, SERVICE_ERROR_NORMAL,
        SERVICE_NO_CHANGE, SERVICE_START, SERVICE_WIN32_OWN_PROCESS, StartServiceW,
    };

    const ERROR_SERVICE_EXISTS: i32 = 1073;

    let exe = std::env::current_exe()?;
    if !gudini_core::service_ipc::installed_service_path(&exe) {
        anyhow::bail!("Установите Gudini через setup.exe в Program Files.");
    }
    let service_name: Vec<u16> = "GudiniVpnService\0".encode_utf16().collect();
    let display_name: Vec<u16> = "GudiniVPN Tunnel Service\0".encode_utf16().collect();
    let bin_path: Vec<u16> = format!("\"{}\"\0", exe.display()).encode_utf16().collect();

    // SAFETY: стандартная регистрация Win32-службы через SCM.
    let scm = unsafe {
        OpenSCManagerW(
            std::ptr::null(),
            std::ptr::null(),
            SC_MANAGER_CREATE_SERVICE,
        )
    };
    if scm.is_null() {
        anyhow::bail!(
            "Не удалось открыть SCM (нужны права администратора): {}",
            std::io::Error::last_os_error()
        );
    }

    let svc = unsafe {
        CreateServiceW(
            scm,
            service_name.as_ptr(),
            display_name.as_ptr(),
            SERVICE_START,
            SERVICE_WIN32_OWN_PROCESS,
            SERVICE_AUTO_START,
            SERVICE_ERROR_NORMAL,
            bin_path.as_ptr(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
        )
    };
    if svc.is_null() {
        let err = std::io::Error::last_os_error();
        if err.raw_os_error() == Some(ERROR_SERVICE_EXISTS) {
            let existing = unsafe {
                OpenServiceW(
                    scm,
                    service_name.as_ptr(),
                    SERVICE_START | SERVICE_CHANGE_CONFIG,
                )
            };
            if existing.is_null() {
                let open_err = std::io::Error::last_os_error();
                unsafe {
                    CloseServiceHandle(scm);
                }
                anyhow::bail!(
                    "Служба GudiniVpnService уже существует, но не удалось её открыть: {open_err}"
                );
            }
            let updated = unsafe {
                ChangeServiceConfigW(
                    existing,
                    SERVICE_NO_CHANGE,
                    SERVICE_AUTO_START,
                    SERVICE_NO_CHANGE,
                    bin_path.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null(),
                    display_name.as_ptr(),
                )
            };
            let failed =
                updated == 0 || unsafe { StartServiceW(existing, 0, std::ptr::null()) } == 0;
            let error = failed.then(std::io::Error::last_os_error);
            unsafe {
                CloseServiceHandle(existing);
                CloseServiceHandle(scm);
            }
            if let Some(err) = error
                && (updated == 0 || err.raw_os_error() != Some(1056))
            {
                anyhow::bail!("Не удалось обновить или запустить службу: {err}");
            }
            info!("Служба GudiniVpnService обновлена");
            return Ok(());
        }
        unsafe {
            CloseServiceHandle(scm);
        }
        anyhow::bail!("Не удалось создать службу GudiniVpnService: {err}");
    }

    let started = unsafe { StartServiceW(svc, 0, std::ptr::null()) };
    let error = (started == 0).then(std::io::Error::last_os_error);
    unsafe {
        CloseServiceHandle(svc);
        CloseServiceHandle(scm);
    }
    if let Some(err) = error {
        anyhow::bail!("Не удалось запустить службу: {err}");
    }
    info!("Служба GudiniVpnService установлена");
    Ok(())
}

#[cfg(windows)]
pub fn uninstall_windows_service() -> Result<()> {
    use windows_sys::Win32::System::Services::{
        CloseServiceHandle, ControlService, DeleteService, OpenSCManagerW, OpenServiceW,
        SC_MANAGER_CONNECT, SERVICE_CONTROL_STOP, SERVICE_STATUS, SERVICE_STOP,
    };
    const DELETE_RIGHT: u32 = 0x0001_0000;
    const ERROR_SERVICE_DOES_NOT_EXIST: i32 = 1060;

    let service_name: Vec<u16> = "GudiniVpnService\0".encode_utf16().collect();
    let scm = unsafe { OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT) };
    if scm.is_null() {
        anyhow::bail!(
            "Не удалось открыть SCM (нужны права администратора): {}",
            std::io::Error::last_os_error()
        );
    }
    let svc = unsafe { OpenServiceW(scm, service_name.as_ptr(), SERVICE_STOP | DELETE_RIGHT) };
    if svc.is_null() {
        let err = std::io::Error::last_os_error();
        unsafe {
            CloseServiceHandle(scm);
        }
        if err.raw_os_error() == Some(ERROR_SERVICE_DOES_NOT_EXIST) {
            info!("Служба GudiniVpnService уже отсутствует");
            return Ok(());
        }
        anyhow::bail!("Служба GudiniVpnService не найдена или нет прав: {err}");
    }

    let mut status: SERVICE_STATUS = unsafe { std::mem::zeroed() };
    unsafe {
        ControlService(svc, SERVICE_CONTROL_STOP, &mut status);
    }
    let deleted = unsafe { DeleteService(svc) };
    let err = if deleted == 0 {
        Some(std::io::Error::last_os_error())
    } else {
        None
    };
    unsafe {
        CloseServiceHandle(svc);
        CloseServiceHandle(scm);
    }
    if let Some(e) = err {
        anyhow::bail!("Не удалось удалить службу GudiniVpnService: {e}");
    }
    info!("Служба GudiniVpnService удалена");
    Ok(())
}

#[cfg(not(windows))]
pub fn install_windows_service() -> Result<()> {
    anyhow::bail!("Установка службы поддерживается только на Windows.")
}

#[cfg(not(windows))]
pub fn uninstall_windows_service() -> Result<()> {
    anyhow::bail!("Удаление службы поддерживается только на Windows.")
}
