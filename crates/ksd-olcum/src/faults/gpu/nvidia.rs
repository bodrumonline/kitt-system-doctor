//! NVIDIA's own driver and `nouveau`. The numbers are from NVIDIA's list of Xid
//! errors. Neither driver is known to write that a reset worked.

use super::super::line::after;
use super::{Class, Sign, Signal, program};

fn sign<'a>(s: Signal) -> Sign<'a> {
    Sign::new(s, Class::GpuDriver)
}

/// `NVRM: Xid (PCI:0000:01:00): 109, pid=1, name=x, …`, also with
/// `GPU-I:…` behind the address: number and what follows it.
fn xid(m: &str) -> Option<(&str, &str)> {
    let (_, rest) = m.split_once("Xid (")?;
    let (_, rest) = rest.split_once("): ")?;
    let end = rest.find(|c: char| !c.is_ascii_digit());
    let (number, rest) = rest.split_at(end.unwrap_or(rest.len()));
    (!number.is_empty()).then_some((number, rest))
}

fn meaning(number: &str, rest: &str) -> Option<Signal> {
    Some(match number {
        // Work on the card that did not end in time.
        "8" | "109" => Signal::Timeout,
        "13" | "31" | "43" => Signal::Program,
        // The channel is cleaned up after an error told before.
        "45" => Signal::Note,
        // Memory, the link to other cards, the card's own controller.
        "48" | "74" | "95" | "119" | "120" => Signal::Trouble,
        "79" => Signal::Lost,
        "154" => action(rest)?,
        _ => return None,
    })
}

/// `GPU recovery action changed from 0x0 (None) to 0x2 (OS Reboot)`
fn action(rest: &str) -> Option<Signal> {
    match after(rest, " to ") {
        "0x0" => Some(Signal::Note),
        // Reset of the function, restart, reset after draining, reset of the
        // bus, restart of the machine.
        "0x1" | "0x2" | "0x4" | "0x6" | "0x7" => Some(Signal::Needs),
        // The others concern the link to other cards.
        _ => None,
    }
}

pub(super) fn closed(m: &str) -> Option<Sign<'_>> {
    if let Some((number, rest)) = xid(m) {
        let by = rest.split_once("pid=").and_then(|(_, r)| {
            let (pid, r) = r.split_once(", name=")?;
            program(r.split(',').next()?, pid)
        });
        return meaning(number, rest).map(|s| sign(s).part(number).by(by));
    }
    m.contains("fallen off the bus").then(|| sign(Signal::Lost))
}

/// `NAME[PID]: job timeout, channel 5 killed!`
pub(super) fn nouveau(m: &str) -> Option<Sign<'_>> {
    let (head, _) = m.split_once(": job timeout, channel")?;
    let name = head.rsplit_once(": ").map_or(head, |(_, n)| n);
    Some(sign(Signal::Timeout).by(super::named(name)))
}

pub(super) fn unknown_code(m: &str) -> bool {
    m.starts_with("NVRM") && xid(m).is_some_and(|(n, rest)| meaning(n, rest).is_none())
}
