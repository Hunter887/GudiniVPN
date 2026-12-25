mod service;

use anyhow::Result;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<()> {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt().with_env_filter(filter).init();

    let arg = std::env::args().nth(1);
    match arg.as_deref() {
        Some("--install") => service::install_windows_service(),
        Some("--uninstall") => service::uninstall_windows_service(),
        #[cfg(windows)]
        None => dispatcher::start(),
        #[cfg(not(windows))]
        None => service::run_service_loop().await,
        Some("--console") => service::run_service_loop().await,
        Some(other) => anyhow::bail!(
            "Неизвестный аргумент: {other}. Доступны: --install, --uninstall, --console"
        ),
    }
}

#[cfg(windows)]
mod dispatcher {
    use std::{ffi::OsString, time::Duration};
    use windows_service::{
        define_windows_service,
        service::{ServiceControl, ServiceControlAccept, ServiceExitCode, ServiceState, ServiceStatus, ServiceType},
        service_control_handler::{self, ServiceControlHandlerResult},
        service_dispatcher,
    };

    const NAME: &str = "GudiniVpnService";
    define_windows_service!(entry, run);

    pub fn start() -> anyhow::Result<()> {
        service_dispatcher::start(NAME, entry)?;
        Ok(())
    }

    fn run(_: Vec<OsString>) {
        if let Err(e) = serve() {
            tracing::error!(error = %e, "Windows service failed");
        }
    }

    fn serve() -> anyhow::Result<()> {
        let handle = service_control_handler::register(NAME, |event| match event {
            ServiceControl::Stop | ServiceControl::Shutdown => {
                super::service::STOP.notify_one();
                ServiceControlHandlerResult::NoError
            }
            ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
            _ => ServiceControlHandlerResult::NotImplemented,
        })?;
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
        let mut status = ServiceStatus {
            service_type: ServiceType::OWN_PROCESS,
            current_state: ServiceState::Running,
            controls_accepted: ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN,
            exit_code: ServiceExitCode::Win32(0),
            checkpoint: 0,
            wait_hint: Duration::ZERO,
            process_id: None,
        };
        handle.set_service_status(status.clone())?;
        let result = rt.block_on(super::service::run_service_loop());
        drop(rt);
        status.current_state = ServiceState::Stopped;
        status.controls_accepted = ServiceControlAccept::empty();
        if result.is_err() { status.exit_code = ServiceExitCode::Win32(1); }
        handle.set_service_status(status)?;
        result
    }
}
