use super::super::{Host, find_on, from_case};
use super::*;
use crate::crashes::Process;
use crate::records::Log;

const CARD: &str = "amdgpu 0000:a3:00.0";

/// Two starts, a hang in each of the lines given.
fn log(lines: &[(&str, f64, String)]) -> Log {
    let mut text = String::from("one 5 1000 kernel: Linux version 7\n");
    for (boot, at, m) in lines {
        text += &format!("{boot} 3 {at} kernel: {m}\n");
    }
    from_case(&text)
}

fn hang(card: &str, at: f64, pid: u32) -> Vec<(&'static str, f64, String)> {
    let ring = format!("{card}: ring gfx timeout, signaled seq=1, emitted seq=2");
    let who = format!("{card}:  Process demo pid {pid} thread demo:cs0 pid 41900");
    vec![("one", at, ring), ("one", at, who)]
}

fn crash(log: &mut Log, at: f64, pid: u32, started: Option<f64>) {
    log.records.push(Record {
        at,
        up: at - 1000.0,
        boot: "one".into(),
        program: "demo".into(),
        note: Some(Note::Crashed("SIGABRT".into())),
        process: Some(Process {
            pid,
            started,
            ..Process::default()
        }),
        ..Record::default()
    });
    log.records.sort_by(|a, b| a.at.total_cmp(&b.at));
}

fn links(l: &Log) -> Vec<Link> {
    find_on(l, &Host::none()).links
}

fn bond(at: f64, started: Option<f64>) -> Option<Bond> {
    let mut l = log(&hang(CARD, 2000.0, 41001));
    crash(&mut l, at, 41001, started);
    links(&l).first().map(|l| l.bond)
}

#[test]
fn a_number_given_out_again_is_no_bond() {
    // Began before the hang, at the very moment, and after it.
    assert_eq!(bond(2005.0, Some(1500.0)), Some(Bond::Confirmed));
    assert_eq!(bond(2005.0, Some(2000.0)), Some(Bond::Confirmed));
    assert_eq!(bond(2005.0, Some(2000.1)), Some(Bond::Near));
    assert_eq!(bond(2005.0, None), Some(Bond::Likely));
}

#[test]
fn without_a_start_the_number_counts_for_two_minutes_only() {
    assert_eq!(bond(2000.0 + RELATED, None), Some(Bond::Likely));
    assert_eq!(bond(2000.1 + RELATED, None), None);
    // With it, it is the same process however long it lived on.
    assert_eq!(bond(9000.0, Some(1500.0)), Some(Bond::Confirmed));
}

#[test]
fn a_crash_before_the_hang_was_not_struck_by_it() {
    assert_eq!(bond(1995.0, Some(1500.0)), Some(Bond::Near));
    assert_eq!(bond(1995.0 - RELATED, Some(1500.0)), None);
}

#[test]
fn a_crash_belongs_to_the_card_that_named_it() {
    let other = "amdgpu 0000:a6:00.0";
    let mut l = log(&[hang(CARD, 2000.0, 41001), hang(other, 2001.0, 41002)].concat());
    crash(&mut l, 2005.0, 41002, None);
    crash(&mut l, 2006.0, 41003, None);
    let f = find_on(&l, &Host::none());
    let card = |id: &str| {
        let f = f.all.iter().find(|f| f.id == id).unwrap();
        f.hardware.as_ref().unwrap().address.clone()
    };
    let got: Vec<_> = (f.links.iter())
        .map(|l| (l.pid, card(&l.fault), l.bond))
        .collect();
    assert_eq!(
        got,
        [
            (41002, "0000:a6:00.0".to_string(), Bond::Likely),
            // Near both, so proven for neither.
            (41003, "0000:a3:00.0".to_string(), Bond::Near),
            (41003, "0000:a6:00.0".to_string(), Bond::Near),
        ]
    );
}

#[test]
fn a_crash_of_an_unknown_or_other_start_has_no_bond() {
    let mut l = log(&hang(CARD, 2000.0, 41001));
    crash(&mut l, 2005.0, 41001, None);
    for boot in ["", "two"] {
        let mut l = l.clone();
        l.records.last_mut().unwrap().boot = boot.into();
        assert_eq!(links(&l), [], "{boot}");
    }
}

#[test]
fn the_last_hang_that_names_the_process_is_the_one() {
    let mut l = log(&[hang(CARD, 2000.0, 41001), hang(CARD, 2020.0, 41001)].concat());
    crash(&mut l, 2025.0, 41001, None);
    let all = links(&l);
    assert_eq!((all.len(), all[0].after), (1, 5.0));
}
