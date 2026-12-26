//! USB devices, wireless input devices and the batteries inside peripherals.
//!
//! Everything comes from descriptions the kernel already holds; no device is
//! woken. Serial numbers are not read.

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

use crate::reading::Why;
use crate::run;

const LIMIT: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Class {
    Keyboard,
    Mouse,
    OtherInput,
    Audio,
    Video,
    Storage,
    Network,
    Bluetooth,
    Printer,
    Phone,
    Hub,
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    /// As in the kernel log, e.g. `1-2.4`.
    pub port: String,
    pub maker: String,
    pub name: String,
    pub classes: Vec<Class>,
    /// Negotiated speed in Mbit/s.
    pub mbps: Option<f32>,
    /// USB version the device was built for, e.g. `2.00`.
    pub version: String,
    /// The most it may draw from the port.
    pub max_ma: Option<u32>,
    pub controller: String,
    pub asleep: bool,
}

/// A root hub: one controller at one generation of USB.
#[derive(Clone, Debug, PartialEq)]
pub struct Controller {
    pub bus: String,
    pub address: String,
    pub mbps: Option<f32>,
}

pub fn devices() -> Result<(Vec<Controller>, Vec<Device>), Why> {
    static BUSY: AtomicBool = AtomicBool::new(false);
    within(LIMIT, &BUSY, || read_in(Path::new("/sys/bus/usb/devices")))
}

/// The kernel lets a reader wait for as long as a device hangs in a reset.
/// While one still waits no other is started.
fn within<T: Send + 'static>(
    limit: Duration,
    busy: &'static AtomicBool,
    read: impl FnOnce() -> Result<T, Why> + Send + 'static,
) -> Result<T, Why> {
    let started = Instant::now();
    while busy.swap(true, Ordering::AcqRel) {
        if started.elapsed() >= limit {
            return Err(Why::TimedOut);
        }
        thread::sleep(Duration::from_millis(10));
    }
    let (send, done) = channel();
    thread::spawn(move || {
        let out = read();
        busy.store(false, Ordering::Release);
        let _ = send.send(out);
    });
    done.recv_timeout(limit).unwrap_or(Err(Why::TimedOut))
}

fn text(p: &Path) -> Option<String> {
    let s = fs::read_to_string(p).ok()?;
    Some(s.trim().to_string()).filter(|s| !s.is_empty())
}

fn read_in(root: &Path) -> Result<(Vec<Controller>, Vec<Device>), Why> {
    let entries = fs::read_dir(root).map_err(|e| Why::from(&e))?;
    let (mut controllers, mut devices) = (Vec::new(), Vec::new());
    let mut interfaces: Vec<(String, Class)> = Vec::new();
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let dir = e.path();
        if let Some((port, _)) = name.split_once(':') {
            if let Some(c) = interface(&dir) {
                interfaces.push((port.to_string(), c));
            }
            continue;
        }
        let mbps = text(&dir.join("speed")).and_then(|s| s.parse().ok());
        // Root hubs carry the address of their controller as serial number.
        let above = |dir: &Path| text(&dir.join("serial")).unwrap_or_default();
        if name.starts_with("usb") {
            controllers.push(Controller {
                bus: name.trim_start_matches("usb").to_string(),
                address: above(&dir),
                mbps,
            });
            continue;
        }
        let bus = name.split('-').next().unwrap_or_default();
        devices.push(Device {
            maker: text(&dir.join("manufacturer")).unwrap_or_default(),
            name: text(&dir.join("product")).unwrap_or_default(),
            classes: Vec::new(),
            mbps,
            version: text(&dir.join("version")).unwrap_or_default(),
            max_ma: text(&dir.join("bMaxPower"))
                .and_then(|s| s.strip_suffix("mA")?.trim().parse().ok())
                .filter(|ma| *ma > 0),
            controller: above(&root.join(format!("usb{bus}"))),
            asleep: text(&dir.join("power/runtime_status")).is_some_and(|s| s == "suspended"),
            port: name,
        });
    }
    for d in &mut devices {
        d.classes = interfaces
            .iter()
            .filter(|(port, _)| *port == d.port)
            .map(|(_, c)| *c)
            .collect();
        d.classes.sort();
        d.classes.dedup();
        // One known function says more than "something else" beside it.
        if d.classes.len() > 1 {
            d.classes.retain(|c| *c != Class::Other);
        }
    }
    controllers.sort_by_key(|c| c.bus.parse::<u32>().unwrap_or(u32::MAX));
    devices.sort_by(|a, b| place(&a.port).cmp(&place(&b.port)));
    Ok((controllers, devices))
}

