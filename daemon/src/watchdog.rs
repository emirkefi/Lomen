use omend_ipc::{TelemetryFrame, WatchdogState};

/// Mandatory thermal & fan-stall safety watchdog.
///
/// Triggers a safety override (forcing max/BIOS-auto fan cooling) when:
/// 1. CPU or GPU temperature stays >= 92°C for `overtemp_threshold_ticks` consecutive polls.
/// 2. Either fan reads 0 RPM while the corresponding sensor is under thermal load (>= 65°C).
pub struct SafetyWatchdog {
    overtemp_ticks: u32,
    stall_ticks: u32,
    overtemp_threshold_ticks: u32,
    stall_threshold_ticks: u32,
    recovery_temp_c: f32,
    state: WatchdogState,
}

impl Default for SafetyWatchdog {
    fn default() -> Self {
        Self {
            overtemp_ticks: 0,
            stall_ticks: 0,
            // At 500ms polling, 6 ticks = 3 seconds sustained >= 92°C
            overtemp_threshold_ticks: 6,
            // 4 ticks = 2 seconds stalled fan under load
            stall_threshold_ticks: 4,
            recovery_temp_c: 82.0,
            state: WatchdogState::Healthy,
        }
    }
}

impl SafetyWatchdog {
    /// Evaluate a telemetry frame. Returns `(new_state, state_changed)`.
    pub fn evaluate(&mut self, frame: &TelemetryFrame) -> (WatchdogState, bool) {
        let overtemp = frame.cpu_temp_c >= 92.0 || frame.gpu_temp_c >= 92.0;
        let cpu_stalled = frame.fan_cpu_rpm == 0 && frame.cpu_temp_c >= 65.0;
        let gpu_stalled = frame.fan_gpu_rpm == 0 && frame.gpu_temp_c >= 65.0;

        if overtemp {
            self.overtemp_ticks = self.overtemp_ticks.saturating_add(1);
        } else {
            self.overtemp_ticks = 0;
        }

        if cpu_stalled || gpu_stalled {
            self.stall_ticks = self.stall_ticks.saturating_add(1);
        } else {
            self.stall_ticks = 0;
        }

        let prev = self.state.clone();

        if self.overtemp_ticks >= self.overtemp_threshold_ticks {
            let reason = format!(
                "Sustained high temperature (CPU {:.1}°C / GPU {:.1}°C >= 92°C) — forcing safety cooling",
                frame.cpu_temp_c, frame.gpu_temp_c
            );
            self.state = WatchdogState::SafetyOverride { reason };
        } else if self.stall_ticks >= self.stall_threshold_ticks {
            let reason = format!(
                "Fan stall detected under load (CPU {} RPM @ {:.1}°C, GPU {} RPM @ {:.1}°C) — reverting to BIOS/max",
                frame.fan_cpu_rpm, frame.cpu_temp_c, frame.fan_gpu_rpm, frame.gpu_temp_c
            );
            self.state = WatchdogState::SafetyOverride { reason };
        } else if matches!(self.state, WatchdogState::SafetyOverride { .. })
            && frame.cpu_temp_c <= self.recovery_temp_c
            && frame.gpu_temp_c <= self.recovery_temp_c
            && !cpu_stalled
            && !gpu_stalled
        {
            self.state = WatchdogState::Healthy;
        }

        let changed = prev != self.state;
        (self.state.clone(), changed)
    }

    pub fn state(&self) -> WatchdogState {
        self.state.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use omend_ipc::{FanMode, PerformanceProfile};

    fn sample_frame(cpu_t: f32, gpu_t: f32, cpu_rpm: u32, gpu_rpm: u32) -> TelemetryFrame {
        TelemetryFrame {
            timestamp: Utc::now(),
            cpu_temp_c: cpu_t,
            cpu_load_pct: 50.0,
            cpu_power_w: 45.0,
            cpu_freq_mhz: 4200,
            gpu_temp_c: gpu_t,
            gpu_load_pct: 50.0,
            gpu_power_w: 80.0,
            gpu_clock_mhz: 1800,
            gpu_vram_used_mb: 4096,
            gpu_vram_total_mb: 8192,
            fan_cpu_rpm: cpu_rpm,
            fan_gpu_rpm: gpu_rpm,
            fan_cpu_duty_pct: 60,
            fan_gpu_duty_pct: 60,
            system_power_w: 140.0,
            battery_pct: 95,
            ac_connected: true,
            profile: PerformanceProfile::Performance,
            fan_mode: FanMode::Curve,
            watchdog: WatchdogState::Healthy,
        }
    }

    #[test]
    fn triggers_and_recovers_on_sustained_overtemp() {
        let mut wd = SafetyWatchdog::default();
        for _ in 0..5 {
            let (st, _) = wd.evaluate(&sample_frame(93.5, 70.0, 4200, 4000));
            assert_eq!(st, WatchdogState::Healthy);
        }
        let (st, changed) = wd.evaluate(&sample_frame(94.0, 70.0, 4200, 4000));
        assert!(changed);
        assert!(matches!(st, WatchdogState::SafetyOverride { .. }));

        // Should stay overridden at 86°C until cooled below 82°C
        let (st, _) = wd.evaluate(&sample_frame(86.0, 70.0, 5600, 5400));
        assert!(matches!(st, WatchdogState::SafetyOverride { .. }));

        // Recovers below 82°C
        let (st, changed) = wd.evaluate(&sample_frame(80.0, 68.0, 4200, 4000));
        assert!(changed);
        assert_eq!(st, WatchdogState::Healthy);
    }

    #[test]
    fn triggers_on_fan_stall_under_load() {
        let mut wd = SafetyWatchdog::default();
        for _ in 0..3 {
            let (st, _) = wd.evaluate(&sample_frame(72.0, 55.0, 0, 3200));
            assert_eq!(st, WatchdogState::Healthy);
        }
        let (st, changed) = wd.evaluate(&sample_frame(73.0, 55.0, 0, 3200));
        assert!(changed);
        assert!(matches!(st, WatchdogState::SafetyOverride { .. }));
    }
}
