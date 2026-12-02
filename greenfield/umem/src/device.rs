//! Which GPU the code uses when the caller did not name one.
//!
//! VKtory runs on AMD RDNA2+ with RADV (README, "Supported hardware"). That includes integrated
//! APUs: their `deviceType` is `INTEGRATED_GPU`, not `DISCRETE_GPU`, and RADV still offers the
//! sparse binding, capture replay and dma-buf export the title memory needs. Selecting only
//! discrete devices made every umem caller and every native GPU tool fail at startup on a handheld
//! APU with `Setup("no discrete GPU")` even though the driver supports everything asked of it.
//!
//! The driver ID, not the device type, is the capability here: another vendor's discrete GPU is
//! not a supported substitute. Within RADV devices a discrete GPU is preferred on machines that
//! have both, so adding this fallback cannot change the choice on the reference system.

use ash::vk;

use crate::Error;

/// The first RADV GPU, a discrete one before an integrated one.
///
/// An explicit `Config::device_index` still overrides this (tests and multi-device setups).
pub fn choose_device(instance: &ash::Instance) -> Result<vk::PhysicalDevice, Error> {
    let mut found = Vec::new();
    let mut seen = Vec::new();
    // SAFETY: `instance` is valid for the call; the properties structs are only read afterwards.
    for p in unsafe { instance.enumerate_physical_devices() }? {
        // Queried separately: `Properties2` holds a mutable borrow of the chained struct while it is
        // alive, so reading both fields from it in one expression would not compile.
        let driver_id = {
            let mut driver = vk::PhysicalDeviceDriverProperties::default();
            let mut props = vk::PhysicalDeviceProperties2::default().push_next(&mut driver);
            // SAFETY: `p` came from this instance's enumeration; `props` stays alive through the call.
            unsafe { instance.get_physical_device_properties2(p, &mut props) };
            driver.driver_id
        };
        // SAFETY: `p` came from this instance's enumeration.
        let props = unsafe { instance.get_physical_device_properties(p) };
        seen.push(format!(
            "{} ({:?}, {:?})",
            props.device_name_as_c_str().map(|c| c.to_string_lossy().into_owned()).unwrap_or_default(),
            props.device_type,
            driver_id,
        ));
        if driver_id != vk::DriverId::MESA_RADV { continue; }
        let rank = match props.device_type {
            vk::PhysicalDeviceType::DISCRETE_GPU => 0,
            vk::PhysicalDeviceType::INTEGRATED_GPU => 1,
            // RADV on anything else is not a GPU the project has a memory model for.
            _ => continue,
        };
        found.push((rank, p));
    }
    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().next().map(|(_, p)| p).ok_or_else(|| {
        let list = if seen.is_empty() { "none".into() } else { seen.join(", ") };
        Error::Setup(format!("no RADV GPU (found: {list})"))
    })
}
