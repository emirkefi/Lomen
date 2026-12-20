//! Linux hardware adapters: generic OS (`hwmon`, RAPL, PPD) + vendor adapters.

pub mod asus_rog;
pub mod generic_hwmon;
pub mod hp_omen;
pub mod lenovo_legion;

use std::sync::Arc;

use crate::core::registry::AdapterRegistry;

pub fn register_adapters(registry: &mut AdapterRegistry) {
    registry.register(Arc::new(generic_hwmon::GenericHwmonAdapter::probe_new()));
    registry.register(Arc::new(hp_omen::HpOmenAdapter::probe_new()));
    registry.register(Arc::new(asus_rog::AsusRogAdapter::new()));
    registry.register(Arc::new(lenovo_legion::LenovoLegionAdapter::new()));
}
