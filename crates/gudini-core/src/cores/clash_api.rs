//! Клиент локального Clash API (`sing-box` / `mihomo`):
//! статистика трафика Up/Down, активные соединения, горячее переключение нод и авто-фоллбэк.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::error::{GudiniError, Result};
use crate::state::SpeedPoint;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClashConnectionMeta {
    #[serde(default)]
    pub network: String,
    #[serde(default)]
    pub host: String,
    #[serde(default, rename = "destinationIP")]
    pub destination_ip: String,
    #[serde(default, rename = "destinationPort")]
    pub destination_port: String,
    #[serde(default)]
    pub process: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClashFlow {
    #[serde(default)]
    pub metadata: ClashConnectionMeta,
    #[serde(default)]
    pub download: u64,
    #[serde(default)]
    pub upload: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClashConnectionsSnapshot {
    #[serde(default, rename = "downloadTotal")]
    pub download_total: u64,
    #[serde(default, rename = "uploadTotal")]
    pub upload_total: u64,
    #[serde(default)]
    pub connections: Option<Vec<ClashFlow>>,
}

// The one-second speed sampler needs only counters, not every active flow.
#[derive(Deserialize)]
pub struct TrafficTotals {
    #[serde(rename = "downloadTotal")]
    pub download_total: u64,
    #[serde(rename = "uploadTotal")]
    pub upload_total: u64,
}

#[derive(Clone)]
pub struct ClashApiClient {
    base_url: String,
    secret: String,
    http: reqwest::Client,
}

impl ClashApiClient {
    pub fn new(port: u16, secret: impl Into<String>) -> Result<Self> {
        let http = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(2))
            .build()
            .map_err(|e| GudiniError::Network(format!("Не удалось создать клиент Clash API: {e}")))?;
        Ok(Self {
            base_url: format!("http://127.0.0.1:{port}"),
            secret: secret.into(),
            http,
        })
    }

    pub async fn fetch_connections(&self) -> Result<ClashConnectionsSnapshot> {
        self.connections_response().await
    }

    pub async fn fetch_totals(&self) -> Result<TrafficTotals> {
        self.connections_response().await
    }

    async fn connections_response<T: serde::de::DeserializeOwned>(&self) -> Result<T> {
        let url = format!("{}/connections", self.base_url);
        let resp = self
            .http
            .get(&url)
            .bearer_auth(&self.secret)
            .send()
            .await
            .map_err(|e| GudiniError::Network(format!("Ошибка запроса /connections: {e}")))?;
        if !resp.status().is_success() {
            return Err(GudiniError::Network(format!(
                "Clash API /connections вернул HTTP {}.",
                resp.status().as_u16()
            )));
        }
        resp.json::<T>()
            .await
            .map_err(|e| GudiniError::Format(format!("Ошибка разбора ответа Clash API: {e}")))
    }

    /// Горячее переключение активной ноды в selector-группе без перезапуска ядра.
    pub async fn select_proxy(&self, group: &str, proxy_name: &str) -> Result<()> {
        let url = format!(
            "{}/proxies/{}",
            self.base_url,
            crate::protocols::percent_escape(group)
        );
        let resp = self
            .http
            .put(&url)
            .bearer_auth(&self.secret)
            .json(&json!({ "name": proxy_name }))
            .send()
            .await
            .map_err(|e| GudiniError::Network(format!("Ошибка переключения ноды: {e}")))?;
        if !resp.status().is_success() {
            return Err(GudiniError::Network(format!(
                "Clash API /proxies вернул HTTP {}.",
                resp.status().as_u16()
            )));
        }
        Ok(())
    }
}

/// Вычисляет мгновенную скорость Up/Down в байт/сек между двумя снимками счётчиков.
pub fn compute_speed_point(
    prev_down: u64,
    prev_up: u64,
    curr_down: u64,
    curr_up: u64,
    elapsed_ms: u64,
    now_ms: u64,
) -> SpeedPoint {
    let dt = elapsed_ms.max(1) as f64 / 1000.0;
    let delta_down = curr_down.checked_sub(prev_down).unwrap_or(curr_down);
    let delta_up = curr_up.checked_sub(prev_up).unwrap_or(curr_up);
    SpeedPoint {
        timestamp_ms: now_ms,
        down_bps: (delta_down as f64 / dt).round() as u64,
        up_bps: (delta_up as f64 / dt).round() as u64,
    }
}

/// Выбирает лучшую резервную ноду (минимальный пинг) среди доступных, отличную от `current_id`.
pub fn select_best_fallback(candidates: &[(String, Option<u32>)], current_id: &str) -> Option<String> {
    candidates
        .iter()
        .filter(|(id, delay)| id != current_id && delay.is_some())
        .min_by_key(|(_, delay)| delay.unwrap_or(u32::MAX))
        .map(|(id, _)| id.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_clash_connections_and_computes_speed_and_fallback() {
        let raw = r#"{
            "downloadTotal": 2048,
            "uploadTotal": 1024,
            "connections": [{
                "metadata": {
                    "network": "tcp",
                    "host": "example.org",
                    "destinationIP": "192.0.2.1",
                    "destinationPort": "443",
                    "process": "firefox.exe"
                },
                "download": 1500,
                "upload": 300
            }]
        }"#;
        let totals: TrafficTotals = serde_json::from_str(raw).unwrap();
        let snap: ClashConnectionsSnapshot = serde_json::from_str(raw).expect("clash json");
        assert_eq!(totals.download_total, snap.download_total);
        assert_eq!(totals.upload_total, snap.upload_total);
        assert_eq!(snap.download_total, 2048);
        assert_eq!(snap.upload_total, 1024);
        assert_eq!(snap.connections.as_ref().expect("flows").len(), 1);

        let pt = compute_speed_point(1000, 500, 3000, 1500, 2000, 999);
        assert_eq!(pt.down_bps, 1000);
        assert_eq!(pt.up_bps, 500);
        assert_eq!(pt.timestamp_ms, 999);

        let fallback = select_best_fallback(
            &[
                ("n1".to_owned(), Some(20)),
                ("n2".to_owned(), Some(120)),
                ("n3".to_owned(), Some(45)),
                ("n4".to_owned(), None),
            ],
            "n1",
        );
        assert_eq!(fallback.as_deref(), Some("n3"));
    }
}
