//! Mice the kernel knows right now, and how they are connected.

use std::fs;

use crate::reading::{Reading, Why};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bus {
    Usb,
    Bluetooth,
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mouse {
    pub name: String,
    pub bus: Bus,
    /// USB port as in the kernel log, e.g. `1-2.4`.
    pub port: Option<String>,
}

impl Mouse {
    /// The radio link between a receiver and its mouse is invisible to the
    /// system: the receiver stays present when the mouse is gone.
    pub fn is_wireless(&self) -> bool {
        self.bus == Bus::Bluetooth || is_wireless_name(&self.name)
    }
}

pub fn is_wireless_name(name: &str) -> bool {
    let n = name.to_lowercase();
    ["wireless", "receiver", "2.4g"]
        .iter()
        .any(|w| n.contains(w))
}

pub fn mice() -> Result<Vec<Mouse>, Why> {
    fs::read_to_string("/proc/bus/input/devices")
        .map(|s| parse(&s))
        .map_err(|e| Why::from(&e))
}

/// Names of the Bluetooth keyboards, mice and the like that are connected.
pub fn bluetooth() -> Result<Vec<String>, Why> {
    fs::read_to_string("/proc/bus/input/devices")
        .map(|s| parse_bluetooth(&s))
        .map_err(|e| Why::from(&e))
}

fn parse_bluetooth(text: &str) -> Vec<String> {
    let mut out: Vec<String> = text
        .split("\n\n")
        .filter(|b| b.contains("I: Bus=0005"))
        .filter_map(|b| {
            let name = b.lines().find_map(|l| l.strip_prefix("N: Name="))?;
            Some(name.trim_matches('"').to_string())
        })
        .collect();
    out.dedup();
    out
}

fn parse(text: &str) -> Vec<Mouse> {
    text.split("\n\n")
        .filter_map(|block| {
            let line = |p: &str| block.lines().find_map(|l| l.strip_prefix(p));
            let is_mouse = line("H: Handlers=")?.split_whitespace().any(|h| {
                h.strip_prefix("mouse")
                    .is_some_and(|n| n.parse::<u32>().is_ok())
            });
            is_mouse.then_some(())?;
            let bus = match line("I: Bus=")?.get(..4)? {
                "0003" => Bus::Usb,
                "0005" => Bus::Bluetooth,
                _ => Bus::Other,
            };
            let sysfs = line("S: Sysfs=").unwrap_or("");
            // The interface directory is named after its port: `1-2.4:1.0`.
            let port = sysfs
                .split('/')
                .rfind(|p| p.contains('-') && p.contains(":1."))
                .and_then(|p| p.split(':').next())
                .filter(|_| bus == Bus::Usb)
                .map(str::to_string);
            Some(Mouse {
                name: line("N: Name=")?.trim_matches('"').to_string(),
                bus,
                port,
            })
        })
        .collect()
}

/// Charge the wireless device reports itself, in percent. Most receivers do
/// not pass one on.
pub fn battery(mouse: &str) -> Reading<f32> {
    let first = mouse
        .split_whitespace()
        .next()
        .unwrap_or(mouse)
        .to_lowercase();
    let read = |p: std::path::PathBuf| fs::read_to_string(p).unwrap_or_default();
    let found = fs::read_dir("/sys/class/power_supply")
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| read(p.join("scope")).trim() == "Device")
        .filter(|p| {
            let model = read(p.join("model_name")) + &read(p.join("manufacturer"));
            model.to_lowercase().contains(&first)
        })
        .find_map(|p| read(p.join("capacity")).trim().parse().ok());
    match found {
        Some(v) => Reading::new(v, "power_supply"),
        None => Reading::Unmeasured(Why::NotReported),
    }
}

#[cfg(test)]
#[path = "input_tests.rs"]
mod tests;
