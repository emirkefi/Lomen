//! Bounded in-memory circular buffers for 5-minute telemetry history (`telemetry.get_history`)
//! and recent daemon logs (`logs.recent`).

use std::collections::VecDeque;
use std::sync::Mutex;

use chrono::{Duration, Utc};
use lomen_protocol::{DaemonLogEntry, TelemetryFrame};

/// Default 5-minute capacity at 1 Hz sampling (300 frames).
pub const DEFAULT_TELEMETRY_CAPACITY: usize = 300;

pub struct TelemetryRingBuffer {
    capacity: usize,
    frames: Mutex<VecDeque<TelemetryFrame>>,
}

impl Default for TelemetryRingBuffer {
    fn default() -> Self {
        Self::new(DEFAULT_TELEMETRY_CAPACITY)
    }
}

impl TelemetryRingBuffer {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            frames: Mutex::new(VecDeque::with_capacity(capacity.max(1))),
        }
    }

    pub fn push(&self, frame: TelemetryFrame) {
        let mut guard = self.frames.lock().unwrap();
        if guard.len() >= self.capacity {
            guard.pop_front();
        }
        guard.push_back(frame);
    }

    pub fn latest(&self) -> Option<TelemetryFrame> {
        self.frames.lock().unwrap().back().cloned()
    }

    /// Return buffered frames, optionally filtered to the last `seconds` seconds.
    pub fn history(&self, seconds: Option<u64>) -> Vec<TelemetryFrame> {
        let guard = self.frames.lock().unwrap();
        match seconds {
            Some(secs) => {
                let cutoff = Utc::now() - Duration::seconds(secs as i64);
                guard.iter().filter(|f| f.timestamp >= cutoff).cloned().collect()
            }
            None => guard.iter().cloned().collect(),
        }
    }

    pub fn len(&self) -> usize {
        self.frames.lock().unwrap().len()
    }

    pub fn is_empty(&self) -> bool {
        self.frames.lock().unwrap().is_empty()
    }
}

/// Bounded in-memory log ring exposed to `logs.recent`.
pub struct LogRing {
    capacity: usize,
    entries: Mutex<VecDeque<DaemonLogEntry>>,
}

impl LogRing {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            entries: Mutex::new(VecDeque::with_capacity(capacity.max(1))),
        }
    }

    pub fn push(&self, level: &str, target: &str, message: impl Into<String>) {
        let mut guard = self.entries.lock().unwrap();
        if guard.len() >= self.capacity {
            guard.pop_front();
        }
        guard.push_back(DaemonLogEntry {
            timestamp: Utc::now(),
            level: level.to_string(),
            target: target.to_string(),
            message: message.into(),
        });
    }

    pub fn recent(&self, limit: usize) -> Vec<DaemonLogEntry> {
        let guard = self.entries.lock().unwrap();
        let take = limit.min(guard.len());
        guard
            .iter()
            .rev()
            .take(take)
            .cloned()
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lomen_protocol::{FanMode, PerformanceProfile, WatchdogState};

    fn dummy_frame(temp: f32) -> TelemetryFrame {
        TelemetryFrame {
            timestamp: Utc::now(),
            cpu_temp_c: temp,
            cpu_load_pct: 10.0,
            cpu_power_w: 15.0,
            cpu_freq_mhz: 2400,
            gpu_temp_c: 40.0,
            gpu_load_pct: 5.0,
            gpu_power_w: 10.0,
            gpu_clock_mhz: 1200,
            gpu_vram_used_mb: 512,
            gpu_vram_total_mb: 8192,
            fan_cpu_rpm: 2000,
            fan_gpu_rpm: 2000,
            fan_cpu_duty_pct: 30,
            fan_gpu_duty_pct: 30,
            system_power_w: 35.0,
            battery_pct: 90,
            ac_connected: true,
            profile: PerformanceProfile::Balanced,
            fan_mode: FanMode::Auto,
            bottlenecks: vec![],
            watchdog: WatchdogState::Healthy,
        }
    }

    #[test]
    fn ring_buffer_evicts_oldest() {
        let buf = TelemetryRingBuffer::new(3);
        buf.push(dummy_frame(50.0));
        buf.push(dummy_frame(55.0));
        buf.push(dummy_frame(60.0));
        buf.push(dummy_frame(65.0));
        assert_eq!(buf.len(), 3);
        let hist = buf.history(None);
        assert_eq!(hist[0].cpu_temp_c, 55.0);
        assert_eq!(hist[2].cpu_temp_c, 65.0);
    }
}
