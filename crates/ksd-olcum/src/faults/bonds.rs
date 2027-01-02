//! Which crashes belong to which hang of the graphics, and how far the records
//! carry that. A bond says which process it was. It never says that the
//! graphics made it crash: a program that crashes can as well hang the card.

use super::limits::RELATED;
use super::{Boot, Fault, gpu};
use crate::crashes::same_name;
use crate::records::{Note, Record};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Bond {
    /// Only close in time, before or after. No proof of anything.
    Near,
    /// Number and program are those the kernel named with the hang before the
    /// crash, but nothing tells when the process began: the number may have
    /// been given out again.
    Likely,
    /// The same, and the process ran before the hang already.
    Confirmed,
}

/// A crash beside a hang of the graphics in the same start of the computer.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub boot: String,
    /// Of the crash, in seconds since 1970 and since the start.
    pub at: f64,
    pub up: f64,
    pub program: String,
    pub signal: String,
    pub pid: u32,
    /// Id of the fault, and which of its events.
    pub fault: String,
    pub event: usize,
    /// Seconds from the hang to the crash; below zero when it came before.
    pub after: f64,
    pub bond: Bond,
}

struct Hang<'a> {
    fault: &'a Fault,
    act: &'a gpu::Act,
}

/// The bonds of every crash in `records`. One without a bond has none here.
/// A process the kernel named with one card is not also "near" another.
pub(super) fn find(records: &[Record], all: &[Fault], boots: &[Boot]) -> Vec<Link> {
    let mut hangs: Vec<Hang> = Vec::new();
    for fault in all.iter().filter(|f| f.part_of.is_none()) {
        let acts = fault.gpu.iter().flat_map(|g| &g.acts);
        for act in acts.filter(|a| a.deed.hangs()) {
            // A hang told by two faults of one card is one hang.
            let same = |h: &Hang| {
                h.fault.boot == fault.boot
                    && h.act.up == act.up
                    && h.act.program == act.program
                    && device(h.fault) == device(fault)
            };
            if !hangs.iter().any(same) {
                hangs.push(Hang { fault, act });
            }
        }
    }
    if hangs.is_empty() {
        return vec![];
    }
    // Of a start that is not known nothing can be said about its processes.
    let own = |r: &&Record| boots.iter().any(|b| b.id == r.boot);
    (records.iter().filter(own))
        .flat_map(|r| of(r, &hangs))
        .collect()
}

fn device(f: &Fault) -> Option<&str> {
    f.hardware.as_ref().map(|h| h.address.as_str())
}

fn of(r: &Record, hangs: &[Hang]) -> Vec<Link> {
    let Some(p) = &r.process else {
        return vec![];
    };
    let signal = match &r.note {
        Some(Note::Crashed(s)) => s.as_str(),
        _ => "",
    };
    let link = |h: &Hang, bond| Link {
        boot: r.boot.clone(),
        at: r.at,
        up: r.up,
        program: program(r).to_string(),
        signal: signal.to_string(),
        pid: p.pid,
        fault: h.fault.id.clone(),
        event: h.act.event,
        after: r.up - h.act.up,
        bond,
    };
    let here = || hangs.iter().filter(|h| h.fault.boot == r.boot);
    let named = |h: &&Hang| {
        (h.act.program.as_ref())
            .is_some_and(|(name, pid)| *pid == p.pid && same_name(name, program(r)))
    };
    // The clock may have been set since, the seconds since the start not.
    let began = p.started.map(|t| r.up - (r.at - t));
    let bond = |h: &Hang| match began {
        _ if h.act.up > r.up => None,
        Some(b) => (b <= h.act.up).then_some(Bond::Confirmed),
        None => (r.up - h.act.up <= RELATED).then_some(Bond::Likely),
    };
    let proven = here().filter(named).filter_map(|h| Some((h, bond(h)?)));
    if let Some((h, b)) = proven.max_by(|a, b| a.0.act.up.total_cmp(&b.0.act.up)) {
        return vec![link(h, b)];
    }
    let mut near: Vec<&Hang> = Vec::new();
    for h in here().filter(|h| (r.up - h.act.up).abs() <= RELATED) {
        let far = |h: &Hang| (r.up - h.act.up).abs();
        match near.iter_mut().find(|n| n.fault.id == h.fault.id) {
            Some(n) if far(h) < far(n) => *n = h,
            Some(_) => {}
            None => near.push(h),
        }
    }
    near.into_iter().map(|h| link(h, Bond::Near)).collect()
}

/// A line of the kernel names the program itself.
fn program(r: &Record) -> &str {
    if r.kernel {
        let m = r.text.trim_start_matches("traps: ");
        m.split('[').next().unwrap_or("")
    } else {
        &r.program
    }
}

#[cfg(test)]
#[path = "bonds_tests.rs"]
mod tests;
