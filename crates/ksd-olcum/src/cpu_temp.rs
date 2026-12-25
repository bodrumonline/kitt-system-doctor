//! CPU temperature from the CPU's own sensor chip.
//!
//! Other chips are deliberately never read: polling a graphics card's sensor
//! keeps the card from falling asleep.

use std::fs;
use std::path::{Path, PathBuf};

use crate::reading::{Reading, Why};

pub struct CpuTemp {
    inputs: Vec<PathBuf>,
}

impl CpuTemp {
    pub fn find() -> Self {
        Self::find_in(Path::new("/sys/class/hwmon"))
    }

    fn find_in(class: &Path) -> Self {
        let mut ranked: Vec<(u8, PathBuf)> = Vec::new();
        for chip in fs::read_dir(class).into_iter().flatten().flatten() {
            let dir = chip.path();
            let name = fs::read_to_string(dir.join("name")).unwrap_or_default();
            let Some(chip_rank) = rank_chip(name.trim()) else {
                continue;
            };
            for f in fs::read_dir(&dir).into_iter().flatten().flatten() {
                let file = f.file_name().to_string_lossy().into_owned();
                let Some(sensor) = file
                    .strip_suffix("_input")
                    .filter(|s| s.starts_with("temp"))
                else {
                    continue;
                };
                let label =
                    fs::read_to_string(dir.join(format!("{sensor}_label"))).unwrap_or_default();
                ranked.push((chip_rank + rank_label(&label), f.path()));
            }
        }
        let best = ranked.iter().map(|(r, _)| *r).min();
        Self {
            inputs: ranked
                .into_iter()
                .filter(|(r, _)| Some(*r) == best)
                .map(|(_, p)| p)
                .collect(),
        }
    }

    /// The hottest of the best sensors, in °C.
    pub fn read(&self) -> Reading<f32> {
        if self.inputs.is_empty() {
            return Reading::Unmeasured(Why::NotReported);
        }
        let hottest = self
            .inputs
            .iter()
            .filter_map(|p| fs::read_to_string(p).ok()?.trim().parse::<f32>().ok())
            .filter(|t| *t > 0.0)
            .max_by(f32::total_cmp);
        match hottest {
            Some(t) => Reading::new(t / 1000.0, "hwmon"),
            None => Reading::Unmeasured(Why::ReadFailed),
        }
    }
}

/// CPU sensor drivers come first, firmware thermal zones are a last resort.
fn rank_chip(name: &str) -> Option<u8> {
    match name {
        "coretemp" | "k10temp" | "k8temp" | "zenpower" => Some(0),
        _ if name.starts_with("cpu") => Some(10),
        "acpitz" => Some(20),
        _ => None,
    }
}

/// Whole package, then single cores, then anything else on the chip.
fn rank_label(label: &str) -> u8 {
    let l = label.trim().to_ascii_lowercase();
    if ["package", "tctl", "tdie"].iter().any(|k| l.contains(k)) {
        0
    } else if l.starts_with("core ") {
        1
    } else {
        2
    }
}

#[cfg(test)]
#[path = "cpu_temp_tests.rs"]
mod tests;
