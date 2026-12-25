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
        Some("--console") | None => service::run_service_loop().await,
        Some(other) => anyhow::bail!(
            "Неизвестный аргумент: {other}. Доступны: --install, --uninstall, --console"
        ),
    }
}
