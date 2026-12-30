//! Защищённый фреймированный протокол IPC поверх Windows Named Pipe
//! (`\\.\pipe\GudiniVpnService`) между GUI (`gudini-app`) и службой (`gudini-service`).
//!
//! Защита от LPE / OOM:
//! - клиент НЕ передаёт пути к `.exe` в `StartTunnel` (только `CoreBinaryKind` + конфиг);
//! - жёсткий лимит размера фрейма `MAX_IPC_FRAME_BYTES` (2 МБ);
//! - SDDL-дескриптор на сервере + `first_pipe_instance(true)` против Pipe Squatting;
//! - проверка PID и пути бинарника клиента (`GetNamedPipeClientProcessId` -> `QueryFullProcessImageNameW`).

use std::path::Path;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::cores::log_buffer::LogEntry;
use crate::cores::updater::CoreBinaryKind;
use crate::diagnostics::RepairReport;
use crate::error::{GudiniError, Result};

pub const SERVICE_PIPE_NAME: &str = r"\\.\pipe\GudiniVpnService";
pub const MAX_IPC_FRAME_BYTES: usize = 2 * 1024 * 1024;
/// SDDL: SYSTEM (Full), Administrators (Full), Interactive Users (Read/Write).
pub const SERVICE_PIPE_SDDL: &str = "D:(A;;GA;;;SY)(A;;GA;;;BA)(A;;GRGW;;;IU)";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeStartSpec {
    pub kind: CoreBinaryKind,
    pub config_payload: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServiceRequest {
    Ping,
    Status,
    StartTunnel {
        #[serde(default)]
        kill_switch: bool,
        singbox_config: String,
        #[serde(default)]
        bridges: Vec<BridgeStartSpec>,
        clash_port: u16,
        clash_secret: String,
    },
    StopTunnel,
    GetLogs,
    RepairNetwork {
        guard_path: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServiceResponse {
    Pong {
        version: String,
    },
    Status {
        running: bool,
        clash_port: Option<u16>,
    },
    Started,
    Stopped,
    Logs {
        entries: Vec<LogEntry>,
    },
    Repaired {
        report: RepairReport,
    },
    Error {
        message: String,
    },
}

pub async fn write_frame<W, T>(writer: &mut W, message: &T) -> Result<()>
where
    W: AsyncWrite + Unpin,
    T: Serialize,
{
    let payload = serde_json::to_vec(message)?;
    if payload.len() > MAX_IPC_FRAME_BYTES {
        return Err(GudiniError::Format(
            "Сообщение IPC превышает допустимый лимит 2 МБ.".to_owned(),
        ));
    }
    let len = payload.len() as u32;
    writer.write_all(&len.to_le_bytes()).await?;
    writer.write_all(&payload).await?;
    writer.flush().await?;
    Ok(())
}

pub async fn read_frame<R, T>(reader: &mut R) -> Result<T>
where
    R: AsyncRead + Unpin,
    T: DeserializeOwned,
{
    let mut len_buf = [0u8; 4];
    reader.read_exact(&mut len_buf).await?;
    let len = u32::from_le_bytes(len_buf) as usize;
    if len == 0 || len > MAX_IPC_FRAME_BYTES {
        return Err(GudiniError::Format(
            "Некорректный размер IPC-фрейма (лимит 2 МБ).".to_owned(),
        ));
    }
    let mut payload = vec![0u8; len];
    reader.read_exact(&mut payload).await?;
    Ok(serde_json::from_slice(&payload)?)
}

/// Проверяет, запущен ли текущий процесс с повышенными правами (Администратор / SYSTEM).
#[cfg(windows)]
pub fn is_current_process_elevated() -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{
        GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    let mut token: HANDLE = std::ptr::null_mut();
    // SAFETY: запрашиваем токен текущего процесса только на чтение.
    let ok = unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) };
    if ok == 0 || token.is_null() {
        return false;
    }
    let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
    let mut ret_len = 0u32;
    let queried = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            &mut elevation as *mut _ as *mut core::ffi::c_void,
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        )
    };
    unsafe {
        CloseHandle(token);
    }
    queried != 0 && elevation.TokenIsElevated != 0
}

#[cfg(not(windows))]
pub fn is_current_process_elevated() -> bool {
    false
}

/// Проверяет PID и путь бинарника клиента Named Pipe (`GetNamedPipeClientProcessId`).
#[cfg(windows)]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub fn verify_pipe_client_process(
    pipe_handle: windows_sys::Win32::Foundation::HANDLE,
    allowed_dir: Option<&Path>,
) -> Result<u32> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Pipes::GetNamedPipeClientProcessId;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };

    let mut client_pid: u32 = 0;
    // SAFETY: pipe_handle является валидным HANDLE Named Pipe.
    let ok = unsafe { GetNamedPipeClientProcessId(pipe_handle, &mut client_pid) };
    if ok == 0 || client_pid == 0 {
        return Err(GudiniError::AccessDenied(
            "Не удалось определить PID клиента Named Pipe.".to_owned(),
        ));
    }

    let proc_handle =
        unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, client_pid) };
    if proc_handle.is_null() {
        return Err(GudiniError::AccessDenied(
            "Не удалось проверить процесс клиента Named Pipe.".to_owned(),
        ));
    }
    let mut buf = vec![0u16; 512];
    let mut len = buf.len() as u32;
    let queried = unsafe { QueryFullProcessImageNameW(proc_handle, 0, buf.as_mut_ptr(), &mut len) };
    unsafe {
        CloseHandle(proc_handle);
    }
    if queried == 0 || len == 0 {
        return Err(GudiniError::AccessDenied(
            "Не удалось получить путь бинарника клиента.".to_owned(),
        ));
    }

    if let Some(dir) = allowed_dir {
        let client_path = String::from_utf16_lossy(&buf[..len as usize]).to_ascii_lowercase();
        let allowed_lower = dir.join("Gudini.exe").to_string_lossy().to_ascii_lowercase();
        if client_path != allowed_lower {
            return Err(GudiniError::AccessDenied(
                "Клиент Named Pipe находится вне доверенной директории.".to_owned(),
            ));
        }
    }

    Ok(client_pid)
}

