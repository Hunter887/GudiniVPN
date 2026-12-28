use crate::orchestrator::{AppRuntime, detect_edition};
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use gudini_core::storage::Edition;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tauri::Emitter;
use tokio::{
    fs,
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::Command,
};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const RELEASES: &str = "https://github.com/Hunter887/GudiniVPN/releases";
const API: &str = "https://api.github.com/repos/Hunter887/GudiniVPN/releases/latest";
const MAX: u64 = 512 * 1024 * 1024;
static BUSY: AtomicBool = AtomicBool::new(false);
static CHECKED: AtomicBool = AtomicBool::new(false);
pub fn installing() -> bool {
    BUSY.load(Ordering::Acquire)
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
}
#[derive(Serialize)]
pub struct Offer {
    version: String,
    size: u64,
    portable: bool,
    #[serde(skip)]
    hash: String,
}

fn number(s: &str) -> Result<[u32; 3]> {
    let mut nums = [0; 3];
    let mut parts = s.split('.');
    for n in &mut nums {
        let p = parts.next().context("missing version")?;
        *n = p.parse()?;
        ensure!(p == n.to_string(), "invalid version");
    }
    ensure!(parts.next().is_none(), "extra version part");
    Ok(nums)
}
fn filename(version: &str, portable: bool) -> String {
    if portable {
        format!("Gudini-{version}-Portable-x64.zip")
    } else {
        "setup.exe".into()
    }
}
fn validate(hash: &str, size: u64) -> Result<String> {
    ensure!(
        (1..=MAX).contains(&size)
            && hash.len() == 64
            && hash.bytes().all(|c| c.is_ascii_hexdigit()),
        "invalid asset"
    );
    Ok(hash.to_ascii_lowercase())
}
fn client() -> Result<Client> {
    Ok(Client::builder()
        .user_agent(concat!("Gudini/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .connect_timeout(Duration::from_secs(8))
        .read_timeout(Duration::from_secs(25))
        .redirect(reqwest::redirect::Policy::custom(|a| {
            if a.previous().len() < 6
                && a.url().scheme() == "https"
                && matches!(
                    a.url().host_str(),
                    Some(
                        "github.com"
                            | "release-assets.githubusercontent.com"
                            | "objects.githubusercontent.com"
                            | "api.github.com"
                    )
                )
            {
                a.follow()
            } else {
                a.stop()
            }
        }))
        .build()?)
}
async fn small(c: &Client, url: &str) -> Result<Vec<u8>> {
    let mut r = c
        .get(url)
        .timeout(Duration::from_secs(15))
        .send()
        .await?
        .error_for_status()?;
    let mut buf = Vec::new();
    while let Some(chunk) = r.chunk().await? {
        ensure!(buf.len() + chunk.len() <= 1024 * 1024, "oversized metadata");
        buf.extend_from_slice(&chunk)
    }
    Ok(buf)
}
async fn lookup(
    c: &Client,
    portable: bool,
    fallback: bool,
    current: &str,
) -> Result<Option<Offer>> {
    let mut assets = Vec::new();
    let tag = if fallback {
        let r = c
            .get(format!("{RELEASES}/latest"))
            .timeout(Duration::from_secs(12))
            .send()
            .await?
            .error_for_status()?;
        r.url()
            .as_str()
            .strip_prefix(&format!("{RELEASES}/tag/"))
            .context("unexpected release URL")?
            .to_owned()
    } else {
        let release: Release = serde_json::from_slice(&small(c, API).await?)?;
        ensure!(!release.draft && !release.prerelease, "unstable release");
        assets = release.assets;
        release.tag_name
    };
    let version = tag.strip_prefix('v').context("invalid tag")?;
    if number(version)? <= number(current)? {
        return Ok(None);
    }
    let name = filename(version, portable);
    let (hash, size) = if fallback {
        let base = format!("{RELEASES}/download/{tag}");
        let sums = String::from_utf8(small(c, &format!("{base}/SHA256SUMS.txt")).await?)?;
        let hash = sums
            .lines()
            .find_map(|line| line.strip_suffix(&format!(" *{name}")))
            .context("missing checksum")?;
        let size = c
            .head(format!("{base}/{name}"))
            .timeout(Duration::from_secs(12))
            .send()
            .await?
            .error_for_status()?
            .headers()
            .get("content-length")
            .context("missing length")?
            .to_str()?
            .parse()?;
        (validate(hash, size)?, size)
    } else {
        let a = assets
            .iter()
            .find(|a| a.name == name)
            .context("missing asset")?;
        let hash = a
            .digest
            .as_deref()
            .and_then(|d| d.strip_prefix("sha256:"))
            .context("missing digest")?;
        (validate(hash, a.size)?, a.size)
    };
    Ok(Some(Offer {
        version: version.into(),
        portable,
        size,
        hash,
    }))
}
async fn latest(c: &Client) -> Result<Option<Offer>> {
    let portable = matches!(detect_edition(), Edition::Portable);
    match lookup(c, portable, false, VERSION).await {
        Ok(o) => Ok(o),
        Err(err) => {
            tracing::warn!("GitHub API: {err}");
            lookup(c, portable, true, VERSION).await
        }
    }
}
#[tauri::command]
pub async fn check_app_update(manual: bool) -> Result<Option<Offer>, String> {
    if !manual && CHECKED.swap(true, Ordering::AcqRel) {
        return Ok(None);
    }
    let c = client().map_err(|e| e.to_string())?;
    latest(&c).await.map_err(|e| {
        tracing::warn!("GitHub Releases: {e}");
        "Не удалось получить версию с GitHub. Проверьте доступ к github.com и повторите позже."
            .into()
    })
}

#[derive(Clone, Copy, Serialize)]
struct DownloadProgress {
    percent: u64,
    bytes_per_second: u64,
}

fn sample(received: u64, total: u64, previous: u64, elapsed: Duration) -> DownloadProgress {
    DownloadProgress {
        percent: (received * 100 / total).min(99),
        bytes_per_second: ((received - previous) as f64 / elapsed.as_secs_f64().max(0.001)).round()
            as u64,
    }
}

async fn download(
    c: &Client,
    o: &Offer,
    path: &Path,
    mut report: impl FnMut(DownloadProgress),
) -> Result<()> {
    let name = filename(&o.version, o.portable);
    let mut r = c
        .get(format!("{RELEASES}/download/v{}/{name}", o.version))
        .timeout(Duration::from_secs(600))
        .send()
        .await?
        .error_for_status()?;
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)
        .await?;
    let mut hash = Sha256::new();
    let mut count = 0;
    let mut previous = 0;
    let mut last = tokio::time::Instant::now();
    let period = Duration::from_millis(500);
    let mut ticks = tokio::time::interval_at(last + period, period);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        // Keep the pending read alive across ticks, including stalled transfers.
        let read = r.chunk();
        tokio::pin!(read);
        let chunk = loop {
            tokio::select! {
                chunk = &mut read => break chunk?,
                _ = ticks.tick() => {
                    let now = tokio::time::Instant::now();
                    report(sample(count, o.size, previous, now - last));
                    previous = count;
                    last = now;
                }
            }
        };
        let Some(chunk) = chunk else { break };
        count += chunk.len() as u64;
        ensure!(count <= o.size, "Файл больше ожидаемого");
        hash.update(&chunk);
        file.write_all(&chunk).await?;
    }
    file.sync_all().await?;
    ensure!(
        count == o.size && format!("{:x}", hash.finalize()) == o.hash,
        "Не совпадает размер или SHA-256. Установка отменена."
    );
    report(DownloadProgress {
        percent: 100,
        bytes_per_second: 0,
    });
    Ok(())
}

