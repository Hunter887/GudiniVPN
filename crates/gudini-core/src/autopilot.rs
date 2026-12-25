//! Интеллектуальный Автопилот (Self-Healing Autopilot) для режима «Авто»:
//! - авто-выбор транспорта (`TUN` при доступной службе/правах, иначе бесшовный `System Proxy`);
//! - скоринг узлов с учётом пинга, джиттера и штрафов за сбои;
//! - строгая защита от флаппинга (3 последовательных сбоя, кулдаун 90 сек, ≤3 переключений за 10 мин,
//!   порог улучшения ≥35%, пауза при полном падении интернета);
//! - ступенчатое самолечение (горячее переключение ноды / включение `TlsFragment` при ТСПУ).

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

/// Порог `Real Delay`, выше которого замер считается деградировавшим (мс).
pub const DEGRADED_LATENCY_THRESHOLD_MS: u32 = 380;
/// Сколько последовательных плохих замеров нужно для реакции (анти-флаппинг).
pub const CONFIRMATION_FAILS_REQUIRED: u8 = 3;
/// Минимальный интервал между авто-переключениями серверов (сек).
pub const SWITCH_COOLDOWN_SECS: u64 = 90;
/// Максимум авто-переключений в скользящем окне 10 минут (circuit breaker).
pub const MAX_SWITCHES_PER_10_MIN: usize = 3;
/// Окно circuit breaker (10 минут в секундах).
pub const SWITCH_WINDOW_SECS: u64 = 600;
/// Новый сервер должен быть быстрее текущего минимум на 35%.
pub const MIN_IMPROVEMENT_RATIO: f64 = 0.35;
/// Штраф к скорингу за каждый прошлый сбой узла (мс).
pub const FAIL_PENALTY_MS: u32 = 120;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutopilotNodeCandidate {
    pub index: usize,
    pub favorite_key: String,
    pub latency_ms: Option<u32>,
    pub jitter_ms: u32,
    pub fail_count: u32,
}

/// Вычисляет интегральный скоринг узла (меньше — лучше):
/// `score = latency_ms + jitter_ms + fail_count * 120`.
pub fn compute_node_score(latency_ms: u32, jitter_ms: u32, fail_count: u32) -> u32 {
    latency_ms
        .saturating_add(jitter_ms)
        .saturating_add(fail_count.saturating_mul(FAIL_PENALTY_MS))
}

