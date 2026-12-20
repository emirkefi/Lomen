//! Windows hardware adapter stubs (LibreHardwareMonitorLib + WMI vendor adapters).

pub mod asus_rog;
pub mod generic_lhm;
pub mod hp_omen;
pub mod lenovo_legion;

use std::sync::Arc;

use crate::core::registry::AdapterRegistry;

#[allow(dead_code)]
pub fn register_adapters(registry: &mut AdapterRegistry) {
    registry.register(Arc::new(generic_lhm::GenericLhmAdapter::new()));
    registry.register(Arc::new(hp_omen::HpOmenWindowsAdapter::new()));
    registry.register(Arc::new(asus_rog::AsusRogWindowsAdapter::new()));
    registry.register(Arc::new(lenovo_legion::LenovoLegionWindowsAdapter::new()));
}
