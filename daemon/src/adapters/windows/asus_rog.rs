//! ASUS ROG / TUF Windows ACPI/WMI (`AsusAtkWmi_WMNB`) vendor adapter stub.

use lomen_protocol::CapabilityManifest;

use crate::core::hal::{AdapterLayer, HardwareAdapter};

pub struct AsusRogWindowsAdapter;

impl AsusRogWindowsAdapter {
    pub fn new() -> Self {
        Self
    }
}

impl Default for AsusRogWindowsAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl HardwareAdapter for AsusRogWindowsAdapter {
    fn name(&self) -> &'static str {
        "windows-asus-rog"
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
