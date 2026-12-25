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

/// Highest temperature the processor is made to run at; above it, it slows
/// itself down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limit {
    pub celsius: f32,
    /// The driver reports it. Otherwise it is the figure the manufacturer
    /// publishes for this model.
    pub reported: bool,
}

/// This close to the limit is worth a warning.
const NEAR: f32 = 5.0;
/// Hot for any processor, when the limit of this one is not known.
const HOT: f32 = 90.0;

/// "Max. operating temperature (Tjmax)" from the product pages on amd.com, as
/// AMD's driver does not report it. Only models looked up there belong here:
/// neighbours such as 5800 and 5800X differ.
const PUBLISHED: [(&str, f32); 15] = [
    ("9950X3D", 95.0),
    ("9950X", 95.0),
    ("9900X", 95.0),
    ("9800X3D", 95.0),
    ("9700X", 95.0),
    ("7950X3D", 89.0),
    ("7950X", 95.0),
    ("7800X3D", 89.0),
    ("7700X", 95.0),
    ("7600X", 95.0),
    ("5950X", 90.0),
    ("5800X3D", 90.0),
    ("5800X", 90.0),
    ("5800", 95.0),
    ("5600X", 95.0),
];

pub fn is_near(celsius: f32, limit: Option<Limit>) -> bool {
    celsius >= limit.map_or(HOT, |l| l.celsius - NEAR)
}

/// Name of the processor as the kernel gives it.
pub fn model() -> String {
    let info = fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    info.lines()
        .find_map(|l| l.strip_prefix("model name")?.split_once(": "))
        .map_or(String::new(), |(_, name)| name.trim().to_string())
}

fn published(model: &str) -> Option<f32> {
    let mut words = model.split_whitespace().skip_while(|w| *w != "Ryzen");
    // "Ryzen 7 9800X3D"; other families put a name where the class is.
    words.nth(1)?.parse::<u8>().ok()?;
    let number = words.next()?;
    PUBLISHED
        .iter()
        .find(|(m, _)| *m == number)
        .map(|(_, limit)| *limit)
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

    /// `model` is the name from [`model`].
    pub fn limit(&self, model: &str) -> Option<Limit> {
        let reported = self.inputs.iter().find_map(|p| {
            // For the zones of the firmware this is where the computer turns
            // itself off, not a limit of the processor.
            let chip = fs::read_to_string(p.with_file_name("name")).ok()?;
            if rank_chip(chip.trim()) != Some(0) {
                return None;
            }
            let input = p.file_name()?.to_str()?;
            let file = input.replace("_input", "_crit");
            let limit: f32 = fs::read_to_string(p.with_file_name(file))
                .ok()?
                .trim()
                .parse()
                .ok()?;
            (50_000.0..=125_000.0)
                .contains(&limit)
                .then_some(limit / 1000.0)
        });
        let of = |reported| move |celsius| Limit { celsius, reported };
        reported
            .map(of(true))
            .or_else(|| published(model).map(of(false)))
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
