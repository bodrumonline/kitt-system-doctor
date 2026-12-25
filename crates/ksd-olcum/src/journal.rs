//! Hardware, driver and shutdown records in the system journal.
//!
//! Only what the kernel wrote is reported. A record says what happened, not
//! which part is broken.

use std::fs;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::reading::Why;
use crate::run;

const LIMIT: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Boot,
    /// The system ended itself in order.
    ShutdownBegun,
    UsbGone,
    UsbFound,
    UsbError,
    /// A mouse was set up; `device` is its USB port, `text` its name.
    MouseFound,
    DiskError,
    FilesystemError,
    GpuFault,
    /// Reported by the processor or a PCIe device itself.
    HardwareError,
    /// The kernel noticed a processor or task that made no progress.
    Lockup,
    OutOfMemory,
    Overheated,
    /// The access point ended the connection, with its reason code.
    WifiDropped(u16),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    /// Seconds since 1970.
    pub at: f64,
    pub kind: Kind,
    /// USB port, disk or other device name; empty when the record has none.
    pub device: String,
    pub text: String,
}

pub fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

/// Seconds since 1970 of a local time of day: today, or yesterday when that
/// time is still to come.
pub fn at_local(hour: u32, minute: u32) -> Option<f64> {
    if hour > 23 || minute > 59 {
        return None;
    }
    let mut now: libc::time_t = 0;
    // SAFETY: `time` and `localtime_r` only write to the given locals, and an
    // all-zero `tm` is a valid value.
    let mut t = unsafe {
        libc::time(&mut now);
        let mut t: libc::tm = std::mem::zeroed();
        libc::localtime_r(&now, &mut t);
        t
    };
    if (hour as i32, minute as i32) > (t.tm_hour, t.tm_min) {
        t.tm_mday -= 1;
    }
    (t.tm_hour, t.tm_min, t.tm_sec, t.tm_isdst) = (hour as i32, minute as i32, 0, -1);
    // SAFETY: `mktime` normalizes the day and reads only `t`.
    let secs = unsafe { libc::mktime(&mut t) };
    (secs != -1).then_some(secs as f64)
}

/// "19:40-19:51" in local time; the last minute belongs to the period.
pub fn parse_period(s: &str) -> Option<(f64, f64)> {
    let time = |s: &str| {
        let (h, m) = s.trim().split_once(':')?;
        at_local(h.parse().ok()?, m.parse().ok()?)
    };
    let (from, to) = s.split_once('-')?;
    let (mut from, to) = (time(from)?, time(to)?);
    if from > to {
        from -= 86_400.0;
    }
    Some((from, to + 60.0))
}

/// Recognized records between two points in time, oldest first.
pub fn events(since: f64, until: f64) -> Result<Vec<Event>, Why> {
    let text = read(
        &[
            "_TRANSPORT=kernel",
            "+",
            "SYSLOG_IDENTIFIER=systemd-journald",
            "+",
            "SYSLOG_IDENTIFIER=systemd-oomd",
        ],
        since,
        until,
    )?;
    if text.trim().is_empty() {
        return if kernel_hidden() {
            Err(Why::PermissionDenied)
        } else {
            Ok(vec![])
        };
    }
    Ok(parse(&text))
}

/// What the machine was doing in a period, judged by all of its records.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Activity {
    pub records: usize,
    pub programs: usize,
    /// Longest time without any record, in seconds.
    pub longest_gap: f64,
}

pub fn activity(since: f64, until: f64) -> Result<Activity, Why> {
    read(&[], since, until).map(|s| parse_activity(&s, since, until))
}

fn read(matches: &[&str], since: f64, until: f64) -> Result<String, Why> {
    let span = span(since, until, now());
    let mut args = vec!["-o", "short-unix"];
    args.extend(span.iter().map(String::as_str));
    args.extend(matches);
    query(&args)
}

/// `journalctl` finds nothing before `--until` once the clock was set back,
/// so a period that lasts until now goes without it.
fn span(since: f64, until: f64, now: f64) -> Vec<String> {
    let mut out = vec![format!("--since=@{since:.0}")];
    if until < now - 2.0 {
        out.push(format!("--until=@{until:.0}"));
    }
    out
}

/// An unprivileged user outside the `adm` group sees no kernel records at all;
/// even a quiet kernel writes some during start.
pub(crate) fn kernel_hidden() -> bool {
    query(&["-n", "1", "_TRANSPORT=kernel"]).is_ok_and(|s| s.trim().is_empty())
}

pub(crate) fn query(args: &[&str]) -> Result<String, Why> {
    let all: Vec<&str> = ["--no-pager", "-q"].iter().chain(args).copied().collect();
    run::output("journalctl", &all, LIMIT).map_err(|why| {
        // journalctl ends with an error when it may open none of the files.
        if why == Why::ReadFailed && closed(&["/var/log/journal", "/run/log/journal"]) {
            Why::PermissionDenied
        } else {
            why
        }
    })
}

/// Whether there is a system log below `roots` that this user may not open.
fn closed(roots: &[&str]) -> bool {
    let logs: Vec<_> = roots
        .iter()
        .filter_map(|r| fs::read_dir(r).ok())
        .flatten()
        .flatten()
        .map(|machine| fs::File::open(machine.path().join("system.journal")))
        .collect();
    let denied = |e: &std::io::Error| e.kind() == std::io::ErrorKind::PermissionDenied;
    !logs.iter().any(Result::is_ok) && logs.iter().any(|l| l.as_ref().is_err_and(denied))
}

