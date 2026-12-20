//! Windows generic OS adapter stub backed by LibreHardwareMonitorLib (WMI / Ring0).

use lomen_protocol::CapabilityManifest;

use crate::core::hal::{AdapterLayer, HardwareAdapter};

pub struct GenericLhmAdapter;

impl GenericLhmAdapter {
    pub fn new() -> Self {
        Self
    }
}

impl Default for GenericLhmAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl HardwareAdapter for GenericLhmAdapter {
    fn name(&self) -> &'static str {
        "windows-generic-lhm"
    }

    fn layer(&self) -> AdapterLayer {
        AdapterLayer::GenericOs
    }

    fn probe(&self) -> bool {
        cfg!(target_os = "windows")
    }

    fn capabilities(&self) -> CapabilityManifest {
        CapabilityManifest {
            mock_mode: false,
            os: "windows".into(),
            active_adapters: vec![self.name().into()],
            supported_profiles: Vec::new(),
            fan_rpm_read: false,
            fan_manual_control: false,
            fan_curve_control: false,
            cpu_tdp_control: false,
            cpu_tdp_min_w: 0,
            cpu_tdp_max_w: 0,
            gpu_telemetry: false,
            gpu_mux_modes: Vec::new(),
            battery_charge_limit: false,
            rgb_zones: 0,
            rgb_effects: Vec::new(),
            game_profiles: true,
        }
    }
}
