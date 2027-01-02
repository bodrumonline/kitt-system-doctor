//! One message of the kernel: is it about a fault of a device or driver, of
//! which kind, and how did it end. Messages a healthy start writes are none.

use super::{Class, Level, Step, gpu};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line<'a> {
    pub class: Class,
    pub level: Level,
    pub step: Step,
    /// PCI address as written, e.g. `0000:03:00.0`; empty when none is named.
    pub bdf: &'a str,
    /// Empty when the message does not tell.
    pub driver: &'a str,
    /// Ring, connector, disk, task or function inside the device.
    pub part: &'a str,
}

const GPU: [&str; 8] = [
    "amdgpu",
    "radeon",
    "i915",
    "xe",
    "nouveau",
    "nvidia",
    "NVRM",
    "nvidia-modeset",
];

/// `0000:0d:00.0`, also `0000:0d:00` as NVIDIA's driver writes it.
pub fn bdf(m: &str) -> Option<&str> {
    m.split(|c: char| !(c.is_ascii_hexdigit() || c == ':' || c == '.'))
        .map(|w| w.trim_matches([':', '.']))
        .find(|w| {
            let mut p = w.split([':', '.']).map(str::len);
            let start = [p.next(), p.next(), p.next()] == [Some(4), Some(2), Some(2)];
            let dots = w.matches('.').count();
            start && matches!((p.next(), dots), (None, 0) | (Some(1), 1)) && p.next().is_none()
        })
}

/// The word that follows `mark`.
pub(super) fn after<'a>(m: &'a str, mark: &str) -> &'a str {
    m.split_once(mark)
        .and_then(|(_, r)| {
            r.split([' ', ',', ':', ';', '(', ')', ']'])
                .find(|w| !w.is_empty())
        })
        .unwrap_or("")
}

/// `… [amdgpu]` or `[drm:function [amdgpu]]`.
fn module(m: &str) -> &str {
    m.split_once(" [")
        .and_then(|(_, r)| r.split_once(']'))
        .map(|(n, _)| n)
        .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
        .unwrap_or("")
}

/// Whether a driver of a graphics card can have written this.
pub(super) fn graphics(m: &str) -> bool {
    let first = m.split([' ', ':']).next().unwrap_or("");
    GPU.contains(&first) || first.starts_with("[drm")
}

/// Address and driver as the message names them; empty where it does not.
pub fn source(m: &str) -> (&str, &str) {
    let first = m.split([' ', ':']).next().unwrap_or("");
    let bdf = bdf(m).unwrap_or("");
    let module = module(m);
    let driver = if GPU.contains(&first) {
        first
    } else if GPU.contains(&module) {
        module
    } else if first.starts_with(|c: char| c.is_ascii_lowercase()) && !bdf.is_empty() {
        first
    } else {
        ""
    };
    (bdf, driver)
}

