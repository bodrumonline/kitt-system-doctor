//! The rules. Each looks at the evidence and adds what it can support:
//! a finding, a "this is fine" line, or a note that it could not measure.

mod background;
mod compute;
mod hardware;
mod input;
pub(crate) mod local_network;
mod network;
mod remote;
mod storage;

use crate::evidence::{Evidence, Program, Source, UnitUse};
use crate::finding::{Consumer, Finding, Place, Report, Standing, Taken, Who};
use crate::text::{Text, text};

/// 0.5 Mbit/s. Less does not fill any link worth diagnosing.
const HEAVY_BPS: f64 = 62_500.0;
const GIB: f64 = 1_073_741_824.0;

pub fn diagnose(e: &Evidence) -> Report {
    let mut r = Report::default();
    network::check(e, &mut r);
    local_network::check(e, &mut r);
    remote::check(e, &mut r);
    compute::check(e, &mut r);
    storage::check(e, &mut r);
    background::check(e, &mut r);
    hardware::check(e, &mut r);
    input::check(e, &mut r);
    r.consumers = consumers(e);
    for f in &mut r.findings {
        locate(e, f);
    }
    // Stable: rules run in the order of the user's priorities. What only the
    // log remembers comes after what is happening now.
    r.findings.sort_by_key(|f| {
        (
            f.standing(),
            !f.unrecovered(),
            std::cmp::Reverse(f.severity),
        )
    });
    r.taken = Taken {
        at: e.at,
        secs: e.observed_secs,
    };
    r
}

/// A single process, or else the unit whose processes together do at least
/// `share` of the work. Work split over many processes (a compiler, a backup
/// with helpers) has no single process to blame but still one origin.
fn culprit(
    e: &Evidence,
    all: f64,
    share: f64,
    work: impl Fn(&Program) -> f64,
) -> Option<(Who, f64)> {
    let enough = |v: &f64| *v > 0.0 && *v >= all * share;
    let one = e
        .programs
        .iter()
        .map(|(pid, p)| (*pid, work(p)))
        .max_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((pid, v)) = one.filter(|(_, v)| enough(v)) {
        return Some((
            e.who(&Source {
                pid: Some(pid),
                cgroup: None,
            }),
            v,
        ));
    }
    let sum = |u: &UnitUse| {
        u.unit
            .pids
            .iter()
            .filter_map(|p| e.programs.get(p))
            .map(&work)
            .sum::<f64>()
    };
    let unit = e
        .units
        .iter()
        .map(|u| (u, sum(u)))
        .max_by(|a, b| a.1.total_cmp(&b.1));
    unit.filter(|(_, v)| enough(v))
        .map(|(u, v)| (e.who_unit(u), v))
}

/// Adds the page of the responsible process or unit, before the hardware the
/// rule itself named, and the network link for everything about the network.
fn locate(e: &Evidence, f: &mut Finding) {
    let mut places = Vec::new();
    if let Some(s) = f.responsible.as_ref().and_then(|w| w.source.as_ref()) {
        let unit = s
            .cgroup
            .as_deref()
            .and_then(|c| e.unit(c))
            .or_else(|| e.unit_of(s.pid?));
        places.extend(s.pid.map(Place::Process));
        places.extend(unit.map(|u| Place::Unit {
            name: u.unit.name.clone(),
            user: u.unit.is_user(),
        }));
    }
    places.extend(
        f.candidates()
            .iter()
            .filter_map(|c| c.source.as_ref()?.pid.map(Place::Process)),
    );
    places.append(&mut f.places);
    const NETWORK: [&str; 14] = [
        "queue",
        "link-full",
        "loss",
        "delay-outside",
        "local-delay",
        "wifi-drops",
        "weak-signal",
        "dns",
        "no-route",
        "remote-limit",
        "remote-receiver",
        "slow-reader",
        "tunnel",
        "relay",
    ];
    if NETWORK.contains(&f.id)
        && let Some(l) = &e.net.link
    {
        places.push(Place::Network(l.name.clone()));
    }
    if ["usb", "mouse"].contains(&f.id) {
        places.push(Place::Usb);
    }
    if f.standing() == Standing::Past || places.is_empty() {
        places.push(Place::KernelLog);
    }
    f.places = places;
}

fn consumers(e: &Evidence) -> Vec<Consumer> {
    let mut out: Vec<Consumer> = network::by_source(e)
        .into_iter()
        .filter(|s| s.rx_bps + s.tx_bps >= 1000.0)
        .take(8)
        .map(|s| Consumer {
            who: e.who(s.source),
            rx_bps: s.rx_bps,
            tx_bps: s.tx_bps,
            partial: e.net.udp_holders.contains(s.source),
        })
        .collect();
    let rest = e.net.not_tcp;
    if rest.rx_bps + rest.tx_bps > 0.0 {
        let holders = network::udp_names(e);
        out.push(Consumer {
            who: (if holders.tr.is_empty() {
                text!("UDP/QUIC ve diğer (süreci bilinmiyor)", "UDP/QUIC and other (process unknown)")
            } else {
                text!(l =>
                    format!("UDP/QUIC ve diğer (süreç bazında sayılmıyor; adaylar: {})", holders.get(l)),
                    format!("UDP/QUIC and other (not counted per process; candidates: {})", holders.get(l)),
                )
            })
            .into(),
            rx_bps: rest.rx_bps,
            tx_bps: rest.tx_bps,
            partial: false,
        });
    }
    out
}

fn unmeasured(what: Text, why: ksd_olcum::reading::Why) -> Text {
    text!(l => format!("{}: {}", what.get(l), why.text(l)), format!("{}: {}", what.get(l), why.text(l)))
}

#[cfg(test)]
#[path = "../rules_tests.rs"]
mod tests;