fn place(port: &str) -> Vec<u32> {
    port.split(['-', '.'])
        .map(|n| n.parse().unwrap_or(0))
        .collect()
}

fn interface(dir: &Path) -> Option<Class> {
    let hex = |f: &str| u8::from_str_radix(&text(&dir.join(f))?, 16).ok();
    Some(
        match (
            hex("bInterfaceClass")?,
            hex("bInterfaceSubClass")?,
            hex("bInterfaceProtocol")?,
        ) {
            (3, 1, 1) => Class::Keyboard,
            (3, 1, 2) => Class::Mouse,
            (3, ..) => Class::OtherInput,
            (1, ..) => Class::Audio,
            (0x0e, ..) => Class::Video,
            (8, ..) => Class::Storage,
            (2, ..) | (0x0a, ..) => Class::Network,
            (0xe0, 1, 1) => Class::Bluetooth,
            (7, ..) => Class::Printer,
            (6, ..) => Class::Phone,
            (9, ..) => Class::Hub,
            _ => Class::Other,
        },
    )
}

/// A battery inside a mouse, keyboard, headset or phone.
#[derive(Clone, Debug, PartialEq)]
pub struct DeviceBattery {
    pub name: String,
    pub percent: Option<f32>,
    /// `full`, `low`, … for devices that know no number.
    pub level: String,
    pub charging: bool,
}

/// From UPower when it runs, else from the kernel alone.
pub fn batteries() -> Vec<DeviceBattery> {
    upower().unwrap_or_else(|_| kernel_batteries(Path::new("/sys/class/power_supply")))
}

fn upower() -> Result<Vec<DeviceBattery>, Why> {
    const SERVICE: &str = "org.freedesktop.UPower";
    let ask = |args: &[&str]| {
        let all: Vec<&str> = ["--system", "--auto-start=no"]
            .iter()
            .chain(args)
            .copied()
            .collect();
        run::output("busctl", &all, LIMIT)
    };
    let list = ask(&[
        "call",
        SERVICE,
        "/org/freedesktop/UPower",
        SERVICE,
        "EnumerateDevices",
    ])?;
    Ok(list
        .split('"')
        .filter(|p| p.starts_with('/'))
        .filter_map(|path| {
            parse_upower(
                &ask(&[
                    "get-property",
                    SERVICE,
                    path,
                    "org.freedesktop.UPower.Device",
                    "PowerSupply",
                    "IsPresent",
                    "Percentage",
                    "BatteryLevel",
                    "State",
                    "Model",
                ])
                .ok()?,
            )
        })
        .collect())
}

fn parse_upower(text: &str) -> Option<DeviceBattery> {
    let v: Vec<&str> = text
        .lines()
        .map(|l| l.split_once(' ').map_or("", |(_, v)| v.trim()))
        .collect();
    let [supply, present, percent, level, state, model] = v[..] else {
        return None;
    };
    // The computer's own battery and mains are shown elsewhere.
    if supply == "true" || present != "true" {
        return None;
    }
    // Above 1 the device only knows steps and the number is made up.
    let level: u32 = level.parse().unwrap_or(0);
    Some(DeviceBattery {
        name: model.trim_matches('"').to_string(),
        percent: percent.parse().ok().filter(|_| level <= 1),
        level: match level {
            3 => "low",
            4 => "critical",
            6 => "normal",
            7 => "high",
            8 => "full",
            _ => "",
        }
        .into(),
        charging: state == "1",
    })
}

fn kernel_batteries(class: &Path) -> Vec<DeviceBattery> {
    fs::read_dir(class)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let get = |f: &str| text(&e.path().join(f));
            (get("scope")? == "Device" && get("type")? == "Battery").then(|| DeviceBattery {
                name: get("model_name").unwrap_or_default(),
                percent: get("capacity").and_then(|s| s.parse().ok()),
                level: get("capacity_level").unwrap_or_default().to_lowercase(),
                charging: get("status").is_some_and(|s| s == "Charging"),
            })
        })
        .collect()
}

#[cfg(test)]
#[path = "usb_tests.rs"]
mod tests;
