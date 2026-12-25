use nvml_wrapper::bitmasks::device::ThrottleReasons;
use nvml_wrapper::enum_wrappers::device::{Clock, TemperatureSensor};
use nvml_wrapper::error::NvmlError;

use super::{Form, GpuInfo};
use crate::reading::{Reading, Why};

const SOURCE: &str = "nvml";

pub(super) fn read(dev: &nvml_wrapper::Device, driver: &str) -> GpuInfo {
    let mem = |f: fn(nvml_wrapper::struct_wrappers::device::MemoryInfo) -> u64| {
        reading(dev.memory_info()).map(f)
    };
    GpuInfo {
        vendor: "NVIDIA".into(),
        name: dev.name().unwrap_or_else(|_| "NVIDIA GPU".into()),
        util_pct: reading(dev.utilization_rates()).map(|u| u.gpu as f32),
        mem_used: mem(|m| m.used),
        mem_total: mem(|m| m.total),
        mem_shared: false,
        temp_c: reading(dev.temperature(TemperatureSensor::Gpu)).map(|t| t as f32),
        // The driver names neither a hot spot nor the memory's temperature.
        hotspot_c: Reading::Unmeasured(Why::NotReported),
        mem_temp_c: Reading::Unmeasured(Why::NotReported),
        fan_rpm: Reading::Unmeasured(Why::NotReported),
        fan_pct: reading(dev.fan_speed(0)).map(|v| v as f32),
        power_cap_w: reading(dev.enforced_power_limit()).map(|mw| mw as f32 / 1000.0),
        form: Form::Card,
        link: None,
        power_w: reading(dev.power_usage()).map(|mw| mw as f32 / 1000.0),
        clock_mhz: reading(dev.clock_info(Clock::Graphics)),
        mem_clock_mhz: reading(dev.clock_info(Clock::Memory)),
        thermal_limit: reading(dev.current_throttle_reasons()).map(|r| {
            r.intersects(
                ThrottleReasons::SW_THERMAL_SLOWDOWN | ThrottleReasons::HW_THERMAL_SLOWDOWN,
            )
        }),
        driver: driver.to_string(),
        address: dev
            .pci_info()
            .map_or_else(|_| String::new(), |p| kernel_address(&p.bus_id)),
    }
}

/// Nothing runs on the card, so it could sleep if it were left alone.
pub(super) fn is_idle(dev: &nvml_wrapper::Device, info: &GpuInfo) -> bool {
    info.util_pct.get() == Some(0.0)
        && dev.running_compute_processes().is_ok_and(|p| p.is_empty())
        && dev.running_graphics_processes().is_ok_and(|p| p.is_empty())
}

/// NVML writes the PCI domain with eight digits, the kernel with four.
pub(crate) fn kernel_address(bus_id: &str) -> String {
    let id = bus_id.to_lowercase();
    id.get(id.len().saturating_sub("0000:01:00.0".len())..)
        .unwrap_or("")
        .to_string()
}

fn reading<T>(r: Result<T, NvmlError>) -> Reading<T> {
    match r {
        Ok(v) => Reading::new(v, SOURCE),
        Err(NvmlError::NotSupported) => Reading::Unmeasured(Why::NotReported),
        Err(NvmlError::NoPermission) => Reading::Unmeasured(Why::PermissionDenied),
        Err(_) => Reading::Unmeasured(Why::ReadFailed),
    }
}
