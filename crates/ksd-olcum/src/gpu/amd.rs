use std::path::Path;
use std::time::Instant;

use super::rest::{Rest, autosuspend};
use super::{Depth, Form, GpuInfo, hwmon_dir, is_asleep, pci_address, read_num, slot};
use crate::reading::{Reading, Why};

pub(super) fn read(device: &Path, name: &str, rest: &mut Rest, depth: Depth) -> GpuInfo {
    let base = GpuInfo {
        vendor: "AMD".into(),
        name: name.to_string(),
        address: pci_address(device),
        form: form(device),
        ..Default::default()
    };
    if is_asleep(device) {
        rest.reset();
        return base.all_unmeasured(Why::Asleep);
    }
    let mem_used = read_num(&device.join("mem_info_vram_used"), "mem_info_vram_used");
    let mem_total = read_num(&device.join("mem_info_vram_total"), "mem_info_vram_total");
    let can_sleep = autosuspend(device);
    let now = Instant::now();
    if can_sleep.is_some() && rest.is_resting(now) {
        // Memory counters do not touch the card's sleep timer.
        return GpuInfo {
            mem_used,
            mem_total,
            ..base.all_unmeasured(Why::Resting)
        };
    }
    let deep = depth >= Depth::Sensors;
    let hwmon = deep.then(|| hwmon_dir(device)).flatten();
    let sensor = |file: &str| match &hwmon {
        _ if !deep => Reading::Unmeasured(Why::NoBaseline),
        Some(d) => read_num(&d.join(file), "hwmon"),
        None => Reading::Unmeasured(Why::NotReported),
    };
    // `power1_input` is not a fallback: on integrated GPUs it is the power of
    // the whole processor package, and some kernels give it in a wrong unit.
    let power = sensor("power1_average");
    let util_pct = read_num(&device.join("gpu_busy_percent"), "gpu_busy_percent").map(|v| v as f32);
    rest.after_read(now, util_pct.get().is_none_or(|v| v == 0.0), can_sleep);
    GpuInfo {
        util_pct,
        mem_used,
        mem_total,
        temp_c: sensor("temp1_input").map(|v| v as f32 / 1e3),
        hotspot_c: sensor("temp2_input").map(|v| v as f32 / 1e3),
        mem_temp_c: sensor("temp3_input").map(|v| v as f32 / 1e3),
        fan_rpm: sensor("fan1_input").map(|v| v as u32),
        fan_pct: sensor("pwm1").map(|v| v as f32 / 255.0 * 100.0),
        power_w: power.map(|v| (v as f64 / 1e6) as f32),
        power_cap_w: sensor("power1_cap").map(|v| (v as f64 / 1e6) as f32),
        link: deep.then(|| slot(device, base.integrated())).flatten(),
        clock_mhz: sensor("freq1_input").map(|v| (v / 1_000_000) as u32),
        mem_clock_mhz: sensor("freq2_input").map(|v| (v / 1_000_000) as u32),
        thermal_limit: if depth >= Depth::Limits {
            thermal_limit(&std::fs::read(device.join("gpu_metrics")).unwrap_or_default())
        } else {
            Reading::Unmeasured(Why::NoBaseline)
        },
        ..base
    }
}

pub(super) fn form(device: &Path) -> Form {
    // Only cards have memory chips of their own, with a maker.
    let own_memory = ["mem_info_vram_vendor", "board_info"];
    if own_memory.iter().any(|f| device.join(f).exists()) {
        Form::Card
    } else if device.join("mem_info_vram_total").exists() {
        Form::Integrated
    } else {
        // The older `radeon` driver names no memory at all.
        Form::Unknown
    }
}

/// Version 1.3 of the driver's metrics table (RX 6000 and 7000) has a bit set
/// of active limits in a form common to all chips; bits 32 to 47 are heat.
fn thermal_limit(table: &[u8]) -> Reading<bool> {
    const LIMITS_AT: usize = 112;
    const HEAT: u64 = 0xffff << 32;
    let limits = match table {
        [_, _, 1, 3, ..] => table.get(LIMITS_AT..LIMITS_AT + 8),
        _ => None,
    };
    let limits = limits
        .and_then(|b| b.try_into().ok())
        .map(u64::from_le_bytes);
    // All ones: the firmware does not fill in the field.
    let limits = limits.filter(|l| *l != u64::MAX);
    Reading::from_option(limits.map(|l| l & HEAT != 0), "gpu_metrics")
}

#[cfg(test)]
#[path = "amd_tests.rs"]
mod tests;
