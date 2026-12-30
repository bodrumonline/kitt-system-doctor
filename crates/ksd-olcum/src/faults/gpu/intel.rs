//! `i915` and `xe`. `i915` writes that it resets, never that it worked.

use super::super::line::after;
use super::{Class, Sign, Signal, Stage, named};

pub(super) fn read<'a>(driver: &str, m: &'a str) -> Option<Sign<'a>> {
    match driver {
        "xe" => xe(m),
        _ => i915(m),
    }
}

fn sign<'a>(s: Signal) -> Sign<'a> {
    Sign::new(s, Class::GpuDriver)
}

/// `[drm] GPU HANG: ecode …` without driver and address.
pub(super) fn nameless(m: &str) -> Option<Sign<'_>> {
    m.contains("GPU HANG").then(|| hang(m))
}

/// `GPU HANG: ecode 12:1:85dffffb, in NAME [PID]`, in older kernels with more
/// words after it.
fn hang(m: &str) -> Sign<'_> {
    let program = m.split_once(", in ").and_then(|(_, r)| {
        let end = r.find(']').map_or(r.len(), |i| i + 1);
        named(&r[..end])
    });
    sign(Signal::Timeout).by(program)
}

fn i915(m: &str) -> Option<Sign<'_>> {
    if m.contains("GPU HANG") {
        return Some(hang(m));
    }
    if let Some((head, _)) = m.split_once(" context reset due to GPU hang") {
        let name = head.rsplit_once("] ").map_or(head, |(_, n)| n);
        return Some(sign(Signal::Note).by(named(name)));
    }
    // `Resetting chip for REASON`, `Resetting rcs0 for REASON`.
    let what = after(m, "Resetting ");
    if what == "chip" {
        return Some(sign(Signal::Full(Stage::Begun)).unit(part(m)));
    }
    let numbered = |p: &str| {
        (what.strip_prefix(p))
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    };
    (["rcs", "bcs", "vcs", "vecs", "ccs"]
        .into_iter()
        .any(numbered))
    .then(|| sign(Signal::Engine(Stage::Begun)).unit(what).part(what))
}

fn xe(m: &str) -> Option<Sign<'_>> {
    let unit = part(m);
    if m.contains("Timedout job") {
        let program = m.rsplit_once(" in ").and_then(|(_, r)| named(r));
        return Some(sign(Signal::Timeout).unit(unit).by(program));
    }
    if m.contains("declared device") && m.contains("wedged") {
        return Some(sign(Signal::Wedged { recovered: false }));
    }
    if unit.is_empty() {
        return None;
    }
    // Only what stands directly behind `GT0: ` is about the chip;
    // `GT0: GuC PC reset failed` is not.
    let (_, rest) = m.split_once(unit)?;
    let rest = rest.trim_start_matches(": ");
    let stage = if rest.starts_with("reset started") {
        Stage::Begun
    } else if rest.starts_with("reset done") {
        Stage::Worked
    } else if rest.starts_with("reset failed") {
        Stage::Failed
    } else if rest.starts_with("trying reset") || rest.starts_with("reset queued") {
        Stage::Going
    } else {
        return None;
    };
    Some(sign(Signal::Full(stage)).unit(unit))
}

/// `Tile0: GT0`, or `GT0` where the kernel names no tile.
fn part(m: &str) -> &str {
    let Some(gt) = m.find("GT") else { return "" };
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let number = digits(&m[gt + 2..]);
    if number == 0 || !m[gt + 2 + number..].starts_with(':') {
        return "";
    }
    let head = &m[..gt];
    let tile = head.rfind("Tile").filter(|t| {
        let rest = &head[t + 4..];
        &rest[digits(rest)..] == ": "
    });
    &m[tile.unwrap_or(gt)..gt + 2 + number]
}
