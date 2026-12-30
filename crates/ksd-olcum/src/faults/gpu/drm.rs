//! What the kernel's common part for graphics writes, and words the drivers
//! have in common.

use super::super::line::{Known, after};
use super::{Class, Level, Sign, Signal, Stage, Step};

/// Bit of `method`: the device came back without anybody's help.
const NO_HELP: u32 = 1;

pub(super) fn read(m: &str) -> Option<Sign<'_>> {
    if let Some((_, rest)) = m.split_once("device wedged") {
        return wedged(rest)
            .map(|recovered| Sign::new(Signal::Wedged { recovered }, Class::GpuDriver));
    }
    reset(m).map(|s| Sign::new(Signal::Full(s), Class::GpuDriver))
}

/// Up to 6.15 `, but recovered through reset` or `, needs recovery`, later
/// ` with method 0x1, no recovery needed`. The words count; the number only
/// where they changed once more.
fn wedged(rest: &str) -> Option<bool> {
    if rest.contains("no recovery needed") || rest.contains("recovered") {
        return Some(true);
    }
    if rest.contains("needs recovery") {
        return Some(false);
    }
    let number = after(rest, "method ").strip_prefix("0x")?;
    let methods = u32::from_str_radix(number, 16).ok().filter(|n| *n > 0)?;
    Some(methods == NO_HELP)
}

/// A reset of the chip in words no module of a maker knows.
fn reset(m: &str) -> Option<Stage> {
    let low = m.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| low.contains(w));
    // One engine is not the chip.
    if !has(&["reset", "recovery", "wedged"]) || has(&["engine"]) {
        return None;
    }
    let about = [
        "gpu ", "gpu(", "mode1", "mode2", "asic", "baco", "gt0", "gt1", "chip", "wedged",
    ];
    if !has(&about) {
        return None;
    }
    if has(&["succe", "reset done", "recovered"]) {
        Some(Stage::Worked)
    } else if has(&["fail", "wedged", "ret = -"]) {
        Some(Stage::Failed)
    } else if has(&["begin", "started", "resetting"]) {
        Some(Stage::Begun)
    } else if low.ends_with(" reset") || has(&["trying"]) {
        Some(Stage::Going)
    } else {
        None
    }
}

/// Signals that did not arrive in time.
pub(super) fn fence(m: &str) -> Option<Known<'_>> {
    // The work was done, but the card's message about it did not arrive.
    let step = if m.contains("Fence fallback timer expired") {
        Step::Seen
    } else if m.contains("ence wait timed out") || m.contains("ence timeout") {
        Step::Failed
    } else {
        return None;
    };
    Some((Class::GpuFence, Level::Warning, step, after(m, "on ring ")))
}

pub(super) fn other(m: &str) -> Option<Known<'_>> {
    let has = |words: &[&str]| words.iter().any(|w| m.contains(w));
    if let Some(f) = fence(m) {
        return Some(f);
    }
    if m.contains("VRAM is lost") {
        return Some((Class::GpuReset, Level::Serious, Step::Detail, ""));
    }
    if has(&[
        "page fault (",
        "PROTECTION_FAULT_STATUS",
        "mmu fault",
        "Unexpected fault",
    ]) {
        return Some((Class::GpuPageFault, Level::Warning, Step::Seen, ""));
    }
    let chip = [
        "firmware", "SMU", "PSP", "psp", "GuC", "HuC", "GSP", "DMUB", "dmub", "VBIOS",
    ];
    let wrong = has(&[
        "ailed",
        "rror",
        "timeout",
        "timed out",
        "not done with your previous",
    ]);
    if wrong && has(&chip) && !has(&["optional", "infoframe", "REG_WAIT"]) {
        return Some((Class::GpuFirmware, Level::Warning, Step::Seen, ""));
    }
    None
}
