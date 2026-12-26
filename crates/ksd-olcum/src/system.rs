use std::collections::HashMap;
use std::sync::OnceLock;

use sysinfo::{MemoryRefreshKind, System};

use super::cpu_temp::Limit;
use super::disks::DiskInfo;
use super::reading::{Reading, Why};
use super::wifi::WifiInfo;

#[derive(Clone, Default)]
pub struct SystemSummary {
    pub host_name: String,
    pub os_name: String,
    pub kernel: String,
    pub uptime_secs: u64,
    pub cpu_total: f32,
    pub per_core: Vec<f32>,
    pub cpu_brand: String,
    pub cpu_freq_mhz: Reading<u64>,
    /// CPU package temperature in °C.
    pub cpu_temp_c: Reading<f32>,
    pub cpu_limit: Option<Limit>,
    pub physical_cores: usize,
    pub logical_cores: usize,
    pub ram_total: u64,
    pub ram_used: u64,
    pub ram_used_pct: f32,
    pub swap_total: u64,
    pub swap_used: u64,
    pub net_rx_bps: f64,
    pub net_tx_bps: f64,
    pub disks: Vec<DiskInfo>,
    pub nets: Vec<NetInfo>,
}

#[derive(Clone, Default)]
pub struct NetInfo {
    pub name: String,
    pub rx_bps: f64,
    pub tx_bps: f64,
    pub rx_total: u64,
    pub tx_total: u64,
    pub mac: String,
    /// `Some` only for wireless interfaces.
    pub wifi: Option<WifiInfo>,
}

/// Current CPU frequency in MHz, read from sysfs.
fn current_cpu_freq() -> Reading<u64> {
    const PATH: &str = "/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq";
    match std::fs::read_to_string(PATH) {
        Ok(s) => {
            Reading::from_option(s.trim().parse::<u64>().ok(), "cpufreq").map(|khz| khz / 1000)
        }
        Err(e) => Reading::Unmeasured(Why::from(&e)),
    }
}

impl SystemSummary {
    /// One look without a running sampler. The loads stay empty: they need two
    /// looks, which the caller takes.
    pub fn look(
        nets: Vec<NetInfo>,
        temp: (Reading<f32>, Option<Limit>),
        wifi: HashMap<String, WifiInfo>,
        disks: Vec<DiskInfo>,
    ) -> Self {
        let mut sys = System::new();
        sys.refresh_cpu_usage();
        sys.refresh_memory_specifics(MemoryRefreshKind::everything());
        Self {
            per_core: Vec::new(),
            ..Self::collect(&sys, nets, temp, wifi, disks)
        }
    }

    pub fn collect(
        sys: &System,
        mut nets: Vec<NetInfo>,
        (cpu_temp_c, cpu_limit): (Reading<f32>, Option<Limit>),
        mut wifi: HashMap<String, WifiInfo>,
        disks: Vec<DiskInfo>,
    ) -> Self {
        let global_cpu = sys.global_cpu_usage();
        let per_core: Vec<f32> = sys.cpus().iter().map(|c| c.cpu_usage()).collect();
        let cpu_brand = sys
            .cpus()
            .first()
            .map(|c| c.brand().to_string())
            .unwrap_or_default();
        let cpu_freq_mhz = current_cpu_freq();
        let logical_cores = sys.cpus().len();
        // Reads and parses all of /proc/cpuinfo, and never changes.
        static PHYSICAL: OnceLock<Option<usize>> = OnceLock::new();
        static OS: OnceLock<String> = OnceLock::new();
        let physical_cores = PHYSICAL
            .get_or_init(|| sys.physical_core_count())
            .unwrap_or(logical_cores);

        let ram_total = sys.total_memory();
        let ram_used = sys.used_memory();
        let ram_pct = if ram_total > 0 {
            (ram_used as f32 / ram_total as f32) * 100.0
        } else {
            0.0
        };

        for n in &mut nets {
            n.wifi = wifi.remove(&n.name);
        }

        Self {
            host_name: System::host_name().unwrap_or_default(),
            os_name: OS
                .get_or_init(|| System::long_os_version().unwrap_or_default())
                .clone(),
            kernel: System::kernel_version().unwrap_or_default(),
            uptime_secs: System::uptime(),
            cpu_total: global_cpu,
            per_core,
            cpu_brand,
            cpu_freq_mhz,
            cpu_temp_c,
            cpu_limit,
            physical_cores,
            logical_cores,
            ram_total,
            ram_used,
            ram_used_pct: ram_pct,
            swap_total: sys.total_swap(),
            swap_used: sys.used_swap(),
            net_rx_bps: nets.iter().map(|n| n.rx_bps).sum(),
            net_tx_bps: nets.iter().map(|n| n.tx_bps).sum(),
            disks,
            nets,
        }
    }
}
