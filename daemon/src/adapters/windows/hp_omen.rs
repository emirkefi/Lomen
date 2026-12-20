//! HP OMEN Windows WMI (`root\wmi` / `hpqBIntM`) vendor adapter stub.

use lomen_protocol::CapabilityManifest;

use crate::core::hal::{AdapterLayer, HardwareAdapter};

pub struct HpOmenWindowsAdapter;

impl HpOmenWindowsAdapter {
    pub fn new() -> Self {
        Self
    }
}

impl Default for HpOmenWindowsAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl HardwareAdapter for HpOmenWindowsAdapter {
    fn name(&self) -> &'static str {
        "windows-hp-omen"
    }

    fn layer(&self) -> AdapterLayer {
        AdapterLayer::Vendor
    }

    fn probe(&self) -> bool {
        false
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
