//! Асинхронный запуск и остановка дочерних ядер (`sing-box`, `xray`, `mihomo`)
//! со строгой передачей конфигов через `stdin` (+ немедленный `drop(stdin)` для EOF),
//! `CREATE_NO_WINDOW`, привязкой к `JobObject` и чтением логов в `LogRingBuffer`.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::RwLock;

use crate::cores::clash_api::ClashApiClient;
use crate::cores::job::JobObject;
use crate::cores::log_buffer::LogRingBuffer;
use crate::error::{GudiniError, Result};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone)]
pub struct CorePaths {
    pub sing_box: PathBuf,
    pub xray: Option<PathBuf>,
    pub mihomo: Option<PathBuf>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Запускает дочернее ядро, привязывает к Job Object, пишет конфиг в `stdin` и закрывает его (`EOF`).
pub async fn spawn_stdin_process(
    exe: &Path,
    args: &[&str],
    work_dir: Option<&Path>,
    stdin_payload: &str,
    job: &JobObject,
    log_source: &str,
    logs: Arc<RwLock<LogRingBuffer>>,
) -> Result<Child> {
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if let Some(dir) = work_dir {
        cmd.current_dir(dir);
    }
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut child = cmd
        .spawn()
        .map_err(|e| GudiniError::CoreLaunch(format!("Не удалось запустить {}: {e}", exe.display())))?;

    if let Some(pid) = child.id() {
        job.assign_pid(pid)?;
    }

    // Обязательно закрываем `stdin` после `flush()`, иначе `sing-box`/`xray` будут ждать EOF вечно.
    if let Some(mut stdin) = child.stdin.take() {
        let write_res = stdin.write_all(stdin_payload.as_bytes()).await;
        let flush_res = if write_res.is_ok() {
            stdin.flush().await
        } else {
            Ok(())
        };
        drop(stdin);
        if let Err(err) = write_res.and(flush_res) {
            let _ = child.kill().await;
            return Err(GudiniError::CoreLaunch(format!(
                "Ошибка передачи конфига в stdin ({log_source}): {err}"
            )));
        }
    }

    if let Some(stdout) = child.stdout.take() {
        let logs_out = Arc::clone(&logs);
        let src = log_source.to_owned();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                logs_out.write().await.push(src.clone(), &line, now_ms());
            }
        });
    }

    if let Some(stderr) = child.stderr.take() {
        let logs_err = Arc::clone(&logs);
        let src = log_source.to_owned();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                logs_err.write().await.push(src.clone(), &line, now_ms());
            }
        });
    }

    Ok(child)
}

/// Проверяет валидность JSON-конфига через `sing-box check -c stdin --disable-color`.
pub async fn validate_singbox_config(
    sing_box_exe: &Path,
    config_json: &str,
    job: &JobObject,
) -> Result<()> {
    let logs = Arc::new(RwLock::new(LogRingBuffer::default()));
    let mut child = spawn_stdin_process(
        sing_box_exe,
        &["check", "-c", "stdin", "--disable-color"],
        sing_box_exe.parent(),
        config_json,
        job,
        "sing-box-check",
        logs,
    )
    .await?;

    let status = tokio::time::timeout(Duration::from_secs(5), child.wait())
        .await
        .map_err(|_| {
            GudiniError::CoreLaunch("Таймаут проверки конфига sing-box.".to_owned())
        })?
        .map_err(|e| GudiniError::CoreLaunch(format!("Ошибка ожидания sing-box check: {e}")))?;

    if !status.success() {
        return Err(GudiniError::CoreLaunch(
            "Ядро отклонило параметры сервера.".to_owned(),
        ));
    }
    Ok(())
}

/// Активная сессия процессов ядер (мастер `sing-box` + опциональные мосты `xray`/`mihomo`).
pub struct CoreSession {
    pub job: JobObject,
    pub sing_box: Child,
    pub bridges: Vec<Child>,
    pub clash_api: ClashApiClient,
    pub logs: Arc<RwLock<LogRingBuffer>>,
}

impl CoreSession {
    pub fn has_exited(&mut self) -> bool {
        if let Ok(Some(_)) = self.sing_box.try_wait() {
            return true;
        }
        for bridge in &mut self.bridges {
            if let Ok(Some(_)) = bridge.try_wait() {
                return true;
            }
        }
        false
    }