#[cfg(windows)]
async fn launch(o: &Offer, dir: &Path) -> Result<()> {
    let exe = std::env::current_exe()?;
    let shell = Path::new(&std::env::var_os("SystemRoot").context("Windows")?)
        .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let encoded = STANDARD.encode(
        include_str!("update.ps1")
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>(),
    );
    let mut child = Command::new(shell)
        .creation_flags(0x08000000)
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-EncodedCommand",
            &encoded,
        ])
        .current_dir(dir)
        .env("GUDINI_PARENT", std::process::id().to_string())
        .env("GUDINI_TARGET", exe)
        .env("GUDINI_VERSION", &o.version)
        .env("GUDINI_HASH", &o.hash)
        .env("GUDINI_KIND", if o.portable { "portable" } else { "setup" })
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    let mut lines = BufReader::new(child.stdout.take().context("stdout")?).lines();
    let ready = match tokio::time::timeout(Duration::from_secs(90), lines.next_line()).await {
        Ok(Ok(line)) => line,
        _ => {
            let _ = child.kill().await;
            anyhow::bail!("Истекло время подготовки обновления");
        }
    };
    ensure!(ready.as_deref()==Some("READY"),"{}",ready.unwrap_or_else(||"Не удалось подготовить установку. Проверьте доступ к PowerShell и папке приложения.".into()));

    Ok(())
}
#[cfg(not(windows))]
async fn launch(_: &Offer, _: &Path) -> Result<()> {
    anyhow::bail!("Требуется Windows")
}

