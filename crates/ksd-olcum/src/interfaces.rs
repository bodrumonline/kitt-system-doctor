//! Traffic of the network interfaces, from the kernel's one-file summary.

use std::collections::HashMap;
use std::fs;
use std::time::Instant;

use crate::reading::Why;
use crate::system::NetInfo;

/// Only interfaces with real outbound connectivity: Ethernet, Wi-Fi, mobile
/// broadband and tethering. Leaves out loopback, container and VM bridges and
/// VPN tunnels, whose traffic also crosses one of these.
const RELEVANT: &[&str] = &["en", "eth", "wl", "ww", "usb", "rndis"];

#[derive(Default)]
pub struct Interfaces {
    before: HashMap<String, (u64, u64)>,
    at: Option<Instant>,
}

impl Interfaces {
    /// Rates since the previous call; zero in the first one.
    pub fn collect(&mut self) -> Vec<NetInfo> {
        let text = fs::read_to_string("/proc/net/dev").unwrap_or_default();
        let now = Instant::now();
        let secs = self
            .at
            .replace(now)
            .map_or(0.0, |t| now.duration_since(t).as_secs_f64());
        self.rates(&text, secs, |name| {
            fs::read_to_string(format!("/sys/class/net/{name}/address"))
                .map(|s| s.trim().to_string())
                .unwrap_or_default()
        })
    }

    fn rates(&mut self, text: &str, secs: f64, mac: impl Fn(&str) -> String) -> Vec<NetInfo> {
        let found = parse(text);
        let out = found
            .iter()
            .map(|(name, (rx, tx))| {
                // An interface that just appeared has no earlier value.
                let (rx0, tx0) = self.before.get(name).copied().unwrap_or((*rx, *tx));
                let bps = |now: u64, before: u64| {
                    if secs > 0.0 {
                        now.saturating_sub(before) as f64 / secs
                    } else {
                        0.0
                    }
                };
                NetInfo {
                    name: name.clone(),
                    rx_bps: bps(*rx, rx0),
                    tx_bps: bps(*tx, tx0),
                    rx_total: *rx,
                    tx_total: *tx,
                    mac: mac(name),
                    wifi: None,
                }
            })
            .collect();
        self.before = found.into_iter().collect();
        out
    }
}

/// Received and sent bytes of any one interface. `/proc/net` always shows the
/// network this process is in; `/sys` may belong to another one.
pub fn bytes(name: &str) -> Result<(u64, u64), Why> {
    let text = fs::read_to_string("/proc/net/dev").map_err(|e| Why::from(&e))?;
    all(&text)
        .find(|(n, _)| *n == name)
        .map(|(_, b)| b)
        .ok_or(Why::NotReported)
}

/// The real interfaces, sorted by name.
fn parse(text: &str) -> Vec<(String, (u64, u64))> {
    let mut out: Vec<_> = all(text)
        .filter(|(name, _)| RELEVANT.iter().any(|p| name.starts_with(p)))
        .map(|(name, bytes)| (name.to_string(), bytes))
        .collect();
    out.sort();
    out
}

fn all(text: &str) -> impl Iterator<Item = (&str, (u64, u64))> {
    text.lines().filter_map(|l| {
        let (name, counters) = l.split_once(':')?;
        let mut f = counters.split_ascii_whitespace();
        let rx = f.next()?.parse().ok()?;
        let tx = f.nth(7)?.parse().ok()?;
        Some((name.trim(), (rx, tx)))
    })
}

#[cfg(test)]
#[path = "interfaces_tests.rs"]
mod tests;