/// Выбирает индекс лучшего доступного узла по скорингу.
pub fn select_best_node(candidates: &[AutopilotNodeCandidate]) -> Option<usize> {
    candidates
        .iter()
        .filter_map(|c| {
            let ms = c.latency_ms?;
            Some((compute_node_score(ms, c.jitter_ms, c.fail_count), c.index))
        })
        .min_by_key(|(score, idx)| (*score, *idx))
        .map(|(_, idx)| idx)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutopilotStartPlan {
    pub use_tun: bool,
    pub use_proxy: bool,
    pub enable_strict_shield: bool,
    pub resolver: i32,
    pub chosen_server_index: Option<usize>,
    pub summary: String,
}

/// Формирует оптимальный план старта для режима «Авто»:
/// - `TUN` при доступной службе `GudiniVpnService` или правах администратора;
/// - иначе бесшовный `System Proxy` без ошибок доступа;
/// - `StrictShield = true` и быстрый DoH (`1` = Cloudflare, если ранее не выбран).
pub fn plan_autopilot_start(
    service_available: bool,
    is_elevated: bool,
    candidates: &[AutopilotNodeCandidate],
) -> AutopilotStartPlan {
    let use_tun = service_available || is_elevated;
    let use_proxy = !use_tun;
    let chosen_server_index = select_best_node(candidates);
    let transport_label = if use_tun { "TUN" } else { "System Proxy" };
    let summary = match chosen_server_index {
        Some(idx) => {
            format!("Автопилот: {transport_label} + Zero-Leak + Cloudflare DoH (узел #{idx})")
        }
        None => format!("Автопилот: {transport_label} + Zero-Leak + Cloudflare DoH"),
    };
    AutopilotStartPlan {
        use_tun,
        use_proxy,
        enable_strict_shield: true,
        resolver: 1,
        chosen_server_index,
        summary,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AutopilotPhase {
    #[default]
    Idle,
    Monitoring,
    DegradedConfirming,
    Cooldown,
    WaitingForInternet,
    CircuitBreakerOpen,
    EscalatedTlsFragment,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutopilotStatusDto {
    pub enabled: bool,
    pub phase: AutopilotPhase,
    pub consecutive_failures: u8,
    pub switches_last_10m: usize,
    pub cooldown_remaining_secs: u64,
    pub last_action: Option<String>,
    pub last_reason: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AutopilotHealthSample {
    pub now_secs: u64,
    pub internet_reachable: bool,
    pub tcp_latency_ms: Option<u32>,
    pub real_delay_ms: Option<u32>,
    pub current_server_index: usize,
    pub candidates: Vec<AutopilotNodeCandidate>,
    pub tls_fragment_enabled: bool,
    pub clash_api_available: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutopilotDecision {
    Hold {
        reason: String,
    },
    WaitForInternet {
        reason: String,
    },
    HotSwitchNode {
        target_index: usize,
        improvement_pct: u8,
        reason: String,
    },
    EnableTlsFragment {
        reason: String,
    },
}

/// Конечный автомат Автопилота с гистерезисом против флаппинга.
#[derive(Debug, Clone, Default)]
pub struct AutopilotStateMachine {
    phase: AutopilotPhase,
    consecutive_failures: u8,
    last_switch_at_secs: Option<u64>,
    switch_timestamps: VecDeque<u64>,
    last_action: Option<String>,
    last_reason: Option<String>,
}

impl AutopilotStateMachine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        self.phase = AutopilotPhase::Idle;
        self.consecutive_failures = 0;
        self.last_switch_at_secs = None;
        self.switch_timestamps.clear();
        self.last_action = None;
        self.last_reason = None;
    }

    pub fn record_manual_action(&mut self, action: impl Into<String>, reason: impl Into<String>) {
        self.last_action = Some(action.into());
        self.last_reason = Some(reason.into());
    }

    fn prune_window(&mut self, now_secs: u64) {
        while let Some(&ts) = self.switch_timestamps.front() {
            if now_secs.saturating_sub(ts) > SWITCH_WINDOW_SECS {
                self.switch_timestamps.pop_front();
            } else {
                break;
            }
        }
    }

    pub fn status_dto(&mut self, enabled: bool, now_secs: u64) -> AutopilotStatusDto {
        self.prune_window(now_secs);
        let cooldown_remaining_secs = self
            .last_switch_at_secs
            .map(|last| SWITCH_COOLDOWN_SECS.saturating_sub(now_secs.saturating_sub(last)))
            .unwrap_or(0);
        AutopilotStatusDto {
            enabled,
            phase: if enabled {
                self.phase
            } else {
                AutopilotPhase::Idle
            },
            consecutive_failures: self.consecutive_failures,
            switches_last_10m: self.switch_timestamps.len(),
            cooldown_remaining_secs,
            last_action: self.last_action.clone(),
            last_reason: self.last_reason.clone(),
        }
    }

    pub fn evaluate(&mut self, sample: &AutopilotHealthSample) -> AutopilotDecision {
        self.prune_window(sample.now_secs);

        // Если пропал интернет у провайдера — ждём восстановления сети и не перебираем серверы.
        if !sample.internet_reachable {
            self.phase = AutopilotPhase::WaitingForInternet;
            let reason = "Провайдер/шлюз недоступен — ожидание восстановления сети".to_owned();
            self.last_reason = Some(reason.clone());
            return AutopilotDecision::WaitForInternet { reason };
        }

        let is_degraded = match sample.real_delay_ms {
            None => true,
            Some(ms) => ms > DEGRADED_LATENCY_THRESHOLD_MS,
        };

        if !is_degraded {
            self.consecutive_failures = 0;
            let cooldown_left = self
                .last_switch_at_secs
                .map(|last| SWITCH_COOLDOWN_SECS.saturating_sub(sample.now_secs.saturating_sub(last)))
                .unwrap_or(0);
            self.phase = if cooldown_left > 0 {
                AutopilotPhase::Cooldown
            } else {
                AutopilotPhase::Monitoring
            };
            let reason = format!(
                "Канал стабилен ({} ms)",
                sample.real_delay_ms.unwrap_or(0)
            );
            self.last_reason = Some(reason.clone());
            return AutopilotDecision::Hold { reason };
        }

        self.consecutive_failures = self.consecutive_failures.saturating_add(1);
        if self.consecutive_failures < CONFIRMATION_FAILS_REQUIRED {
            self.phase = AutopilotPhase::DegradedConfirming;
            let reason = format!(
                "Подтверждение деградации ({}/{} замеров)",
                self.consecutive_failures, CONFIRMATION_FAILS_REQUIRED
            );
            self.last_reason = Some(reason.clone());
            return AutopilotDecision::Hold { reason };
        }

        // Ступень 2 (ТСПУ): TCP проходит быстро (<120 ms), а TLS/HTTP 204 виснет или >380 ms.
        let looks_like_tspu = matches!(sample.tcp_latency_ms, Some(tcp) if tcp < 120)
            && !sample.tls_fragment_enabled;
        if looks_like_tspu {
            self.consecutive_failures = 0;
            self.phase = AutopilotPhase::EscalatedTlsFragment;
            let action =
                "Автопилот: обнаружена фильтрация SNI (ТСПУ) → включена фрагментация TLS".to_owned();
            let reason = format!(
                "TCP {} ms, но HTTP 204 {}",
                sample.tcp_latency_ms.unwrap_or(0),
                sample
                    .real_delay_ms
                    .map(|ms| format!("{ms} ms"))
                    .unwrap_or_else(|| "таймаут".to_owned())
            );
            self.last_action = Some(action.clone());
            self.last_reason = Some(reason);
            return AutopilotDecision::EnableTlsFragment { reason: action };
        }

        // Проверяем кулдаун (90 сек) и circuit breaker (≤3 переключений за 10 мин).
        if let Some(last) = self.last_switch_at_secs {
            let elapsed = sample.now_secs.saturating_sub(last);
            if elapsed < SWITCH_COOLDOWN_SECS {
                let left = SWITCH_COOLDOWN_SECS - elapsed;
                self.phase = AutopilotPhase::Cooldown;
                self.consecutive_failures = 0;
                let reason = format!("Кулдаун защиты от флаппинга (осталось {left} сек)");
                self.last_reason = Some(reason.clone());
                return AutopilotDecision::Hold { reason };
            }
        }
        if self.switch_timestamps.len() >= MAX_SWITCHES_PER_10_MIN {
            self.phase = AutopilotPhase::CircuitBreakerOpen;
            let reason = "Лимит 3 авто-переключений за 10 мин достигнут (Circuit Breaker)".to_owned();
            self.last_reason = Some(reason.clone());
            return AutopilotDecision::Hold { reason };
        }

        // Ступень 1 (Горячее переключение): ищем лучший альтернативный узел.
        let alternatives: Vec<&AutopilotNodeCandidate> = sample
            .candidates
            .iter()
            .filter(|c| c.index != sample.current_server_index && c.latency_ms.is_some())
            .collect();

        let best = alternatives
            .into_iter()
            .map(|c| {
                let ms = c.latency_ms.unwrap_or(u32::MAX);
                let score = compute_node_score(ms, c.jitter_ms, c.fail_count);
                (score, ms, c.index)
            })
            .min_by_key(|(score, _, idx)| (*score, *idx));

        let Some((_best_score, best_ms, target_index)) = best else {
            let reason = "Нет проверенных альтернативных узлов".to_owned();
            self.last_reason = Some(reason.clone());
            return AutopilotDecision::Hold { reason };
        };

        let improvement_pct = match sample.real_delay_ms {
            None => 100u8,
            Some(0) => 0,
            Some(cur_ms) => {
                if best_ms >= cur_ms {
                    0
                } else {
                    let ratio = (cur_ms - best_ms) as f64 / cur_ms as f64;
                    if ratio < MIN_IMPROVEMENT_RATIO {
                        let reason = format!(
                            "Лучшая альтернатива ({best_ms} ms) быстрее менее чем на 35% от текущего ({cur_ms} ms)"
                        );
                        self.last_reason = Some(reason.clone());
                        return AutopilotDecision::Hold { reason };
                    }
                    (ratio * 100.0).round().clamp(1.0, 99.0) as u8
                }
            }
        };

        if sample.real_delay_ms.is_some() && improvement_pct == 0 {
            let reason = "Текущий узел не хуже альтернатив".to_owned();
            self.last_reason = Some(reason.clone());
            return AutopilotDecision::Hold { reason };
        }

        self.consecutive_failures = 0;
        self.last_switch_at_secs = Some(sample.now_secs);
        self.switch_timestamps.push_back(sample.now_secs);
        self.phase = AutopilotPhase::Cooldown;

        let mode_hint = if sample.clash_api_available {
            "горячее переключение через Clash API"
        } else {
            "переключение активного узла"
        };
        let reason = format!(
            "Автопилот: {mode_hint} на узел #{target_index} ({best_ms} ms, лучше на {improvement_pct}%)"
        );
        self.last_action = Some(reason.clone());
        self.last_reason = Some(reason.clone());

        AutopilotDecision::HotSwitchNode {
            target_index,
            improvement_pct,
            reason,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cand(index: usize, latency_ms: Option<u32>, jitter_ms: u32, fail_count: u32) -> AutopilotNodeCandidate {
        AutopilotNodeCandidate {
            index,
            favorite_key: format!("k{index}"),
            latency_ms,
            jitter_ms,
            fail_count,
        }
    }

    #[test]
    fn scores_nodes_with_jitter_and_failure_penalty() {
        assert_eq!(compute_node_score(60, 10, 0), 70);
        assert_eq!(compute_node_score(60, 10, 2), 310);

        let list = vec![
            cand(0, Some(50), 80, 1), // 250
            cand(1, Some(75), 5, 0),  // 80 -> winner
            cand(2, None, 0, 0),      // skipped
        ];
        assert_eq!(select_best_node(&list), Some(1));
    }

    #[test]
    fn plans_start_tun_or_proxy_seamlessly() {
        let list = vec![cand(0, Some(90), 5, 0), cand(1, Some(45), 2, 0)];
        let with_svc = plan_autopilot_start(true, false, &list);
        assert!(with_svc.use_tun);
        assert!(!with_svc.use_proxy);
        assert!(with_svc.enable_strict_shield);
        assert_eq!(with_svc.chosen_server_index, Some(1));

        let fallback = plan_autopilot_start(false, false, &list);
        assert!(!fallback.use_tun);
        assert!(fallback.use_proxy);
        assert!(fallback.enable_strict_shield);
    }

    #[test]
    fn requires_three_consecutive_failures_to_prevent_flapping() {
        let mut sm = AutopilotStateMachine::new();
        let cands = vec![cand(0, Some(450), 20, 0), cand(1, Some(60), 5, 0)];

        let sample = |now_secs, real_delay_ms| AutopilotHealthSample {
            now_secs,
            internet_reachable: true,
            tcp_latency_ms: Some(300),
            real_delay_ms,
            current_server_index: 0,
            candidates: cands.clone(),
            tls_fragment_enabled: true,
            clash_api_available: true,
        };

        assert!(matches!(sm.evaluate(&sample(10, Some(450))), AutopilotDecision::Hold { .. }));
        assert_eq!(sm.phase, AutopilotPhase::DegradedConfirming);
        assert!(matches!(sm.evaluate(&sample(18, Some(480))), AutopilotDecision::Hold { .. }));
        // Разовое восстановление сбрасывает счётчик
        assert!(matches!(sm.evaluate(&sample(26, Some(120))), AutopilotDecision::Hold { .. }));
        assert_eq!(sm.consecutive_failures, 0);

        // Только 3 подряд приводят к переключению
        assert!(matches!(sm.evaluate(&sample(34, Some(500))), AutopilotDecision::Hold { .. }));
        assert!(matches!(sm.evaluate(&sample(42, None)), AutopilotDecision::Hold { .. }));
        assert!(matches!(
            sm.evaluate(&sample(50, None)),
            AutopilotDecision::HotSwitchNode { target_index: 1, .. }
        ));
    }

    #[test]
    fn enforces_90s_cooldown_circuit_breaker_and_35pct_improvement() {
        let mut sm = AutopilotStateMachine::new();
        // Альтернатива 320 ms против 400 ms = только 20% улучшения -> не переключаемся
        let close_cands = vec![cand(0, Some(400), 5, 0), cand(1, Some(320), 5, 0)];
        let make = |now_secs, cands: &Vec<AutopilotNodeCandidate>, cur_ms| AutopilotHealthSample {
            now_secs,
            internet_reachable: true,
            tcp_latency_ms: Some(350),
            real_delay_ms: cur_ms,
            current_server_index: 0,
            candidates: cands.clone(),
            tls_fragment_enabled: true,
            clash_api_available: true,
        };

        sm.evaluate(&make(1, &close_cands, Some(400)));
        sm.evaluate(&make(2, &close_cands, Some(400)));
        assert!(matches!(
            sm.evaluate(&make(3, &close_cands, Some(400))),
            AutopilotDecision::Hold { .. }
        ));

        // 3 быстрых переключения с интервалом >= 90 сек
        sm.reset();
        let good_cands = vec![cand(0, Some(500), 5, 0), cand(1, Some(60), 5, 0)];
        for (i, t) in [10u64, 110, 210].iter().enumerate() {
            sm.evaluate(&make(*t, &good_cands, None));
            sm.evaluate(&make(*t + 1, &good_cands, None));
            let dec = sm.evaluate(&make(*t + 2, &good_cands, None));
            assert!(
                matches!(dec, AutopilotDecision::HotSwitchNode { target_index: 1, .. }),
                "switch #{i} at t={t} failed: {dec:?}"
            );
            if i == 0 {
                // Внутри кулдауна 90 сек переключение блокируется
                sm.evaluate(&make(*t + 20, &good_cands, None));
                sm.evaluate(&make(*t + 21, &good_cands, None));
                assert!(matches!(
                    sm.evaluate(&make(*t + 22, &good_cands, None)),
                    AutopilotDecision::Hold { .. }
                ));
            }
        }

        // 4-е переключение внутри окна 10 минут блокируется circuit breaker
        sm.evaluate(&make(320, &good_cands, None));
        sm.evaluate(&make(321, &good_cands, None));
        assert!(matches!(
            sm.evaluate(&make(322, &good_cands, None)),
            AutopilotDecision::Hold { .. }
        ));
        assert_eq!(sm.phase, AutopilotPhase::CircuitBreakerOpen);
    }

    #[test]
    fn waits_for_internet_when_provider_is_down() {
        let mut sm = AutopilotStateMachine::new();
        let sample = AutopilotHealthSample {
            now_secs: 100,
            internet_reachable: false,
            tcp_latency_ms: None,
            real_delay_ms: None,
            current_server_index: 0,
            candidates: vec![cand(1, Some(40), 2, 0)],
            tls_fragment_enabled: false,
            clash_api_available: false,
        };
        assert!(matches!(sm.evaluate(&sample), AutopilotDecision::WaitForInternet { .. }));
        assert_eq!(sm.phase, AutopilotPhase::WaitingForInternet);
        assert_eq!(sm.status_dto(true, 100).switches_last_10m, 0);
    }

    #[test]
    fn escalates_to_tls_fragment_on_tspu_sni_blocking() {
        let mut sm = AutopilotStateMachine::new();
        let sample = |t| AutopilotHealthSample {
            now_secs: t,
            internet_reachable: true,
            tcp_latency_ms: Some(45),
            real_delay_ms: None,
            current_server_index: 0,
            candidates: vec![cand(0, None, 0, 0), cand(1, Some(70), 4, 0)],
            tls_fragment_enabled: false,
            clash_api_available: true,
        };
        sm.evaluate(&sample(1));
        sm.evaluate(&sample(8));
        let dec = sm.evaluate(&sample(15));
        assert!(matches!(dec, AutopilotDecision::EnableTlsFragment { .. }));
        assert_eq!(sm.phase, AutopilotPhase::EscalatedTlsFragment);
        assert!(
            sm.status_dto(true, 15)
                .last_action
                .unwrap_or_default()
                .contains("фрагментация TLS")
        );
    }
}
