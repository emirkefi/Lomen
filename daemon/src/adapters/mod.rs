//! Hardware adapters for Lomen (`--mock`, Linux, and Windows).

pub mod mock;
#[cfg(target_os = "linux")]
pub mod linux;
pub mod windows;

use std::sync::Arc;

use crate::core::registry::AdapterRegistry;

/// Build and populate the `AdapterRegistry` for either `--mock` mode or the host OS.
pub fn build_registry(mock: bool) -> AdapterRegistry {
    let mut registry = AdapterRegistry::new(mock);

    if mock {
        registry.register(Arc::new(mock::MockAdapter::new()));
        return registry;
    }

    #[cfg(target_os = "linux")]
    linux::register_adapters(&mut registry);

    #[cfg(target_os = "windows")]
    windows::register_adapters(&mut registry);

    registry
}
