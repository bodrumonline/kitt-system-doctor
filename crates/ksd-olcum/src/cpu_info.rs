//! What the processor consists of and how fast it may run.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use crate::reading::{Reading, Why};

const CPUS: &str = "/sys/devices/system/cpu";

/// Things that stay the same or change only when somebody sets them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CpuInfo {
    /// `(package, core)` of every logical processor, by its number.
    pub cores: Vec<(u32, u32)>,
    pub min_mhz: Option<u32>,
    pub max_mhz: Option<u32>,
    /// What all cores are meant to reach under load without boost.
    pub base_mhz: Option<u32>,
    pub driver: Option<String>,
    pub governor: Option<String>,
    /// What the driver leans to, e.g. `balance_performance`.
    pub preference: Option<String>,
    pub boost: Option<bool>,
    /// Largest cache in KiB, one instance.
    pub cache_kib: Option<u64>,
}

impl CpuInfo {
    pub fn packages(&self) -> usize {
        self.cores.iter().map(|c| c.0).collect::<HashSet<_>>().len()
    }
}

/// What changes from one second to the next.
#[derive(Clone, Debug, Default)]
pub struct CpuState {
    pub info: CpuInfo,
    /// By number of the logical processor.
    pub mhz: Vec<Reading<u32>>,
    /// How often heat held a core back since boot. Only Intel processors
    /// count this.
    pub throttled: Reading<u64>,
}

/// `known` saves reading again what stays the same.
pub fn read(logical: usize, known: Option<CpuInfo>) -> CpuState {
    read_in(Path::new(CPUS), logical, known)
}

fn read_in(root: &Path, logical: usize, known: Option<CpuInfo>) -> CpuState {
    let number = |p: String| {
        let s = fs::read_to_string(root.join(p)).ok()?;
        s.trim().parse::<u64>().ok()
    };
    CpuState {
        info: known.unwrap_or_else(|| info_in(root, logical)),
        mhz: (0..logical)
            .map(|i| {
                match fs::read_to_string(root.join(format!("cpu{i}/cpufreq/scaling_cur_freq"))) {
                    Ok(s) => Reading::from_option(s.trim().parse::<u32>().ok(), "cpufreq")
                        .map(|khz| khz / 1000),
                    Err(e) => Reading::Unmeasured(Why::from(&e)),
                }
            })
            .collect(),
        throttled: Reading::from_option(
            (0..logical)
                .map(|i| number(format!("cpu{i}/thermal_throttle/core_throttle_count")))
                .sum(),
            "thermal_throttle",
        ),
    }
}

fn info_in(root: &Path, logical: usize) -> CpuInfo {
    let text = |p: String| {
        let s = fs::read_to_string(root.join(p)).ok()?;
        Some(s.trim().to_string()).filter(|s| !s.is_empty())
    };
    let number = |p: String| text(p)?.parse::<u64>().ok();
    let mhz = |f: &str| number(format!("cpu0/cpufreq/{f}")).map(|khz| (khz / 1000) as u32);
    let boost = text("cpufreq/boost".into())
        .map(|s| s == "1")
        .or_else(|| text("intel_pstate/no_turbo".into()).map(|s| s == "0"));
    CpuInfo {
        cores: (0..logical)
            .map_while(|i| {
                let id = |f: &str| number(format!("cpu{i}/topology/{f}"));
                Some((id("physical_package_id")? as u32, id("core_id")? as u32))
            })
            .collect(),
        min_mhz: mhz("cpuinfo_min_freq"),
        max_mhz: mhz("cpuinfo_max_freq"),
        base_mhz: mhz("base_frequency").or_else(|| {
            let n = number("cpu0/acpi_cppc/nominal_freq".into())? as u32;
            (n > 0).then_some(n)
        }),
        driver: text("cpu0/cpufreq/scaling_driver".into()),
        governor: text("cpu0/cpufreq/scaling_governor".into()),
        preference: text("cpu0/cpufreq/energy_performance_preference".into()),
        boost,
        cache_kib: (0..5)
            .filter_map(|i| {
                text(format!("cpu0/cache/index{i}/size"))?
                    .strip_suffix('K')?
                    .parse()
                    .ok()
            })
            .max(),
    }
}

#[cfg(test)]
#[path = "cpu_info_tests.rs"]
mod tests;