    pub async fn stop(&mut self) {
        for bridge in &mut self.bridges {
            let _ = bridge.kill().await;
            let _ = tokio::time::timeout(Duration::from_secs(2), bridge.wait()).await;
        }
        self.bridges.clear();
        let _ = self.sing_box.kill().await;
        let _ = tokio::time::timeout(Duration::from_secs(2), self.sing_box.wait()).await;
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::config::NetworkOptions;
    use crate::protocols::{SingBoxBuildOptions, build_singbox_config};

    #[tokio::test]
    async fn headless_singbox_session_clash_api_and_job_object_cleanup() {
        let sb_exe = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../core/sing-box.exe");
        assert!(
            sb_exe.exists(),
            "core/sing-box.exe must be present for headless integration test"
        );

        let mixed_port = std::net::TcpListener::bind("127.0.0.1:0")
            .expect("ephemeral mixed port")
            .local_addr()
            .expect("addr")
            .port();
        let api_port = std::net::TcpListener::bind("127.0.0.1:0")
            .expect("ephemeral api port")
            .local_addr()
            .expect("addr")
            .port();
        let secret = uuid::Uuid::new_v4().simple().to_string();

        // СТРОГО БЕЗ TUN и БЕЗ системного прокси — только 127.0.0.1!
        let mut net = NetworkOptions::default();
        net.Tun = false;
        net.Proxy = false;
        net.Lan = false;
        net.Kill = false;
        net.AutoNetwork = false;

        // Используем dummy socks outbound на 127.0.0.1:1 вместо пустого direct,
        // т.к. sing-box 1.14+ запрещает `detour` DNS-транспорта в пустой direct outbound.
        let primary = serde_json::json!({
            "type": "socks",
            "tag": "vpn",
            "server": "127.0.0.1",
            "server_port": 1
        });
        let opts = SingBoxBuildOptions {
            network: net,
            mixed_port,
            clash_api: Some((api_port, secret.clone())),
            ..SingBoxBuildOptions::default()
        };
        let cfg = build_singbox_config(primary, &opts).expect("build headless config");

        let job = JobObject::new().expect("job object");
        let logs = Arc::new(RwLock::new(LogRingBuffer::default()));
        validate_singbox_config(&sb_exe, &cfg, &job)
            .await
            .expect("validate headless config");

        let sing_box = spawn_stdin_process(
            &sb_exe,
            &["run", "-c", "stdin", "--disable-color"],
            sb_exe.parent(),
            &cfg,
            &job,
            "sing-box-test",
            Arc::clone(&logs),
        )
        .await
        .expect("spawn headless sing-box");

        let pid = sing_box.id().expect("sing-box pid");
        let clash_api = ClashApiClient::new(api_port, secret).expect("clash client");
        let mut session = CoreSession {
            job,
            sing_box,
            bridges: Vec::new(),
            clash_api,
            logs: Arc::clone(&logs),
        };

        // Ждём ответа Clash API `/connections` на 127.0.0.1 (до 5 сек)
        let mut ok = false;
        let mut last_err = String::new();
        for _ in 0..20 {
            if session.has_exited() {
                last_err = "sing-box process exited early".to_owned();
                break;
            }
            match session.clash_api.fetch_connections().await {
                Ok(_) => {
                    ok = true;
                    break;
                }
                Err(e) => {
                    last_err = e.to_string();
                }
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
        if !ok {
            let log_lines: Vec<String> = session
                .logs
                .read()
                .await
                .entries()
                .into_iter()
                .map(|l| format!("[{}] {}", l.source, l.message))
                .collect();
            panic!(
                "Clash API did not respond on 127.0.0.1:{api_port}: last_err={last_err}\nlogs:\n{}",
                log_lines.join("\n")
            );
        }

        // Дропаем CoreSession (включая JobObject) и проверяем отсутствие сиротского процесса
        drop(session);
        tokio::time::sleep(Duration::from_millis(350)).await;

        use windows_sys::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
        use windows_sys::Win32::System::Threading::{
            GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        };
        let alive = unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                false
            } else {
                let mut code = 0u32;
                let got = GetExitCodeProcess(h, &mut code);
                CloseHandle(h);
                got != 0 && code == STILL_ACTIVE as u32
            }
        };
        assert!(
            !alive,
            "sing-box.exe (PID {pid}) must terminate immediately when JobObject is dropped"
        );
    }
}
