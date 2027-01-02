//! The graphics cards of one start: which one the kernel gave a picture to
//! show, and which device a program meant by `/dev/dri/cardN`.

use std::collections::HashSet;

use super::{Boot, Bus, Fault, Hardware, Host, Match, pci};
use crate::records::Record;

#[derive(Clone, Debug, PartialEq)]
pub struct Adapter {
    /// The number in `/dev/dri/cardN`, valid within this start.
    pub node: u32,
    pub hardware: Hardware,
    /// The kernel showed its picture on a screen of this card.
    pub shown: bool,
    /// The driver found no screen at it, also not later.
    pub dark: bool,
}

/// Starts in which a program of the desktop complained of a numbered card.
pub(super) fn named(records: &[Record]) -> HashSet<&str> {
    let about = |r: &&Record| {
        let d = r.process.as_ref().and_then(|p| p.desktop.as_ref());
        d.is_some_and(|d| d.before.iter().any(|o| o.card.is_some()))
    };
    (records.iter().filter(about).map(|r| r.boot.as_str())).collect()
}

/// Names are looked up only for starts with something to tell.
pub(super) fn put(boots: &mut [Boot], all: &[Fault], named: &HashSet<&str>, host: &Host) {
    let wanted = |b: &Boot| {
        named.contains(b.id.as_str()) || all.iter().any(|f| f.boot == b.id && f.class.graphics())
    };
    for b in boots.iter_mut() {
        if wanted(b) {
            b.cards = of(b, host);
        }
    }
    let ids: HashSet<pci::Id> = (boots.iter().flat_map(|b| &b.cards))
        .filter_map(|c| c.hardware.id)
        .collect();
    if ids.is_empty() {
        return;
    }
    let names = (host.names)(&ids.into_iter().collect::<Vec<_>>());
    for h in boots
        .iter_mut()
        .flat_map(|b| &mut b.cards)
        .map(|c| &mut c.hardware)
    {
        if let Some(n) = h.id.and_then(|i| names.get(&i)) {
            h.name.clone_from(n);
        }
    }
}

fn of(b: &Boot, host: &Host) -> Vec<Adapter> {
    let card = |(node, bdf): (&u32, &String)| {
        let (id, matched) = match (b.devices.get(bdf), host.devices.get(bdf)) {
            (Some(i), _) => (Some(*i), Match::Exact),
            (None, Some(i)) if b.devices.is_empty() => (Some(*i), Match::Presumed),
            _ => (None, Match::Unknown),
        };
        Adapter {
            node: *node,
            hardware: Hardware {
                bus: Bus::Pci,
                address: bdf.clone(),
                id,
                board: None,
                name: String::new(),
                matched,
                twins: b.devices.values().filter(|i| Some(**i) == id).count() > 1,
            },
            shown: b.nodes.shown.contains(bdf),
            dark: b.nodes.dark.contains(bdf),
        }
    };
    b.nodes.cards.iter().map(card).collect()
}

#[cfg(test)]
#[path = "cards_tests.rs"]
mod tests;
