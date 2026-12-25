//! Battery state read from `/sys/class/power_supply`.
//!
//! Depending on the driver a battery reports either an `energy_*` set (µWh)
//! or a `charge_*` set (µAh); both are normalized to Wh here so the UI only
//! ever sees one unit.

use std::fs;
use std::path::Path;

use crate::reading::{Reading, Why};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Status {
    Charging,
    Discharging,
    Full,
    NotCharging,
    #[default]
    Unknown,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Charging => "Charging",
            Status::Discharging => "Discharging",
            Status::Full => "Full",
            Status::NotCharging => "Not charging",
            Status::Unknown => "Unknown",
        }
    }
}

/// All batteries of the computer taken together; some have two.
#[derive(Clone, Default)]
pub struct BatteryInfo {
    pub capacity_pct: Reading<f32>,
    pub status: Status,
    /// Current draw or charge rate in W.
    pub power_w: Reading<f32>,
    pub energy_now_wh: Reading<f32>,
    pub energy_full_wh: Reading<f32>,
    pub energy_full_design_wh: Reading<f32>,
    /// Full charge now as a share of the full charge when new.
    pub health_pct: Reading<f32>,
    /// Of the battery with the most.
    pub cycle_count: Reading<u32>,
    pub technology: String,
    pub model: String,
    pub count: usize,
    pub ac_online: bool,
}

impl BatteryInfo {
    /// Seconds until empty (discharging) or full (charging), extrapolated from
    /// the current rate. `None` when the rate is too small to be meaningful.
    pub fn time_left_secs(&self) -> Option<u64> {
        let power = self.power_w.get().filter(|w| *w >= 0.5)?;
        let now = self.energy_now_wh.get()?;
        let wh = match self.status {
            Status::Discharging => now,
            Status::Charging => (self.energy_full_wh.get()? - now).max(0.0),
            _ => return None,
        };
        // The rate changes all the time; seconds would only look exact.
        Some((wh / power * 60.0) as u64 * 60)
    }
}

/// Raw sysfs values for one battery, before unit normalization. Split from the
/// filesystem read so [`build`] stays a pure, testable transform.
#[derive(Default)]
struct Raw {
    status: Option<String>,
    capacity: Option<String>,
    energy_now: Option<String>,
    energy_full: Option<String>,
    energy_full_design: Option<String>,
    charge_now: Option<String>,
    charge_full: Option<String>,
    charge_full_design: Option<String>,
    power_now: Option<String>,
    current_now: Option<String>,
    voltage_now: Option<String>,
    voltage_min_design: Option<String>,
    cycle_count: Option<String>,
    technology: Option<String>,
    model_name: Option<String>,
}

impl Raw {
    fn load(dir: &Path) -> Self {
        Self {
            status: read(dir, "status"),
            capacity: read(dir, "capacity"),
            energy_now: read(dir, "energy_now"),
            energy_full: read(dir, "energy_full"),
            energy_full_design: read(dir, "energy_full_design"),
            charge_now: read(dir, "charge_now"),
            charge_full: read(dir, "charge_full"),
            charge_full_design: read(dir, "charge_full_design"),
            power_now: read(dir, "power_now"),
            current_now: read(dir, "current_now"),
            voltage_now: read(dir, "voltage_now"),
            voltage_min_design: read(dir, "voltage_min_design"),
            cycle_count: read(dir, "cycle_count"),
            technology: read(dir, "technology"),
            model_name: read(dir, "model_name"),
        }
    }
}

fn read(dir: &Path, name: &str) -> Option<String> {
    fs::read_to_string(dir.join(name))
        .ok()
        .map(|s| s.trim().to_string())
}

/// Parse a sysfs micro-unit value (µWh, µW, µA, µV) into its base unit.
fn micro(v: &Option<String>) -> Option<f64> {
    v.as_deref()?.parse::<f64>().ok().map(|x| x / 1e6)
}

const SOURCE: &str = "power_supply";

