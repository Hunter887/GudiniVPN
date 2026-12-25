//! Оркестрация процессов ядер (`sing-box`, `xray`, `mihomo`):
//! WinAPI Job Objects, кольцевой буфер логов с маскированием секретов,
//! Clash API клиент, авто-фоллбэк и проверка/обновление бинарников с SHA-256.

pub mod clash_api;
pub mod job;
pub mod log_buffer;
pub mod runner;
pub mod updater;

pub use clash_api::{
    ClashApiClient, ClashConnectionMeta, ClashConnectionsSnapshot, ClashFlow,
    compute_speed_point, select_best_fallback,
};
pub use job::JobObject;
pub use log_buffer::{
    DEFAULT_LOG_MAX_BYTES, DEFAULT_LOG_MAX_LINES, LogEntry, LogRingBuffer, redact_log_line,
};
pub use runner::{CorePaths, CoreSession, spawn_stdin_process, validate_singbox_config};
pub use updater::{
    CoreBinaryKind, CoreManifestEntry, CoreVerificationStatus, compute_file_sha256,
    download_and_verify_core, verify_core_binary,
};
