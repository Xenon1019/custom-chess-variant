use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;

use crate::types::Color;

/// Optional monotonic millisecond clock callback (used on `wasm32` or deterministic tests).
pub type ClockFn = fn() -> u64;

#[derive(Clone, Debug, Default)]
pub struct SearchLimits {
    pub max_depth: Option<u32>,
    pub max_nodes: Option<u64>,
    pub movetime_ms: Option<u64>,
    pub wtime_ms: Option<u64>,
    pub btime_ms: Option<u64>,
    pub winc_ms: Option<u64>,
    pub binc_ms: Option<u64>,
    pub movestogo: Option<u32>,
    pub infinite: bool,
    pub clock_ms: Option<ClockFn>,
}

enum StartClock {
    #[cfg(not(target_arch = "wasm32"))]
    Native(Instant),
    Callback {
        now_ms: ClockFn,
        start_ms: u64,
    },
    #[cfg(target_arch = "wasm32")]
    None,
}

impl StartClock {
    #[inline]
    fn start(clock_ms: Option<ClockFn>) -> Self {
        if let Some(now_ms) = clock_ms {
            Self::Callback {
                now_ms,
                start_ms: now_ms(),
            }
        } else {
            #[cfg(not(target_arch = "wasm32"))]
            {
                Self::Native(Instant::now())
            }
            #[cfg(target_arch = "wasm32")]
            {
                Self::None
            }
        }
    }

    #[inline]
    fn elapsed(&self) -> Duration {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Native(inst) => inst.elapsed(),
            Self::Callback { now_ms, start_ms } => {
                Duration::from_millis(now_ms().saturating_sub(*start_ms))
            }
            #[cfg(target_arch = "wasm32")]
            Self::None => Duration::ZERO,
        }
    }
}

pub struct TimeManager {
    start: StartClock,
    soft_limit: Option<Duration>,
    hard_limit: Option<Duration>,
    max_nodes: Option<u64>,
    stop_flag: Arc<AtomicBool>,
}

impl TimeManager {
    pub fn new(limits: &SearchLimits, side: Color, stop_flag: Arc<AtomicBool>) -> Self {
        let (soft_limit, hard_limit) = if limits.infinite {
            (None, None)
        } else if let Some(mt) = limits.movetime_ms {
            let hard = Duration::from_millis(mt.saturating_sub(10).max(1));
            (None, Some(hard))
        } else {
            let (time_opt, inc_opt) = match side {
                Color::White => (limits.wtime_ms, limits.winc_ms),
                Color::Black => (limits.btime_ms, limits.binc_ms),
            };
            if let Some(remaining) = time_opt {
                let inc = inc_opt.unwrap_or(0);
                let overhead = 25u64;
                let usable = remaining.saturating_sub(overhead);
                let moves_left = limits.movestogo.unwrap_or(30).max(1) as u64;
                let inc_bonus = (inc / 4)
                    .saturating_mul(3)
                    .saturating_add(((inc % 4) * 3) / 4);
                let base = (usable / moves_left).saturating_add(inc_bonus);
                let max_hard = (usable / 2).max(1);
                let hard_ms = base.saturating_mul(3).min(max_hard).max(1);
                let soft_ms = base.min(hard_ms).max(1);
                (
                    Some(Duration::from_millis(soft_ms)),
                    Some(Duration::from_millis(hard_ms)),
                )
            } else {
                (None, None)
            }
        };

        Self {
            start: StartClock::start(limits.clock_ms),
            soft_limit,
            hard_limit,
            max_nodes: limits.max_nodes,
            stop_flag,
        }
    }

    #[inline]
    pub fn elapsed_ms(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }

    #[inline]
    pub fn should_stop_before_next_depth(&self, nodes: u64) -> bool {
        if self.stop_flag.load(Ordering::Relaxed) {
            return true;
        }
        if let Some(max_nodes) = self.max_nodes {
            if nodes >= max_nodes {
                return true;
            }
        }
        let elapsed = self.start.elapsed();
        if let Some(hard) = self.hard_limit {
            if elapsed >= hard {
                return true;
            }
        }
        if let Some(soft) = self.soft_limit {
            if elapsed >= soft {
                return true;
            }
        }
        false
    }

    #[inline]
    pub fn should_abort(&self, nodes: u64) -> bool {
        if self.stop_flag.load(Ordering::Relaxed) {
            return true;
        }
        if let Some(max_nodes) = self.max_nodes {
            if nodes >= max_nodes {
                return true;
            }
        }
        if let Some(hard) = self.hard_limit {
            if self.start.elapsed() >= hard {
                return true;
            }
        }
        false
    }
}
