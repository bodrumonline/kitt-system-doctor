//! Which USB device sat at a port. Ports stay, devices come and go, so a
//! record is matched with what was plugged in at its own moment. Serial
//! numbers are not kept.

use std::collections::HashMap;

use super::names;

const LISTS: names::Lists = names::Lists {
    ids: &[
        "/usr/share/misc/usb.ids",
        "/usr/share/hwdata/usb.ids",
        "/var/lib/usbutils/usb.ids",
    ],
    hwdb: &[
        "/usr/lib/udev/hwdb.d/20-usb-vendor-model.hwdb",
        "/lib/udev/hwdb.d/20-usb-vendor-model.hwdb",
    ],
};

/// A device from being plugged in until it went.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stay {
    pub port: String,
    pub vendor: u16,
    pub product: u16,
    /// What the device calls itself; empty when it does not say.
    pub name: String,
    /// Seconds since the start.
    pub from: f64,
    pub to: Option<f64>,
}

/// In the order they were plugged in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Inventory(pub Vec<Stay>);

enum News<'a> {
    Found(u16, u16),
    Product(&'a str),
    Gone,
}

/// Port and message of `usb 1-3.3: …`.
fn read(m: &str) -> Option<(&str, News<'_>)> {
    let (port, rest) = m.strip_prefix("usb ")?.split_once(": ")?;
    if let Some(name) = rest.strip_prefix("Product: ") {
        return Some((port, News::Product(name.trim())));
    }
    if rest.starts_with("USB disconnect") {
        return Some((port, News::Gone));
    }
    let ids = rest.strip_prefix("New USB device found, idVendor=")?;
    let (vendor, ids) = ids.split_once(", idProduct=")?;
    let hex = |s: &str| u16::from_str_radix(s, 16).ok();
    let product = hex(ids.get(..4)?)?;
    Some((port, News::Found(hex(vendor)?, product)))
}

pub fn needed(m: &str) -> bool {
    read(m).is_some()
}

impl Inventory {
    /// Takes in one message of the kernel, in the order of the log.
    pub fn learn(&mut self, up: f64, m: &str) {
        let Some((port, news)) = read(m) else {
            return;
        };
        let here = (self.0.iter_mut().rev()).find(|s| s.port == port && s.to.is_none());
        match (news, here) {
            (News::Found(vendor, product), before) => {
                if let Some(s) = before {
                    s.to = Some(up);
                }
                self.0.push(Stay {
                    port: port.to_string(),
                    vendor,
                    product,
                    from: up,
                    ..Stay::default()
                });
            }
            (News::Product(name), Some(s)) => s.name = name.to_string(),
            (News::Gone, Some(s)) => s.to = Some(up),
            _ => {}
        }
    }

    /// What sat at the port at that moment.
    pub fn at(&self, port: &str, up: f64) -> Option<&Stay> {
        let there = |s: &&Stay| s.port == port && s.from <= up && s.to.is_none_or(|t| up <= t);
        self.0.iter().rev().find(there)
    }

    /// The first device set up at the port after that moment.
    pub fn after(&self, port: &str, up: f64) -> Option<&Stay> {
        self.0.iter().find(|s| s.port == port && s.from > up)
    }

    /// All of one model that were plugged in at that moment.
    pub fn of(&self, vendor: u16, product: u16, up: f64) -> Vec<&Stay> {
        (self.0.iter())
            .filter(|s| (s.vendor, s.product) == (vendor, product))
            .filter(|s| s.from <= up && s.to.is_none_or(|t| up <= t))
            .collect()
    }
}

/// By maker and model.
pub type Names = HashMap<names::Key, String>;

/// Names by maker and model; a model no list knows is called as it calls
/// itself.
pub fn names(all: &[(u16, u16, String)]) -> Names {
    let keys: Vec<names::Key> = all.iter().map(|(v, p, _)| (*v, *p)).collect();
    called(all, &names::find(&LISTS, &keys))
}

fn called(all: &[(u16, u16, String)], found: &HashMap<names::Key, names::Name>) -> Names {
    let name = |(v, p, own): &(u16, u16, String)| {
        let (maker, model) = found.get(&(*v, *p)).cloned().unwrap_or_default();
        let model = if model.is_empty() { own.trim() } else { &model };
        let maker = names::short(&maker);
        // Many devices begin their own name with their maker.
        let both = if model.to_lowercase().starts_with(&maker.to_lowercase()) {
            model.to_string()
        } else {
            format!("{maker} {model}").trim().to_string()
        };
        (!model.is_empty()).then_some(((*v, *p), both))
    };
    all.iter().filter_map(name).collect()
}

/// `5-2-port2` is the port `5-2.2`, `usb1-port3` the port `1-3`.
pub fn port(head: &str) -> String {
    match head.split_once("-port") {
        Some((hub, n)) => match hub.strip_prefix("usb") {
            Some(bus) => format!("{bus}-{n}"),
            None => format!("{hub}.{n}"),
        },
        None => head.to_string(),
    }
}

#[cfg(test)]
#[path = "usb_tests.rs"]
mod tests;
