//! Intel i915 / xe GPU sampling.
//!
//! sysfs exposes Intel GPU frequency and temperature but not utilization. The
//! i915/xe PMU can report engine-busy, but `perf_event_open` needs CAP_PERFMON
//! or `kernel.perf_event_paranoid <= 2`, so it silently fails on most desktops.
//!
//! Instead we derive utilization the way `intel_gpu_top`/nvtop do for global
//! busyness: each DRM client exposes cumulative per-engine busy nanoseconds in
//! `/proc/<pid>/fdinfo/<fd>` (`drm-engine-render`, `drm-engine-compute`, ...).
//! Busy% over an interval is `Σ Δengine_ns / Δwall_ns`, summed across clients of
//! this card. No special privilege is needed to read fdinfo for processes we can
//! already see, which is why it works where the perf path is refused.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use super::{Form, GpuInfo, hwmon_dir, is_asleep, pci_address, read_num, rest, slot};
use crate::drm_clients::{DrmClients, Engine, engines};
use crate::reading::{Reading, Why};

/// The graphics inside an Intel processor always sit at the same address.
pub(super) fn form(device: &Path) -> Form {
    match pci_address(device).as_str() {
        "0000:00:02.0" => Form::Integrated,
        _ => Form::Card,
    }
}

pub(super) fn read(
    device: &Path,
    fdinfo: Option<&mut IntelFdinfo>,
    name: &str,
    ram_total: u64,
    pids: &dyn Fn() -> Vec<u32>,
) -> GpuInfo {
    let form = form(device);
    let base = GpuInfo {
        vendor: "Intel".into(),
        name: name.to_string(),
        mem_shared: form == Form::Integrated,
        form,
        address: pci_address(device),
        ..Default::default()
    };
    if is_asleep(device) {
        return base.all_unmeasured(Why::Asleep);
    }
    // i915 up to 6.1, later, and xe.
    let clock = first(
        device,
        &[
            "gt_act_freq_mhz",
            "gt/gt0/rps_act_freq_mhz",
            "tile0/gt0/freq0/act_freq",
        ],
    );
    let (util_pct, held, energy) = match fdinfo {
        Some(f) => {
            let (util, held) = f.sample(&pids());
            (util, held, Some(&mut f.energy))
        }
        None => (Reading::Unmeasured(Why::NotReported), None, None),
    };
    let (mem_used, mem_total) = match (held, form) {
        // Buffers live in system memory, so that is the ceiling. Kernels
        // before 6.5 do not tell how much a client holds.
        (Some(h), Form::Integrated) => (
            Reading::new(h.system + h.own, SOURCE),
            Reading::new(ram_total, "/proc/meminfo"),
        ),
        (Some(h), _) => (Reading::new(h.own, SOURCE), own_memory(device)),
        (None, _) => (Reading::Unmeasured(Why::NotReported), own_memory(device)),
    };
    // Sensor reads restart the sleep timer of a separate card.
    let may_sleep = rest::autosuspend(device).is_some() && util_pct.get().is_none_or(|v| v == 0.0);
    let sensors = Sensors {
        dir: hwmon_dir(device),
        missing: Why::NotReported,
    };
    let sensors = match may_sleep && sensors.dir.is_some() {
        true => Sensors {
            dir: None,
            missing: Why::Resting,
        },
        false => sensors,
    };
    GpuInfo {
        util_pct,
        mem_used,
        mem_total,
        temp_c: match sensors.labelled("pkg") {
            Reading::Unmeasured(Why::NotReported) => sensors.read("temp1_input"),
            r => r,
        }
        .map(|v| v as f32 / 1e3),
        hotspot_c: Reading::Unmeasured(Why::NotReported),
        mem_temp_c: sensors.labelled("vram").map(|v| v as f32 / 1e3),
        fan_rpm: sensors.read("fan1_input").map(|v| v as u32),
        fan_pct: Reading::Unmeasured(Why::NotReported),
        power_w: energy.map_or(Reading::Unmeasured(Why::NotReported), |e| {
            power(sensors.read("energy1_input"), e, Instant::now())
        }),
        power_cap_w: sensors.read("power1_max").map(|v| v as f32 / 1e6),
        link: slot(device, form == Form::Integrated),
        clock_mhz: clock.map(|v| v as u32),
        mem_clock_mhz: Reading::Unmeasured(Why::NotReported),
        ..base
    }
}

