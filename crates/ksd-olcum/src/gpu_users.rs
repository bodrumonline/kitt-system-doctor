//! Who uses which graphics card: load and memory by process and card.
//!
//! AMD and Intel cards report both through `/proc/PID/fdinfo`, which only
//! shows processes of the same user; NVIDIA's driver answers through NVML.

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use nvml_wrapper::Nvml;
use nvml_wrapper::enums::device::UsedGpuMemory;

use crate::drm_clients::{DrmClients, Engine, engines};
use crate::gpu::kernel_address;
use crate::gpu_attribution::parse_memory;
use crate::reading::{Reading, Why};

#[derive(Clone, Debug)]
pub struct GpuUse {
    pub pid: u32,
    /// PCI address of the card.
    pub address: String,
    /// Load of the engine the process keeps busiest, 0..100.
    pub load_pct: Reading<f32>,
    pub memory: Reading<u64>,
}

type Key = (u32, String);

#[derive(Default)]
pub struct GpuUsers {
    clients: DrmClients,
    /// Work by engine since the process opened the card.
    busy: HashMap<Key, HashMap<String, Engine>>,
    at: Option<Instant>,
    nvml_seen: u64,
}

impl GpuUsers {
    pub fn sample(&mut self, pids: &[u32], nvml: Option<&Nvml>) -> Vec<GpuUse> {
        let now = Instant::now();
        let secs = self.at.map(|t| now.duration_since(t).as_secs_f64());
        self.at = Some(now);
        let texts = self.clients.read(pids);
        let (busy, memory) = collect(&texts);
        let mut out: Vec<GpuUse> = busy
            .iter()
            .map(|(key, engines)| GpuUse {
                pid: key.0,
                address: key.1.clone(),
                load_pct: load(self.busy.get(key), engines, secs),
                memory: Reading::from_option(memory.get(key).copied(), "DRM fdinfo"),
            })
            .collect();
        self.busy = busy;
        if let Some(nvml) = nvml {
            out.extend(self.nvidia(nvml));
        }
        out.sort_by(|a, b| {
            let key = |u: &GpuUse| {
                (
                    u.load_pct.get().unwrap_or(0.0) as f64,
                    u.memory.get().unwrap_or(0) as f64,
                )
            };
            key(b)
                .partial_cmp(&key(a))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        out
    }

    fn nvidia(&mut self, nvml: &Nvml) -> Vec<GpuUse> {
        let mut out: HashMap<Key, GpuUse> = HashMap::new();
        let mut seen = self.nvml_seen;
        for i in 0..nvml.device_count().unwrap_or(0) {
            let Ok(dev) = nvml.device_by_index(i) else {
                continue;
            };
            let address = dev
                .pci_info()
                .map_or_else(|_| String::new(), |p| kernel_address(&p.bus_id));
            let running = [
                dev.running_graphics_processes(),
                dev.running_compute_processes(),
            ];
            for p in running.into_iter().flatten().flatten() {
                let memory = match p.used_gpu_memory {
                    UsedGpuMemory::Used(b) => Reading::new(b, "nvml"),
                    UsedGpuMemory::Unavailable => Reading::Unmeasured(Why::NotReported),
                };
                out.insert(
                    (p.pid, address.clone()),
                    GpuUse {
                        pid: p.pid,
                        address: address.clone(),
                        // No sample of a listed process means it did nothing.
                        load_pct: Reading::new(0.0, "nvml"),
                        memory,
                    },
                );
            }
            for s in dev
                .process_utilization_stats(self.nvml_seen)
                .into_iter()
                .flatten()
            {
                seen = seen.max(s.timestamp);
                if let Some(u) = out.get_mut(&(s.pid, address.clone())) {
                    u.load_pct = Reading::new(s.sm_util as f32, "nvml");
                }
            }
        }
        self.nvml_seen = seen;
        out.into_values().collect()
    }
}

fn load(
    before: Option<&HashMap<String, Engine>>,
    now: &HashMap<String, Engine>,
    secs: Option<f64>,
) -> Reading<f32> {
    let (Some(before), Some(secs)) = (before, secs.filter(|s| *s > 0.0)) else {
        return Reading::Unmeasured(Why::NoBaseline);
    };
    let most = now
        .iter()
        .filter_map(|(name, e)| e.share(before.get(name).copied().unwrap_or_default(), secs))
        .reduce(f64::max);
    // A driver without engine counters says nothing about the load.
    Reading::from_option(most.map(|s| (s * 100.0).min(100.0) as f32), "DRM fdinfo")
}

type Busy = HashMap<Key, HashMap<String, Engine>>;

fn collect(texts: &[(u32, String)]) -> (Busy, HashMap<Key, u64>) {
    let mut seen = HashSet::new();
    let mut busy: Busy = HashMap::new();
    let mut memory: HashMap<Key, u64> = HashMap::new();
    for (pid, text) in texts {
        let get = |key: &str| {
            text.lines()
                .find_map(|l| l.strip_prefix(key)?.strip_prefix(':'))
                .map(str::trim)
        };
        let (Some(client), Some(address)) = (get("drm-client-id"), get("drm-pdev")) else {
            continue;
        };
        // Several descriptors, also of children, can show the same client.
        if !seen.insert((address.to_string(), client.to_string())) {
            continue;
        }
        let key = (*pid, address.to_string());
        let sums = busy.entry(key.clone()).or_default();
        for (name, e) in engines(text) {
            sums.entry(name).or_default().add(e);
        }
        if let Some((_, _, bytes)) = parse_memory(text) {
            *memory.entry(key).or_default() += bytes;
        }
    }
    (busy, memory)
}

#[cfg(test)]
#[path = "gpu_users_tests.rs"]
mod tests;
