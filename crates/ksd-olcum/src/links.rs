//! Every network link of the machine: what it is, whether it is connected, how
//! fast it agreed to be, and what it lost.

use std::collections::HashMap;
use std::fs;
use std::net::IpAddr;
use std::path::Path;
use std::time::Instant;

use crate::route;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Wifi,
    Ethernet,
    /// USB tethering and mobile modems.
    Mobile,
    /// VPN, Tailscale and the like; the traffic also crosses a real link.
    Tunnel,
    /// Bridges and cables of containers and virtual machines.
    Virtual,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub name: String,
    pub kind: Kind,
    pub connected: bool,
    /// Agreed speed of a cable; Wi-Fi rates change by the second and are in
    /// [`crate::wifi`].
    pub speed_mbps: Option<u32>,
    pub full_duplex: Option<bool>,
    pub mtu: Option<u32>,
    pub driver: Option<String>,
    pub addresses: Vec<IpAddr>,
    pub rx_bps: f64,
    pub tx_bps: f64,
    pub counters: Counters,
}

/// Since the link was set up.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Counters {
    pub rx_bytes: u64,
    pub rx_errors: u64,
    pub rx_dropped: u64,
    pub tx_bytes: u64,
    pub tx_errors: u64,
    pub tx_dropped: u64,
    /// The cable or the other end went away while sending.
    pub carrier_lost: u64,
}

#[derive(Default)]
pub struct Links {
    before: HashMap<String, Counters>,
    at: Option<Instant>,
}

impl Links {
    /// Rates since the previous call; zero in the first one.
    pub fn collect(&mut self) -> Vec<Link> {
        let text = fs::read_to_string("/proc/net/dev").unwrap_or_default();
        let now = Instant::now();
        let secs = self
            .at
            .replace(now)
            .map_or(0.0, |t| now.duration_since(t).as_secs_f64());
        let found = parse(&text);
        let addresses = route::addresses();
        let out = found
            .iter()
            .filter(|(name, _)| name != "lo")
            .map(|(name, c)| {
                let old = self.before.get(name).unwrap_or(c);
                let bps = |now: u64, old: u64| {
                    if secs > 0.0 {
                        now.saturating_sub(old) as f64 / secs
                    } else {
                        0.0
                    }
                };
                let mut link = describe(Path::new("/sys/class/net"), name);
                link.rx_bps = bps(c.rx_bytes, old.rx_bytes);
                link.tx_bps = bps(c.tx_bytes, old.tx_bytes);
                link.counters = *c;
                link.addresses = addresses
                    .iter()
                    .filter(|(_, i)| *i == name)
                    .map(|(a, _)| *a)
                    .collect();
                link.addresses.sort();
                link
            })
            .collect();
        self.before = found.into_iter().collect();
        out
    }
}

fn describe(net: &Path, name: &str) -> Link {
    let dir = net.join(name);
    let text = |f: &str| {
        fs::read_to_string(dir.join(f))
            .ok()
            .map(|s| s.trim().to_string())
    };
    let real = dir.join("device").exists();
    let kind = if dir.join("wireless").exists() || dir.join("phy80211").exists() {
        Kind::Wifi
    } else if route::is_tunnel(name) {
        Kind::Tunnel
    } else if !real {
        Kind::Virtual
    } else if ["ww", "usb", "rndis", "enx"]
        .iter()
        .any(|p| name.starts_with(p))
        && text("device/uevent").is_some_and(|u| u.contains("rndis") || u.contains("cdc_"))
    {
        Kind::Mobile
    } else {
        Kind::Ethernet
    };
    Link {
        name: name.to_string(),
        kind,
        // Tunnels have no cable and call their state "unknown".
        connected: match text("operstate").as_deref() {
            Some("up") => true,
            Some("unknown") => text("carrier").as_deref() == Some("1"),
            _ => false,
        },
        // -1 without a cable, and an error for links that have no speed.
        speed_mbps: text("speed")
            .and_then(|s| s.parse().ok())
            .filter(|s| *s > 0),
        full_duplex: match text("duplex").as_deref() {
            Some("full") => Some(true),
            Some("half") => Some(false),
            _ => None,
        },
        mtu: text("mtu").and_then(|s| s.parse().ok()),
        driver: fs::read_link(dir.join("device/driver"))
            .ok()
            .and_then(|p| Some(p.file_name()?.to_str()?.to_string())),
        addresses: Vec::new(),
        rx_bps: 0.0,
        tx_bps: 0.0,
        counters: Counters::default(),
    }
}

fn parse(text: &str) -> Vec<(String, Counters)> {
    let mut out: Vec<_> = text
        .lines()
        .filter_map(|l| {
            let (name, rest) = l.split_once(':')?;
            let f: Vec<u64> = rest
                .split_ascii_whitespace()
                .map_while(|v| v.parse().ok())
                .collect();
            let at = |i: usize| f.get(i).copied();
            Some((
                name.trim().to_string(),
                Counters {
                    rx_bytes: at(0)?,
                    rx_errors: at(2)?,
                    rx_dropped: at(3)?,
                    tx_bytes: at(8)?,
                    tx_errors: at(10)?,
                    tx_dropped: at(11)?,
                    carrier_lost: at(14)?,
                },
            ))
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

#[cfg(test)]
#[path = "links_tests.rs"]
mod tests;
