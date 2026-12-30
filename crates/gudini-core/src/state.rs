//! Единый runtime-стейт ядра и кольцевой буфер скорости для гидрации UI
//! после Destroy-on-Close в трее.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

pub const SPEED_HISTORY_CAPACITY: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum ConnectionStatus {
    #[default]
    Disconnected,
    Connecting,
    Connected,
    Interrupted,
    Disconnecting,
    Reconnecting,
    Error,
}


#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct SpeedPoint {
    pub timestamp_ms: u64,
    pub down_bps: u64,
    pub up_bps: u64,
}

/// Кольцевой буфер фиксированной ёмкости (60 точек) без неконтролируемого роста памяти.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpeedRingBuffer {
    capacity: usize,
    points: VecDeque<SpeedPoint>,
}

impl Default for SpeedRingBuffer {
    fn default() -> Self {
        Self::new(SPEED_HISTORY_CAPACITY)
    }
}

impl SpeedRingBuffer {
    pub fn new(capacity: usize) -> Self {
        let cap = capacity.max(1);
        Self {
            capacity: cap,
            points: VecDeque::with_capacity(cap),
        }
    }

    pub fn push(&mut self, point: SpeedPoint) {
        if self.points.len() == self.capacity {
            self.points.pop_front();
        }
        self.points.push_back(point);
    }

    pub fn as_vec(&self) -> Vec<SpeedPoint> {
        self.points.iter().copied().collect()
    }

    pub fn len(&self) -> usize {
        self.points.len()
    }

    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    pub fn clear(&mut self) {
        self.points.clear();
    }
}

/// Снимок состояния для мгновенной гидрации Svelte UI за один IPC-вызов.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSnapshot {
    pub version: String,
    pub status: ConnectionStatus,
    pub mode: String,
    pub active_server_name: Option<String>,
    pub active_country_code: Option<String>,
    pub active_accent_hue: Option<u16>,
    pub active_accent_hex: Option<String>,
    pub active_latency_ms: Option<i32>,
    pub connected_since_ms: Option<u64>,
    pub down_total_bytes: u64,
    pub up_total_bytes: u64,
    pub speed_history: Vec<SpeedPoint>,
    pub to_tray: bool,
    pub can_install_service: bool,
    pub lite_recommended: bool,
    pub mixed_port: Option<u16>,
    pub service_available: bool,
    pub is_elevated: bool,
    pub status_message: Option<String>,
}

/// Основное состояние приложения, постоянно живущее в Rust-процессе.
#[derive(Debug, Clone)]
pub struct CoreState {
    pub status: ConnectionStatus,
    pub mode: String,
    pub active_server_name: Option<String>,
    pub active_country_code: Option<String>,
    pub active_accent_hue: Option<u16>,
    pub active_accent_hex: Option<String>,
    pub active_latency_ms: Option<i32>,
    pub connected_since_ms: Option<u64>,
    pub down_total_bytes: u64,
    pub up_total_bytes: u64,
    pub speed_history: SpeedRingBuffer,
    pub to_tray: bool,
    pub can_install_service: bool,
    pub lite_recommended: bool,
    pub mixed_port: Option<u16>,
    pub service_available: bool,
    pub is_elevated: bool,
    pub status_message: Option<String>,
}

impl Default for CoreState {
    fn default() -> Self {
        Self {
            status: ConnectionStatus::Disconnected,
            mode: "TUN".to_owned(),
            active_server_name: None,
            active_country_code: None,
            active_accent_hue: None,
            active_accent_hex: None,
            active_latency_ms: None,
            connected_since_ms: None,
            down_total_bytes: 0,
            up_total_bytes: 0,
            speed_history: SpeedRingBuffer::new(SPEED_HISTORY_CAPACITY),
            to_tray: true,
            can_install_service: false,
            lite_recommended: false,
            mixed_port: None,
            service_available: false,
            is_elevated: false,
            status_message: None,
        }
    }
}

impl CoreState {
    pub fn snapshot(&self) -> AppSnapshot {
        AppSnapshot {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            status: self.status,
            mode: self.mode.clone(),
            active_server_name: self.active_server_name.clone(),
            active_country_code: self.active_country_code.clone(),
            active_accent_hue: self.active_accent_hue,
            active_accent_hex: self.active_accent_hex.clone(),
            active_latency_ms: self.active_latency_ms,
            connected_since_ms: self.connected_since_ms,
            down_total_bytes: self.down_total_bytes,
            up_total_bytes: self.up_total_bytes,
            speed_history: self.speed_history.as_vec(),
            to_tray: self.to_tray,
            can_install_service: self.can_install_service,
            lite_recommended: self.lite_recommended,
            mixed_port: self.mixed_port,
            service_available: self.service_available,
            is_elevated: self.is_elevated,
            status_message: self.status_message.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_buffer_keeps_last_n_points() {
        let mut ring = SpeedRingBuffer::new(3);
        for i in 1..=5 {
            ring.push(SpeedPoint {
                timestamp_ms: i,
                down_bps: i * 100,
                up_bps: i * 10,
            });
        }
        assert_eq!(ring.len(), 3);
        let items = ring.as_vec();
        assert_eq!(items[0].timestamp_ms, 3);
        assert_eq!(items[2].timestamp_ms, 5);
    }
}