pub fn line(m: &str) -> Option<Line<'_>> {
    use Class::*;
    use Level::*;
    use Step::*;
    let has = |words: &[&str]| words.iter().any(|w| m.contains(w));
    let first = m.split([' ', ':']).next().unwrap_or("");
    let (bdf, driver) = source(m);
    let found = |class, level, step, part| {
        Some(Line {
            class,
            level,
            step,
            bdf,
            driver,
            part,
        })
    };

    if has(&["Kernel panic - not syncing"]) {
        return found(Panic, Critical, Seen, "");
    }
    if m.starts_with("BUG: ") && !has(&["soft lockup", "workqueue lockup"])
        || m.starts_with("Oops: ")
        || m.starts_with("kernel BUG at ")
        || m.starts_with("general protection fault")
        || m.starts_with("Internal error: Oops")
    {
        return found(Oops, Serious, Seen, "");
    }
    if has(&[
        "soft lockup",
        "workqueue lockup",
        "hard LOCKUP",
        "detected stalls",
        "self-detected stall",
    ]) {
        // `… stuck for 26s! [name:1234]`
        let task = m.rsplit_once('[').and_then(|(_, r)| r.split_once(':'));
        return found(Lockup, Serious, Seen, task.map_or("", |(n, _)| n));
    }
    if m.contains("blocked for more than") {
        return found(Lockup, Serious, Seen, after(m, "task "));
    }

    // `pci_dev_wait` in the kernel; the wait doubles each time.
    if m.contains(": not ready ") && m.contains("ms after ") {
        let step = if m.contains("giving up") {
            Failed
        } else {
            Waiting
        };
        let level = if step == Failed { Serious } else { Warning };
        return found(PcieResume, level, step, "");
    }
    if m.contains(": ready ") && m.contains("ms after ") {
        return found(PcieResume, Warning, Recovered, "");
    }
    if has(&["change power state from ", "refused to change power state"]) {
        return found(PcieResume, Serious, Failed, "");
    }
    if m.contains("retraining failed") {
        return found(PcieLink, Serious, Failed, "");
    }
    if m.contains("retraining non-functional downstream link") {
        return found(PcieLink, Warning, Seen, "");
    }

    let aer = m.contains("AER:") || m.contains("PCIe Bus Error");
    if aer && has(&["rror", "recover"]) {
        let (level, step) = if m.contains("recovery successful") {
            (Warning, Recovered)
        } else if has(&["recovery failed", "can't recover"]) {
            (Serious, Failed)
        } else if m.contains("(Fatal)") {
            (Critical, Seen)
        } else if has(&["Uncorrect", "Fatal", "uncorrect"]) {
            (Serious, Seen)
        } else if has(&["Correct", "correct"]) {
            (Note, Recovered)
        } else {
            (Warning, Seen)
        };
        return found(PcieError, level, step, "");
    }
    if m.contains("DPC: containment event") {
        return found(PcieError, Serious, Seen, "");
    }
    if m.starts_with("EDAC ") && has(&[" CE ", " UE "]) {
        return if m.contains(" UE ") {
            found(MemoryError, Serious, Seen, "")
        } else {
            found(MemoryError, Warning, Recovered, "")
        };
    }
    if has(&["[Hardware Error]", "Machine check events logged"]) {
        // Of the many lines of one report only these tell how bad it was.
        return if has(&["ncorrected", "Fatal", "fatal", "ncorrectable"])
            || uncorrected(m) == Some(true)
        {
            found(Machine, Serious, Seen, "")
        } else if has(&["orrected"]) || uncorrected(m) == Some(false) {
            found(Machine, Note, Recovered, "")
        } else {
            found(Machine, Note, Detail, "")
        };
    }
    if has(&["Uncorrected", "Uncorrectable"]) && !m.contains("dev ") {
        return found(Machine, Serious, Seen, "");
    }

    if first == "nvme" {
        let disk = m.split([' ', ':']).nth(1).unwrap_or("");
        let part = if disk.starts_with("nvme") { disk } else { "" };
        if has(&[
            "Removing after probe failure",
            "Disabling device after reset failure",
            "Device not ready",
            "Reset failure",
        ]) {
            return found(Nvme, Serious, Failed, part);
        }
        if has(&[
            "controller is down",
            "resetting controller",
            "reset controller",
        ]) {
            return found(Nvme, Serious, Seen, part);
        }
        if has(&["timeout"]) {
            return found(Nvme, Warning, Seen, part);
        }
        return None;
    }
    if first == "thunderbolt" || m.starts_with("usb4") {
        return has(&["fail", "timeout", "timed out", "error", "not responding"])
            .then(|| found(Usb4, Warning, Seen, ""))
            .flatten();
    }

    if let Some(name) = m.strip_prefix("workqueue: ")
        && m.contains(" hogged CPU for ")
    {
        return found(Worker, Note, Seen, name.split(' ').next().unwrap_or(""));
    }
    let graphics = GPU.contains(&driver);
    if graphics || driver.is_empty() {
        let own = gpu::read(driver, m).and_then(|s| s.known());
        if let Some(l) = own.or_else(|| graphics.then(|| gpu::other(m)).flatten()) {
            return found(l.0, l.1, l.2, l.3);
        }
    }
    if (graphics || has(&["[drm"]))
        && let Some(l) = display(m, &has)
    {
        return found(l.0, l.1, l.2, l.3);
    }

    if m.starts_with("ACPI") && has(&["Error:", "Error (bug)", "BIOS Error"]) {
        return found(Acpi, Note, Seen, "");
    }
    if m.starts_with("ACPI") && m.contains("transition") && has(&["ailed", "annot"]) {
        return found(Acpi, Warning, Undone, "");
    }
    if has(&["failed to resume", "failed to suspend"])
        || m.contains("dpm_run_callback()") && m.contains("returns -")
    {
        return found(RuntimePm, Warning, Undone, "");
    }
    if m.contains("untime PM usage count underflow") {
        return found(RuntimePm, Warning, Seen, "");
    }
    None
}

/// Bit 61 of the status register: `… Machine Check: 0 Bank 5: bea0000000000108`.
fn uncorrected(m: &str) -> Option<bool> {
    let (_, rest) = m.split_once(" Bank ")?;
    let status = rest.split_once(": ")?.1.split(' ').next()?;
    (status.len() == 16).then_some(())?;
    Some(u64::from_str_radix(status, 16).ok()? >> 61 & 1 == 1)
}

/// Class, level, step and part.
pub(super) type Known<'a> = (Class, Level, Step, &'a str);

fn display<'a>(m: &'a str, has: &dyn Fn(&[&str]) -> bool) -> Option<Known<'a>> {
    use Class::*;
    use Level::*;
    use Step::*;
    if m.contains("REG_WAIT timeout") {
        let place = m.split_once(" - ").map_or("", |(_, r)| after(r, ""));
        return Some((Display, Note, Seen, place));
    }
    if has(&[
        "flip_done",
        "commit wait",
        "vblank wait",
        "hw_done",
        "FIFO underrun",
    ]) && has(&["timed out", "timeout", "underrun"])
    {
        return Some((Display, Warning, Seen, ""));
    }
    let connector = after(m, "connector ");
    if m.contains("infoframe") && has(&["ailed", "rror"])
        || has(&[
            "ink training failed",
            "ink training timeout",
            "failed to train",
        ])
        || m.contains("AUX") && has(&["timeout", "timed out", "ailed"])
        || m.contains("EDID") && has(&["nvalid", "orrupt", "ailed", "bad"])
    {
        return Some((DisplayLink, Note, Seen, connector));
    }
    None
}

#[cfg(test)]
#[path = "line_tests.rs"]
mod tests;