/// `(time, program, message)` of a `short-unix` line.
fn fields(line: &str) -> Option<(f64, &str, &str)> {
    let (at, rest) = line.split_once(' ')?;
    let (_host, rest) = rest.split_once(' ')?;
    let (source, message) = rest.split_once(": ")?;
    let program = source.split('[').next().unwrap_or(source);
    Some((at.parse().ok()?, program, message))
}

fn parse_activity(text: &str, since: f64, until: f64) -> Activity {
    let mut programs = std::collections::HashSet::new();
    let mut last = since;
    let mut out = Activity::default();
    for (at, program, _) in text.lines().filter_map(fields) {
        out.records += 1;
        out.longest_gap = out.longest_gap.max(at - last);
        last = at;
        programs.insert(program);
    }
    out.longest_gap = out.longest_gap.max(until - last);
    out.programs = programs.len();
    out
}

pub fn parse(text: &str) -> Vec<Event> {
    text.lines()
        .filter_map(|l| {
            let (at, program, message) = fields(l)?;
            let (kind, device, text) = match program {
                "kernel" => kernel(message)?,
                // Either line can be missing: the journal closes meanwhile.
                "systemd-shutdown" => (Kind::ShutdownBegun, "", message),
                "systemd-journald" if message.contains("PID 1 (systemd-shutdow") => {
                    (Kind::ShutdownBegun, "", message)
                }
                "systemd-oomd" if message.starts_with("Killed ") => {
                    (Kind::OutOfMemory, "", message)
                }
                _ => return None,
            };
            Some(Event {
                at,
                kind,
                device: device.to_string(),
                text: text.trim().to_string(),
            })
        })
        .collect()
}

/// Kind, device and text of a message of the kernel, when it is a known one.
pub fn kernel(m: &str) -> Option<(Kind, &str, &str)> {
    let has = |words: &[&str]| words.iter().any(|w| m.contains(w));
    if m.starts_with("Linux version ") {
        return Some((Kind::Boot, "", m));
    }
    if let Some((head, rest)) = m.strip_prefix("usb ").and_then(|r| r.split_once(": ")) {
        // Hub messages name the port as `5-2-port2`.
        let port = head.split("-port").next().unwrap_or(head);
        return if rest.starts_with("USB disconnect") {
            Some((Kind::UsbGone, port, rest))
        } else if let Some(product) = rest.strip_prefix("Product: ") {
            Some((Kind::UsbFound, port, product))
        } else if [
            "device descriptor read",
            "device not accepting address",
            "unable to enumerate",
            "can't set config",
            "over-current",
            "Cannot enable",
        ]
        .iter()
        .any(|w| rest.contains(w))
        {
            Some((Kind::UsbError, port, rest))
        } else {
            None
        };
    }
    if m.starts_with("hid-generic ") && m.contains(" Mouse [") {
        let name = m.split_once(" Mouse [")?.1.split_once(']')?.0;
        // `usb-0000:0d:00.0-2.4/input0`: controller, then the port on it.
        let port = m.rsplit_once(" on usb-")?.1.split('/').next()?;
        return Some((Kind::MouseFound, port.rsplit('-').next()?, name));
    }
    let device = m.split([':', ' ']).next().unwrap_or("");
    if m.contains(": deauthenticated from") || m.contains(": disassociated from") {
        let code = m.split_once("Reason: ")?.1;
        let code = code
            .split(|c: char| !c.is_ascii_digit())
            .next()?
            .parse()
            .ok()?;
        return Some((
            Kind::WifiDropped(code),
            device,
            m.rsplit_once("Reason: ")?.1.trim_end_matches(')'),
        ));
    }
    let kind = if has(&["xhci_hcd"]) && has(&["died", "not responding", "HC halted"]) {
        Kind::UsbError
    } else if has(&[
        "soft lockup",
        "hard LOCKUP",
        "blocked for more than",
        "detected stalls",
        "self-detected stall",
    ]) {
        Kind::Lockup
    } else if has(&[
        "Out of memory: Killed",
        "Memory cgroup out of memory: Killed",
    ]) {
        Kind::OutOfMemory
    } else if has(&[
        "[Hardware Error]",
        "Machine check events logged",
        "Uncorrected",
        "Uncorrectable",
    ]) || (m.contains("AER:") && m.contains("error"))
    {
        Kind::HardwareError
    } else if m.contains("amdgpu") && m.contains("ring ") && m.contains("timeout")
        || has(&["GPU reset begin", "GPU HANG", "NVRM: Xid"])
    {
        Kind::GpuFault
    } else if has(&[
        "EXT4-fs error",
        "Remounting filesystem read-only",
        "BTRFS error",
        "BTRFS critical",
        "XFS (",
    ]) && has(&["error", "read-only", "critical", "orruption"])
    {
        Kind::FilesystemError
    } else if has(&[
        "I/O error, dev",
        "critical medium error",
        "controller is down",
        "failed command:",
    ]) || (m.contains("nvme") && has(&["timeout", "resetting controller"]))
    {
        Kind::DiskError
    } else if has(&[
        "temperature above threshold",
        "critical temperature reached",
        "CPU clock throttled",
    ]) {
        Kind::Overheated
    } else {
        return None;
    };
    Some((kind, device, m))
}

#[cfg(test)]
#[path = "journal_tests.rs"]
mod tests;