#[tauri::command]
pub async fn install_app_update(
    app: tauri::AppHandle,
    runtime: tauri::State<'_, AppRuntime>,
    version: String,
) -> Result<(), String> {
    if BUSY.swap(true, Ordering::AcqRel) {
        return Err("Обновление уже запущено".into());
    }
    let dir = std::env::temp_dir().join(format!("Gudini-update-{}", uuid::Uuid::new_v4()));
    let result: Result<()> = async {
        let c = client()?;
        let o = latest(&c)
            .await
            .context("Не удалось повторно проверить релиз GitHub")?
            .context("Нет новой версии")?;
        ensure!(
            o.version == version,
            "Появилась другая версия. Повторите проверку."
        );
        fs::create_dir(&dir)
            .await
            .context("Нет доступа к временной папке")?;
        let file = dir.join(if o.portable {
            "update.zip"
        } else {
            "setup.exe"
        });
        download(&c, &o, &file, |progress| {
            let _ = app.emit("update-progress", progress);
        })
        .await
        .context("Ошибка загрузки или проверки обновления")?;
        launch(&o, &dir).await?;
        runtime.disconnect().await;
        app.exit(0);
        Ok(())
    }
    .await;
    if let Err(e) = result {
        BUSY.store(false, Ordering::Release);
        for name in ["setup.exe", "update.zip"] {
            let _ = fs::remove_file(dir.join(name)).await;
        }
        let _ = fs::remove_dir(dir).await;
        tracing::warn!("Update failed: {e:#}");
        return Err(e.to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn download_speed_uses_interval_bytes_and_actual_time() {
        let p = sample(3000, 10000, 2000, Duration::from_millis(500));
        assert_eq!((p.percent, p.bytes_per_second), (30, 2000));
        assert_eq!(
            sample(3000, 10000, 3000, Duration::from_secs(2)).bytes_per_second,
            0
        );
        assert_eq!(
            sample(10000, 10000, 3000, Duration::from_secs(1)).percent,
            99
        );
    }

    #[test]
    fn stable_versions_only() {
        assert!(number("2.0.10").unwrap() > number("2.0.9").unwrap());
        for bad in ["2.0", "2.1.1.0", "2.0.2-beta", "2.0.1/../", "02.1.2"] {
            assert!(number(bad).is_err())
        }
        assert!(validate(&"a".repeat(64), MAX).is_ok());
        assert!(validate(&"x".repeat(64), 1).is_err());
        assert!(validate(&"a".repeat(64), 0).is_err());
    }
    #[tokio::test]
    #[ignore = "Live GitHub release downloads"]
    async fn github() {
        let c = client().unwrap();
        for portable in [false, true] {
            let o = lookup(&c, portable, false, "2.0.0").await.unwrap().unwrap();
            let b = lookup(&c, portable, true, "2.0.0").await.unwrap().unwrap();
            assert_eq!((&o.version, o.size, &o.hash), (&b.version, b.size, &b.hash));
            let path = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
            let mut last = 0;
            download(&c, &o, &path, |p| {
                assert!(p.percent >= last);
                last = p.percent;
                println!("{}% {} B/s", p.percent, p.bytes_per_second);
            })
            .await
            .unwrap();
            assert_eq!(last, 100);
            fs::remove_file(path).await.unwrap();
        }
    }
}
