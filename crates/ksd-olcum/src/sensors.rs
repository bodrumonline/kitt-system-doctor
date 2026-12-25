//! Temperature and fan sensors of the whole machine.
//!
//! Graphics cards are left out: reading their chip keeps a card from falling
//! asleep. `gpu` reads them with the care that needs.

use std::fs;
use std::path::Path;

use crate::reading::{Reading, Why};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Processor,
    Disk,
    Memory,
    Network,
    Board,
    Other,
}

#[derive(Clone, Debug)]
pub struct Chip {
    pub part: Part,
    /// Name of the driver, e.g. `k10temp`.
    pub driver: String,
    /// Model of the device when it has one.
    pub device: String,
    pub temps: Vec<Temp>,
    pub fans: Vec<Fan>,
}

#[derive(Clone, Debug)]
pub struct Temp {
    pub label: String,
    pub celsius: Reading<f32>,
    /// Limits the device itself names.
    pub warm: Option<f32>,
    pub critical: Option<f32>,
}

#[derive(Clone, Debug)]
pub struct Fan {
    pub label: String,
    pub rpm: Reading<u32>,
}

const GRAPHICS: [&str; 6] = ["amdgpu", "radeon", "nouveau", "nvidia", "i915", "xe"];

pub fn read() -> Vec<Chip> {
    read_in(Path::new("/sys/class/hwmon"))
}

fn read_in(class: &Path) -> Vec<Chip> {
    let mut out: Vec<Chip> = fs::read_dir(class)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| chip(&e.path()))
        .collect();
    out.sort_by(|a, b| {
        (a.part as u8, &a.device, &a.driver).cmp(&(b.part as u8, &b.device, &b.driver))
    });
    out
}

fn text(p: &Path) -> Option<String> {
    let s = fs::read_to_string(p).ok()?;
    Some(s.trim().to_string()).filter(|s| !s.is_empty())
}

fn chip(dir: &Path) -> Option<Chip> {
    let driver = text(&dir.join("name"))?;
    if GRAPHICS.contains(&driver.as_str()) || dir.join("device/drm").exists() {
        return None;
    }
    let kept = if text(&dir.join("device/power/runtime_status")).is_some_and(|s| s == "suspended") {
        Some(Why::Asleep)
    } else if driver == "drivetemp" && spins(&dir.join("device/block")) {
        // Some drives start their sleep timer anew with every such read. The
        // disk page shows the temperature while the drive is in use.
        Some(Why::Resting)
    } else {
        None
    };
    let mut names: Vec<(u32, bool)> = fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let f = e.file_name();
            let f = f.to_str()?.strip_suffix("_input")?;
            f.strip_prefix("temp")
                .map(|n| (n, false))
                .or(f.strip_prefix("fan").map(|n| (n, true)))
                .and_then(|(n, fan)| Some((n.parse().ok()?, fan)))
        })
        .collect();
    names.sort_unstable();
    let value = |file: String| -> Reading<i64> {
        if let Some(why) = kept {
            return Reading::Unmeasured(why);
        }
        match fs::read_to_string(dir.join(file)) {
            Ok(s) => Reading::from_option(s.trim().parse().ok(), "hwmon"),
            Err(e) => Reading::Unmeasured(Why::from(&e)),
        }
    };
    // Drivers fill limits they do not have with 0 or an absurd value.
    let limit = |file: String| {
        let v: f32 = text(&dir.join(file))?.parse().ok()?;
        (20_000.0..=130_000.0).contains(&v).then_some(v / 1000.0)
    };
    let (mut temps, mut fans) = (Vec::new(), Vec::new());
    for (n, fan) in names {
        let kind = if fan { "fan" } else { "temp" };
        let label = text(&dir.join(format!("{kind}{n}_label"))).unwrap_or_default();
        let v = value(format!("{kind}{n}_input"));
        if fan {
            fans.push(Fan {
                label,
                rpm: v.map(|v| v.max(0) as u32),
            });
        } else {
            temps.push(Temp {
                label,
                celsius: v.map(|v| v as f32 / 1000.0),
                warm: limit(format!("temp{n}_max")),
                critical: limit(format!("temp{n}_crit")),
            });
        }
    }
    if temps.is_empty() && fans.is_empty() {
        return None;
    }
    let part = part(&driver, dir);
    Some(Chip {
        part,
        device: text(&dir.join("device/model")).unwrap_or_default(),
        driver,
        temps,
        fans,
    })
}

fn spins(blocks: &Path) -> bool {
    fs::read_dir(blocks)
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| text(&e.path().join("queue/rotational")).as_deref() == Some("1"))
}

fn part(driver: &str, dir: &Path) -> Part {
    match driver {
        "coretemp" | "k10temp" | "k8temp" | "zenpower" => Part::Processor,
        "nvme" | "drivetemp" => Part::Disk,
        "spd5118" | "jc42" => Part::Memory,
        // Network drivers name their chip after themselves.
        d if [
            "r8169", "iwlwifi", "mt7", "ath", "igc", "atlantic", "bnx", "rtw",
        ]
        .iter()
        .any(|p| d.starts_with(p)) =>
        {
            Part::Network
        }
        d if ["nct", "it8", "f71", "w83", "asus", "dell", "thinkpad", "hp"]
            .iter()
            .any(|p| d.starts_with(p)) =>
        {
            Part::Board
        }
        _ if dir.join("device/net").exists() => Part::Network,
        "acpitz" => Part::Board,
        _ => Part::Other,
    }
}

#[cfg(test)]
#[path = "sensors_tests.rs"]
mod tests;