/// The first of several places a value has moved between.
fn first(device: &Path, files: &[&'static str]) -> Reading<u64> {
    files
        .iter()
        .map(|f| read_num(&device.join(f), f))
        .find(|r| r.get().is_some())
        .unwrap_or(Reading::Unmeasured(Why::NotReported))
}

fn own_memory(device: &Path) -> Reading<u64> {
    let size = fs::read_dir(device.join("drm"))
        .into_iter()
        .flatten()
        .flatten()
        .find_map(|e| {
            let s = fs::read_to_string(e.path().join("lmem_total_bytes")).ok()?;
            s.trim().parse().ok()
        });
    Reading::from_option(size, "lmem_total_bytes")
}

struct Sensors {
    dir: Option<PathBuf>,
    missing: Why,
}

impl Sensors {
    fn read(&self, file: &str) -> Reading<u64> {
        match &self.dir {
            Some(d) => read_num(&d.join(file), "hwmon"),
            None => Reading::Unmeasured(self.missing),
        }
    }

    fn labelled(&self, label: &str) -> Reading<u64> {
        let Some(d) = &self.dir else {
            return Reading::Unmeasured(self.missing);
        };
        (1..=4)
            .find(|i| {
                fs::read_to_string(d.join(format!("temp{i}_label")))
                    .is_ok_and(|l| l.trim() == label)
            })
            .map_or(Reading::Unmeasured(Why::NotReported), |i| {
                self.read(&format!("temp{i}_input"))
            })
    }
}

/// Mean power since the last look, from a counter in microjoules.
fn power(now: Reading<u64>, last: &mut Option<(u64, Instant)>, at: Instant) -> Reading<f32> {
    let Some(energy) = now.get() else {
        *last = None;
        return now.map(|_| 0.0);
    };
    match last.replace((energy, at)) {
        Some((old, t)) if energy >= old && at > t => {
            let secs = at.duration_since(t).as_secs_f64();
            Reading::new(((energy - old) as f64 / 1e6 / secs) as f32, "hwmon")
        }
        _ => Reading::Unmeasured(Why::NoBaseline),
    }
}

const SOURCE: &str = "DRM fdinfo";

/// Per-card fdinfo utilization sampler. Matches DRM clients by the card's PCI
/// slot (`drm-pdev`) so multiple Intel GPUs are disambiguated.
pub(super) struct IntelFdinfo {
    pdev: String,
    clients: DrmClients,
    prev: HashMap<u64, HashMap<String, Engine>>,
    last: Option<Instant>,
    energy: Option<(u64, Instant)>,
}

impl IntelFdinfo {
    pub(super) fn new(device: &Path) -> Option<Self> {
        let pdev = pdev_of(device)?;
        Some(Self {
            pdev,
            clients: DrmClients::default(),
            prev: HashMap::new(),
            last: None,
            energy: None,
        })
    }

    fn sample(&mut self, pids: &[u32]) -> (Reading<f32>, Option<Held>) {
        let now = Instant::now();
        let cur = self.collect_clients(pids);
        let secs = self.last.map(|t| now.duration_since(t).as_secs_f64());
        let util = utilization(&self.prev, &cur, secs);
        // Stays `None` until a client reports it, so a kernel without these
        // counters reads as "unavailable", not 0.
        let held = cur.values().filter_map(|c| c.held).reduce(|a, b| Held {
            system: a.system + b.system,
            own: a.own + b.own,
        });
        self.prev = cur.into_iter().map(|(id, c)| (id, c.engines)).collect();
        self.last = Some(now);
        (util, held)
    }

    /// One sample per DRM client of this card. Keyed by client id so the
    /// same client seen through several fds/pids is counted once.
    fn collect_clients(&mut self, pids: &[u32]) -> HashMap<u64, Client> {
        self.clients
            .read(pids)
            .iter()
            .filter_map(|(_, text)| parse_fdinfo(text, &self.pdev))
            .collect()
    }
}

/// Work of all clients on the render and compute engines. A client seen for
/// the first time has no baseline and counts from the next look on.
fn utilization(
    before: &HashMap<u64, HashMap<String, Engine>>,
    now: &HashMap<u64, Client>,
    secs: Option<f64>,
) -> Reading<f32> {
    let Some(secs) = secs.filter(|s| *s > 0.0) else {
        return Reading::Unmeasured(Why::NoBaseline);
    };
    if !now.is_empty() && now.values().all(|c| c.engines.is_empty()) {
        return Reading::Unmeasured(Why::NotReported);
    }
    let sum: f64 = now
        .iter()
        .filter_map(|(id, c)| Some((before.get(id)?, c)))
        .flat_map(|(old, c)| {
            c.engines
                .iter()
                .filter_map(|(name, e)| e.share(*old.get(name)?, secs))
        })
        // `sum` of nothing is -0.0, which would be shown with its sign.
        .fold(0.0, |a, b| a + b);
    Reading::new((sum * 100.0).min(100.0) as f32, SOURCE)
}

/// Memory a client holds: in the system's and in the card's own.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Held {
    system: u64,
    own: u64,
}

