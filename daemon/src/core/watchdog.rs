//! Safety Watchdog:
//! - 92°C thermal guard (hysteresis recovery at 84°C)
//! - Fan stall detection (duty >= 40% with 0 RPM for consecutive ticks)
//! - Graceful shutdown revert to BIOS/Auto fan control

use std::sync::Mutex;

use lomen_protocol::{BottleneckFlag, TelemetryFrame, WatchdogState};
use tracing::{error, info, warn};

use crate::core::registry::AdapterRegistry;

pub const CRITICAL_TEMP_C: f32 = 92.0;
pub const RECOVERY_TEMP_C: f32 = 84.0;
pub const FAN_STALL_DUTY_THRESHOLD_PCT: u8 = 40;
pub const FAN_STALL_TICKS_TRIGGER: u32 = 3;

struct WatchdogInner {
    state: WatchdogState,
    fan_stall_ticks: u32,
}

pub struct SafetyWatchdog {
    inner: Mutex<WatchdogInner>,
}

impl Default for SafetyWatchdog {
    fn default() -> Self {
        Self::new()
    }
}

impl SafetyWatchdog {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(WatchdogInner {
                state: WatchdogState::Healthy,
                fan_stall_ticks: 0,
            }),
        }
    }

    pub fn state(&self) -> WatchdogState {
        self.inner.lock().unwrap().state.clone()
    }

    pub fn is_locked(&self) -> bool {
        matches!(self.inner.lock().unwrap().state, WatchdogState::SafetyOverride { .. })
    }

    /// Evaluate a telemetry frame against thermal and fan-stall safety rules.
    /// Returns `Some(reason)` if a new safety override was triggered on this tick.
    pub fn evaluate(&self, frame: &mut TelemetryFrame, registry: &AdapterRegistry) -> Option<String> {
        let mut guard = self.inner.lock().unwrap();
        let max_temp = frame.cpu_temp_c.max(frame.gpu_temp_c);

        let cpu_stalled = frame.fan_cpu_duty_pct >= FAN_STALL_DUTY_THRESHOLD_PCT
            && frame.fan_cpu_rpm == 0;
        let gpu_stalled = frame.fan_gpu_duty_pct >= FAN_STALL_DUTY_THRESHOLD_PCT
            && frame.fan_gpu_rpm == 0;

        if cpu_stalled || gpu_stalled {
            guard.fan_stall_ticks += 1;
        } else {
            guard.fan_stall_ticks = 0;
        }

        let mut newly_triggered: Option<String> = None;

        if max_temp >= CRITICAL_TEMP_C {
            let reason = format!(
                "Critical temperature {:.1}°C >= {:.0}°C; reverted fans to BIOS/Auto",
                max_temp, CRITICAL_TEMP_C
            );
            if !matches!(guard.state, WatchdogState::SafetyOverride { .. }) {
                error!(cpu_temp = frame.cpu_temp_c, gpu_temp = frame.gpu_temp_c, "{reason}");
                let _ = registry.revert_fans_auto();
                newly_triggered = Some(reason.clone());
            }
            guard.state = WatchdogState::SafetyOverride { reason };
            if !frame.bottlenecks.contains(&BottleneckFlag::ThermalThrottle) {
                frame.bottlenecks.push(BottleneckFlag::ThermalThrottle);
            }
        } else if guard.fan_stall_ticks >= FAN_STALL_TICKS_TRIGGER {
            let reason = "Fan stall detected (0 RPM at >=40% duty); reverted fans to BIOS/Auto"
                .to_string();
            if !matches!(guard.state, WatchdogState::SafetyOverride { .. }) {
                error!("{reason}");
                let _ = registry.revert_fans_auto();
                newly_triggered = Some(reason.clone());
            }
            guard.state = WatchdogState::SafetyOverride { reason };
            if !frame.bottlenecks.contains(&BottleneckFlag::FanStall) {
                frame.bottlenecks.push(BottleneckFlag::FanStall);
            }
        } else if matches!(guard.state, WatchdogState::SafetyOverride { .. })
            && max_temp <= RECOVERY_TEMP_C
            && guard.fan_stall_ticks == 0
        {
            info!(
                cpu_temp = frame.cpu_temp_c,
                gpu_temp = frame.gpu_temp_c,
                "Watchdog recovered to Healthy"
            );
            guard.state = WatchdogState::Healthy;
        }

        frame.watchdog = guard.state.clone();
        newly_triggered
    }

    /// Graceful shutdown hook: always revert fans to BIOS/Auto.
    pub fn shutdown_revert(&self, registry: &AdapterRegistry) {
        if let Err(err) = registry.revert_fans_auto() {
            warn!(error = %err, "Failed to revert fans to Auto on shutdown");
        } else {
            info!("Reverted fans to BIOS/Auto on shutdown");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use lomen_protocol::{FanMode, PerformanceProfile};

    fn sample_frame(cpu_temp_c: f32, fan_cpu_duty_pct: u8, fan_cpu_rpm: u32) -> TelemetryFrame {
        TelemetryFrame {
            timestamp: Utc::now(),
            cpu_temp_c,
            cpu_load_pct: 50.0,
            cpu_power_w: 35.0,
            cpu_freq_mhz: 3500,
            gpu_temp_c: 55.0,
            gpu_load_pct: 40.0,
            gpu_power_w: 45.0,
            gpu_clock_mhz: 1500,
            gpu_vram_used_mb: 2048,
            gpu_vram_total_mb: 8192,
            fan_cpu_rpm,
            fan_gpu_rpm: 2400,
            fan_cpu_duty_pct,
            fan_gpu_duty_pct: 50,
            system_power_w: 90.0,
            battery_pct: 80,
            ac_connected: true,
            profile: PerformanceProfile::Balanced,
            fan_mode: FanMode::Auto,
            bottlenecks: vec![],
            watchdog: WatchdogState::Healthy,
        }
    }

    #[test]
    fn thermal_guard_triggers_at_92c_and_recovers_at_84c() {
        let wd = SafetyWatchdog::new();
        let reg = AdapterRegistry::new(true);

        let mut hot = sample_frame(92.5, 80, 4200);
        let alert = wd.evaluate(&mut hot, &reg);
        assert!(alert.is_some());
        assert!(wd.is_locked());
        assert!(hot.bottlenecks.contains(&BottleneckFlag::ThermalThrottle));

        // Still locked at 86°C (hysteresis)
        let mut warm = sample_frame(86.0, 80, 4200);
        assert!(wd.evaluate(&mut warm, &reg).is_none());
        assert!(wd.is_locked());

        // Recovers at 83°C
        let mut cool = sample_frame(83.0, 60, 3200);
        assert!(wd.evaluate(&mut cool, &reg).is_none());
        assert!(!wd.is_locked());
        assert_eq!(cool.watchdog, WatchdogState::Healthy);
    }

    #[test]
    fn fan_stall_triggers_after_consecutive_ticks() {
        let wd = SafetyWatchdog::new();
        let reg = AdapterRegistry::new(true);

        for _ in 0..(FAN_STALL_TICKS_TRIGGER - 1) {
            let mut f = sample_frame(65.0, 50, 0);
            assert!(wd.evaluate(&mut f, &reg).is_none());
        }
        let mut f = sample_frame(65.0, 50, 0);
        assert!(wd.evaluate(&mut f, &reg).is_some());
        assert!(wd.is_locked());
        assert!(f.bottlenecks.contains(&BottleneckFlag::FanStall));
    }
}