/// Создаёт экземпляр Named Pipe сервера с SDDL-дескриптором и опциональным `first_pipe_instance`.
#[cfg(windows)]
pub fn create_pipe_server_with_sddl(
    pipe_name: &str,
    first_instance: bool,
) -> Result<tokio::net::windows::named_pipe::NamedPipeServer> {
    use tokio::net::windows::named_pipe::ServerOptions;
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};

    let sddl: Vec<u16> = format!("{SERVICE_PIPE_SDDL}\0").encode_utf16().collect();
    let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
    // SAFETY: преобразование константной строки SDDL в Security Descriptor.
    let converted = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut sd,
            std::ptr::null_mut(),
        )
    };
    if converted == 0 || sd.is_null() {
        return Err(GudiniError::AccessDenied(format!(
            "ConvertStringSecurityDescriptorToSecurityDescriptorW: {}",
            std::io::Error::last_os_error()
        )));
    }

    let mut sa = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd,
        bInheritHandle: 0,
    };

    let res = unsafe {
        ServerOptions::new()
            .first_pipe_instance(first_instance)
            .reject_remote_clients(true)
            .create_with_security_attributes_raw(
                pipe_name,
                &mut sa as *mut _ as *mut core::ffi::c_void,
            )
    };

    // SAFETY: sd выделен ConvertStringSecurityDescriptorToSecurityDescriptorW.
    unsafe {
        LocalFree(sd);
    }

    res.map_err(|e| GudiniError::CoreLaunch(format!("Не удалось создать Named Pipe {pipe_name}: {e}")))
}

/// Отправляет один запрос в службу `GudiniVpnService` по Named Pipe и возвращает ответ.
#[cfg(windows)]
pub async fn send_service_request(pipe_name: &str, req: &ServiceRequest) -> Result<ServiceResponse> {
    use tokio::net::windows::named_pipe::ClientOptions;

    let mut client = ClientOptions::new()
        .open(pipe_name)
        .map_err(|e| GudiniError::Network(format!("Служба GudiniVpnService недоступна: {e}")))?;
    write_frame(&mut client, req).await?;
    read_frame(&mut client).await
}

#[cfg(not(windows))]
pub async fn send_service_request(_pipe_name: &str, _req: &ServiceRequest) -> Result<ServiceResponse> {
    Err(GudiniError::Network(
        "Named Pipe поддерживается только на Windows.".to_owned(),
    ))
}

/// Проверяет, доступна ли служба по указанному Named Pipe прямо сейчас.
#[cfg(windows)]
pub async fn is_service_available(pipe_name: &str) -> bool {
    matches!(
        tokio::time::timeout(
            std::time::Duration::from_millis(400),
            send_service_request(pipe_name, &ServiceRequest::Ping),
        )
        .await,
        Ok(Ok(ServiceResponse::Pong { .. }))
    )
}

#[cfg(not(windows))]
pub async fn is_service_available(_pipe_name: &str) -> bool {
    false
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::os::windows::io::AsRawHandle;

    #[tokio::test]
    async fn named_pipe_round_trip_and_oversized_frame_rejection() {
        let pipe_name = format!(r"\\.\pipe\GudiniVpnTest-{}", uuid::Uuid::new_v4().simple());
        let server = create_pipe_server_with_sddl(&pipe_name, true).expect("create pipe server");

        let server_task = tokio::spawn(async move {
            let mut pipe = server;
            pipe.connect().await.expect("accept client");
            let pid = verify_pipe_client_process(pipe.as_raw_handle() as _, None)
                .expect("verify client pid");
            assert_eq!(pid, std::process::id());
            let req: ServiceRequest = read_frame(&mut pipe).await.expect("read req");
            assert!(matches!(req, ServiceRequest::Ping));
            write_frame(
                &mut pipe,
                &ServiceResponse::Pong {
                    version: env!("CARGO_PKG_VERSION").to_owned(),
                },
            )
            .await
            .expect("write resp");
        });

        let resp = send_service_request(&pipe_name, &ServiceRequest::Ping)
            .await
            .expect("send ping");
        assert!(matches!(resp, ServiceResponse::Pong { .. }));
        server_task.await.expect("server task");

        // Проверка отказа на слишком большой фрейм (> 2 МБ)
        let mut fake = Vec::new();
        fake.extend_from_slice(&((MAX_IPC_FRAME_BYTES as u32) + 1).to_le_bytes());
        let mut cursor = std::io::Cursor::new(fake);
        assert!(read_frame::<_, ServiceRequest>(&mut cursor).await.is_err());
    }
}

/// Only register a system service from the protected installation directory.
#[cfg(windows)]
pub fn installed_service_path(path: &std::path::Path) -> bool {
    std::env::var_os("ProgramW6432")
        .or_else(|| std::env::var_os("ProgramFiles"))
        .is_some_and(|root| {
            let expected = std::path::PathBuf::from(root).join("Gudini").join("gudini-service.exe");
            path.as_os_str().eq_ignore_ascii_case(expected.as_os_str())
        })
}
