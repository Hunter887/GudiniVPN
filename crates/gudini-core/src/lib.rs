//! Ядро GudiniVPN v2: модели конфигурации, обратная совместимость с v1.8.3,
//! оркестрация ядер через stdin/Job Objects, маршрутизация, пинг и runtime-стейт.

pub mod autopilot;
pub mod adapter;
pub mod config;
pub mod cores;
pub mod diagnostics;
pub mod error;
pub mod flags;
#[cfg(windows)]
pub mod kill_switch;
pub mod ping;
pub mod protocols;
pub mod routing;
pub mod service_ipc;
pub mod state;
pub mod storage;

pub use autopilot::{
    AutopilotDecision, AutopilotHealthSample, AutopilotNodeCandidate, AutopilotPhase,
    AutopilotStartPlan, AutopilotStateMachine, AutopilotStatusDto, compute_node_score,
    plan_autopilot_start, select_best_node,
};
pub use error::{GudiniError, Result};
pub use flags::{FlagAccent, FlagStore};
pub use state::{AppSnapshot, ConnectionStatus, CoreState, SpeedPoint, SpeedRingBuffer};