#[derive(Debug, PartialEq)]
pub(super) struct Client {
    engines: HashMap<String, Engine>,
    held: Option<Held>,
}

/// Client id with its render and compute work and memory, if the entry
/// belongs to `pdev`.
fn parse_fdinfo(content: &str, pdev: &str) -> Option<(u64, Client)> {
    let mut id = None;
    let mut matches = false;
    let mut held: Option<Held> = None;
    for (key, val) in content.lines().filter_map(|l| l.split_once(':')) {
        let val = val.trim();
        match key.trim() {
            "drm-pdev" => matches = val == pdev,
            "drm-client-id" => id = val.parse().ok(),
            // One line per region: `system0`, `stolen-local0`, `vram0`, ...
            k => {
                if let Some(region) = k.strip_prefix("drm-resident-")
                    && let Some(bytes) = parse_size(val)
                {
                    let h = held.get_or_insert_default();
                    if region.contains("local") || region.contains("vram") {
                        h.own += bytes;
                    } else {
                        h.system += bytes;
                    }
                }
            }
        }
    }
    let mut engines = engines(content);
    engines.retain(|name, _| matches!(name.as_str(), "render" | "compute" | "rcs" | "ccs"));
    matches.then_some((id?, Client { engines, held }))
}

/// Parses a fdinfo size value (`"1234 KiB"`; bare number = bytes).
fn parse_size(val: &str) -> Option<u64> {
    let mut it = val.split_whitespace();
    let n: u64 = it.next()?.parse().ok()?;
    let mult = match it.next() {
        None => 1,
        Some("KiB") => 1 << 10,
        Some("MiB") => 1 << 20,
        Some("GiB") => 1 << 30,
        _ => return None,
    };
    Some(n * mult)
}

/// Resolves a `/sys/class/drm/cardN/device` path to its PCI slot string (e.g.
/// `0000:00:02.0`), which is what fdinfo reports as `drm-pdev`.
fn pdev_of(device: &Path) -> Option<String> {
    fs::canonicalize(device)
        .ok()?
        .file_name()?
        .to_str()
        .map(str::to_owned)
}

#[cfg(test)]
#[path = "intel_tests.rs"]
mod tests;