fn build(raw: &Raw, ac_online: bool) -> BatteryInfo {
    let volt_design = micro(&raw.voltage_min_design).filter(|v| *v > 0.0);
    let reading = |v: Option<f64>| Reading::from_option(v.map(|v| v as f32), SOURCE);
    let wh = |energy: &Option<String>, charge: &Option<String>| {
        micro(energy).or_else(|| Some(micro(charge)? * volt_design?))
    };
    let ratio = |part: &Option<String>, whole: &Option<String>| {
        Some(micro(part)? / micro(whole).filter(|w| *w > 0.0)?)
    };
    let status = match raw.status.as_deref() {
        Some("Charging") => Status::Charging,
        Some("Discharging") => Status::Discharging,
        Some("Full") => Status::Full,
        Some("Not charging") => Status::NotCharging,
        _ => Status::Unknown,
    };
    let power = micro(&raw.power_now)
        .or_else(|| Some(micro(&raw.current_now)? * micro(&raw.voltage_now)?))
        .map(f64::abs)
        // No computer runs on nothing: the driver does not know the rate.
        .filter(|w| *w > 0.0 || status != Status::Discharging);
    let charge = raw
        .capacity
        .as_deref()
        .and_then(|s| s.parse::<f64>().ok())
        .or_else(|| {
            ratio(&raw.energy_now, &raw.energy_full)
                .or_else(|| ratio(&raw.charge_now, &raw.charge_full))
                .map(|r| r * 100.0)
        });
    let health = ratio(&raw.energy_full, &raw.energy_full_design)
        .or_else(|| ratio(&raw.charge_full, &raw.charge_full_design));
    BatteryInfo {
        capacity_pct: reading(charge.map(|c| c.clamp(0.0, 100.0))),
        status,
        power_w: reading(power),
        energy_now_wh: reading(wh(&raw.energy_now, &raw.charge_now)),
        energy_full_wh: reading(wh(&raw.energy_full, &raw.charge_full)),
        energy_full_design_wh: reading(wh(&raw.energy_full_design, &raw.charge_full_design)),
        health_pct: reading(health.map(|h| h * 100.0)),
        // Firmware that does not count says 0.
        cycle_count: Reading::from_option(
            raw.cycle_count
                .as_deref()
                .and_then(|s| s.parse().ok())
                .filter(|n| *n > 0),
            SOURCE,
        ),
        technology: raw.technology.clone().unwrap_or_default(),
        model: raw.model_name.clone().unwrap_or_default(),
        count: 1,
        ac_online,
    }
}

/// Two batteries as one. A sum with a missing part is no sum.
fn join(a: BatteryInfo, b: BatteryInfo) -> BatteryInfo {
    let sum = |a: Reading<f32>, b: Reading<f32>| match (a.get(), b.get()) {
        (Some(x), Some(y)) => Reading::new(x + y, SOURCE),
        _ => Reading::Unmeasured(Why::NotReported),
    };
    let share = |part: Reading<f32>, whole: Reading<f32>| match (part.get(), whole.get()) {
        (Some(p), Some(w)) if w > 0.0 => Reading::new((p / w * 100.0).min(100.0), SOURCE),
        _ => Reading::Unmeasured(Why::NotReported),
    };
    let names = |a: String, b: String| match (a.is_empty(), b.is_empty() || a == b) {
        (true, _) => b,
        (_, true) => a,
        _ => format!("{a} + {b}"),
    };
    let energy_now_wh = sum(a.energy_now_wh, b.energy_now_wh);
    let energy_full_wh = sum(a.energy_full_wh, b.energy_full_wh);
    let energy_full_design_wh = sum(a.energy_full_design_wh, b.energy_full_design_wh);
    let either = |s| a.status == s || b.status == s;
    BatteryInfo {
        capacity_pct: share(energy_now_wh, energy_full_wh),
        // One works while the other waits.
        status: if either(Status::Discharging) {
            Status::Discharging
        } else if either(Status::Charging) {
            Status::Charging
        } else if a.status == b.status {
            a.status
        } else if either(Status::NotCharging) {
            Status::NotCharging
        } else {
            Status::Unknown
        },
        power_w: sum(a.power_w, b.power_w),
        energy_now_wh,
        energy_full_wh,
        energy_full_design_wh,
        health_pct: share(energy_full_wh, energy_full_design_wh),
        cycle_count: match (a.cycle_count.get(), b.cycle_count.get()) {
            (Some(x), Some(y)) if y > x => b.cycle_count,
            (None, _) => b.cycle_count,
            _ => a.cycle_count,
        },
        technology: names(a.technology, b.technology),
        model: names(a.model, b.model),
        count: a.count + b.count,
        ac_online: a.ac_online,
    }
}

/// The computer's batteries, or `None` without one.
pub fn collect() -> Option<BatteryInfo> {
    collect_from(Path::new("/sys/class/power_supply"))
}

fn collect_from(root: &Path) -> Option<BatteryInfo> {
    let mut batteries = Vec::new();
    let mut ac_online = false;
    for entry in fs::read_dir(root).ok()?.flatten() {
        let dir = entry.path();
        // Batteries of mice and headsets power only themselves.
        if read(&dir, "scope").as_deref() == Some("Device") {
            continue;
        }
        match read(&dir, "type").as_deref() {
            Some("Battery") if read(&dir, "present").as_deref() != Some("0") => {
                batteries.push(dir);
            }
            // Computers charged through USB-C have no "Mains".
            Some("Mains" | "USB") => {
                ac_online |= read(&dir, "online").as_deref() == Some("1");
            }
            _ => {}
        }
    }
    batteries.sort();
    batteries
        .iter()
        .map(|dir| build(&Raw::load(dir), ac_online))
        .reduce(join)
}

#[cfg(test)]
#[path = "battery_tests.rs"]
mod tests;
