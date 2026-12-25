//! What a disk says about its own condition.
//!
//! Asking the drive itself needs administrator rights. UDisks2, which every
//! desktop runs, asks it anyway and passes the answer on; it is never started
//! for this.

use std::collections::HashMap;
use std::time::Duration;

use crate::reading::Why;
use crate::run;

const LIMIT: Duration = Duration::from_secs(5);
const SERVICE: &str = "org.freedesktop.UDisks2";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Health {
    /// The drive itself reports a failure or a critical state.
    pub failing: Option<bool>,
    /// Share of the rated life that is used, may exceed 100.
    pub used_pct: Option<u32>,
    pub spare_pct: Option<u32>,
    pub spare_limit_pct: Option<u32>,
    /// Data the drive could not read back or store.
    pub media_errors: Option<u64>,
    pub bad_sectors: Option<u64>,
    /// Entries in the drive's log; most are refused commands, not damage.
    pub log_entries: Option<u64>,
    pub hours: Option<u64>,
    pub starts: Option<u64>,
    /// Power lost without notice.
    pub unsafe_stops: Option<u64>,
    pub read: Option<u64>,
    pub written: Option<u64>,
    /// Minutes above the drive's own warning and critical temperature.
    pub warm_minutes: Option<u64>,
    pub critical_minutes: Option<u64>,
    /// When UDisks2 asked the drive, in seconds since 1970.
    pub asked: Option<u64>,
}

/// `disk` is the kernel name, e.g. `nvme0n1`.
pub fn read(disk: &str) -> Result<Health, Why> {
    let block = format!("/org/freedesktop/UDisks2/block_devices/{}", encode(disk));
    let drive = get(&block, "org.freedesktop.UDisks2.Block", &["Drive"])?;
    let drive = drive.trim().strip_prefix("o ").ok_or(Why::ReadFailed)?;
    let drive = drive.trim_matches('"');
    if drive == "/" {
        return Err(Why::NotReported);
    }
    // UDisks2 has answered by now. A drive it offers neither set of values for,
    // such as the disk of a virtual machine, has none.
    nvme(drive)
        .or_else(|_| ata(drive))
        .map_err(|why| match why {
            Why::ReadFailed => Why::NotReported,
            other => other,
        })
}

/// UDisks2 writes characters that object paths do not allow as `_XX`.
fn encode(name: &str) -> String {
    name.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() {
                (b as char).to_string()
            } else {
                format!("_{b:02x}")
            }
        })
        .collect()
}

fn get(path: &str, interface: &str, names: &[&str]) -> Result<String, Why> {
    let mut args = vec!["--system", "--auto-start=no", "get-property", SERVICE];
    args.extend([path, interface]);
    args.extend(names);
    run::output("busctl", &args, LIMIT)
}

fn nvme(drive: &str) -> Result<Health, Why> {
    let interface = "org.freedesktop.UDisks2.NVMe.Controller";
    let state = get(
        drive,
        interface,
        &["SmartUpdated", "SmartCriticalWarning", "SmartPowerOnHours"],
    )?;
    let args = [
        "--system",
        "--auto-start=no",
        "call",
        SERVICE,
        drive,
        interface,
        "SmartGetAttributes",
        "a{sv}",
        "0",
    ];
    let table = run::output("busctl", &args, LIMIT).unwrap_or_default();
    parse_nvme(&state, &table)
}

/// Values of a printed `a{sv}` that are plain numbers: `"name" t 5`.
fn numbers(table: &str) -> HashMap<&str, u64> {
    let words: Vec<&str> = table.split_whitespace().collect();
    words
        .windows(3)
        .filter_map(|w| {
            let name = w[0].strip_prefix('"')?.strip_suffix('"')?;
            let plain = matches!(w[1], "y" | "q" | "u" | "t" | "i" | "x" | "n");
            Some((name, w[2].parse().ok().filter(|_| plain)?))
        })
        .collect()
}

fn parse_nvme(state: &str, table: &str) -> Result<Health, Why> {
    let mut lines = state.lines();
    let mut value = || lines.next()?.split_once(' ').map(|(_, v)| v.trim());
    let asked = value().and_then(|v| v.parse::<u64>().ok());
    // `as N "a" "b"`: names of the critical states, usually none.
    let warnings = value().and_then(|v| v.split(' ').next()?.parse::<u32>().ok());
    let hours = value().and_then(|v| v.parse().ok());
    if asked.is_none_or(|t| t == 0) {
        return Err(Why::NotReported);
    }
    let n = numbers(table);
    let get = |k: &str| n.get(k).copied();
    Ok(Health {
        failing: warnings.map(|w| w > 0),
        used_pct: get("percent_used").map(|v| v as u32),
        spare_pct: get("avail_spare").map(|v| v as u32),
        spare_limit_pct: get("spare_thresh").map(|v| v as u32),
        media_errors: get("media_errors"),
        bad_sectors: None,
        log_entries: get("num_err_log_entries"),
        hours,
        starts: get("power_cycles"),
        unsafe_stops: get("unsafe_shutdowns"),
        read: get("total_data_read"),
        written: get("total_data_written"),
        warm_minutes: get("warning_temp_time"),
        critical_minutes: get("critical_temp_time"),
        asked,
    })
}

fn ata(drive: &str) -> Result<Health, Why> {
    parse_ata(&get(
        drive,
        "org.freedesktop.UDisks2.Drive.Ata",
        &[
            "SmartEnabled",
            "SmartUpdated",
            "SmartFailing",
            "SmartPowerOnSeconds",
            "SmartNumBadSectors",
        ],
    )?)
}

fn parse_ata(text: &str) -> Result<Health, Why> {
    let mut lines = text.lines();
    let mut value = || lines.next()?.split_once(' ').map(|(_, v)| v.trim());
    let enabled = value() == Some("true");
    let asked = value().and_then(|v| v.parse::<u64>().ok());
    if !enabled || asked.is_none_or(|t| t == 0) {
        return Err(Why::NotReported);
    }
    Ok(Health {
        failing: value().map(|v| v == "true"),
        hours: value()
            .and_then(|v| v.parse::<u64>().ok())
            .map(|s| s / 3600)
            .filter(|h| *h > 0),
        // -1: the drive does not say.
        bad_sectors: value().and_then(|v| v.parse().ok()),
        asked,
        ..Default::default()
    })
}

#[cfg(test)]
#[path = "health_tests.rs"]
mod tests;
