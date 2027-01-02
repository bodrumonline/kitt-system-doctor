//! Faults of the graphics, checked against cases of three makers.

use std::collections::BTreeSet;

use super::*;
use crate::crashes::Process;
use crate::records::Note;

#[path = "cases/mod.rs"]
#[allow(dead_code)]
mod cases;

use cases::{Bond, Case, Gpu, RECORDED, Resets, all, case};

fn read(c: &Case) -> Faults {
    find_on(&c.log, &Host::none())
}

fn of<'a>(f: &'a Faults, bdf: &'a str) -> impl Iterator<Item = &'a Fault> {
    (f.all.iter()).filter(move |x| x.hardware.as_ref().is_some_and(|h| h.address == bdf))
}

// ---- The cases themselves ----

#[test]
fn recorded_and_synthetic_cases_cannot_be_mistaken_for_each_other() {
    for c in all() {
        assert_eq!(c.real, c.name.starts_with("recorded/"), "{}", c.name);
        assert!(c.real || c.name.starts_with("synthetic/"), "{}", c.name);
        assert!(!c.source.is_empty() && !c.gpus.is_empty(), "{}", c.name);
        let said = if c.real { "yes" } else { "no" };
        let line = format!("#: real-hardware {said}");
        assert!(c.text.lines().any(|l| l == line), "{}", c.name);
    }
    // Only what was recorded may be called so; this grows with real logs.
    let real: Vec<&str> = all().iter().filter(|c| c.real).map(|c| c.name).collect();
    assert_eq!(real, [RECORDED]);
    let drivers: BTreeSet<String> = (all().iter())
        .flat_map(|c| c.gpus.iter().map(|g| g.driver.clone()))
        .collect();
    let drivers: Vec<&str> = drivers.iter().map(String::as_str).collect();
    assert_eq!(drivers, ["amdgpu", "i915", "nouveau", "nvidia", "xe"]);
}

#[test]
fn every_file_is_a_case() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/src/faults/cases");
    for kind in ["recorded", "synthetic"] {
        for f in std::fs::read_dir(format!("{folder}/{kind}")).unwrap() {
            let name = f.unwrap().file_name().into_string().unwrap();
            let name = format!("{kind}/{}", name.trim_end_matches(".txt"));
            assert!(all().iter().any(|c| c.name == name), "{name} is not read");
        }
    }
}

#[test]
fn no_case_holds_private_data() {
    for c in all() {
        for l in c.text.lines() {
            let why = |what: &str| format!("{}: {what}: {l}", c.name);
            let head = l.starts_with("#: source ");
            assert!(head || !l.contains(['@', '\\', '~']), "{}", why("address"));
            let path = ["/home", "/root", "/usr", "/opt", "/var", "/tmp", "/dev"];
            assert!(!path.iter().any(|p| l.contains(p)), "{}", why("path"));
            assert_eq!(foreign(l), None, "{}", why("not an invented value"));
        }
        for r in &c.log.records {
            assert!(r.at < 100_000.0, "{}: time {}", c.name, r.at);
        }
        for x in &c.crashes {
            let known = ["blender", "chrome", "gnome-shell", "timeout"];
            let fine = ["demo", "other"].contains(&x.program.as_str())
                || c.real && known.contains(&x.program.as_str());
            assert!(fine, "{}: program {}", c.name, x.program);
        }
    }
    // The check itself finds what it is meant to find.
    for l in [
        "one 3 1 kernel: amdgpu 0000:12:00.0: x",
        "one 3 1 kernel: Process demo pid 1392 thread demo pid 41001",
        "one 3 1 kernel: NVRM: Xid (PCI:0000:a4:00): 8, pid=977, name=demo",
        "one 3 1 kernel: xe 0000:a2:00.0: Timedout job in demo [2044]",
        "one 6 1 kernel: GART at 0x000000F47FC00000",
        "one 6 1 NetworkManager: 02:00:00:00:00:01",
        "one 6 1 avahi: 192.0.2.7",
        "one 6 1 x: 0f8fad5b-d9cb-469f-a165-70867728950e",
    ] {
        assert!(foreign(l).is_some(), "{l}");
    }
}

/// A value that is not from the invented ranges of the `README.md`.
fn foreign(l: &str) -> Option<String> {
    let words = l.split(|c: char| !(c.is_ascii_alphanumeric() || "=:.-".contains(c)));
    let mut before = "";
    for w in words {
        let w = w.trim_matches([':', '.', '-']);
        // "PCI:0000:a4:00" and "0000:a4:00.0"
        let address = w.strip_prefix("PCI:").unwrap_or(w);
        let parts: Vec<&str> = address.split(':').collect();
        if parts.len() == 3 && parts[0].len() == 4 {
            if !address.starts_with("0000:a") {
                return Some(w.into());
            }
        } else if parts.len() > 3 {
            return Some(w.into());
        }
        if w.split('.').count() == 4 && w.split('.').all(|n| n.parse::<u8>().is_ok()) {
            return Some(w.into());
        }
        if w.len() > 30 || w.strip_prefix("0x").is_some_and(|h| h.len() > 8) {
            return Some(w.into());
        }
        let number = w.strip_prefix("pid=").or((before == "pid").then_some(w));
        let bracket = l.contains(&format!("[{w}]")).then_some(w);
        let number = number.or(bracket.filter(|n| n.bytes().all(|b| b.is_ascii_digit())));
        if let Some(n) = number.filter(|n| !n.is_empty())
            && !n
                .parse::<u32>()
                .is_ok_and(|n| (41_000..42_000).contains(&n))
        {
            return Some(w.into());
        }
        before = w;
    }
    None
}

/// What the lines say by the words of the drivers, without the program.
fn counted(c: &Case, g: &Gpu) -> (usize, usize, Resets, Resets) {
    let short = g.bdf.trim_end_matches(".0");
    let own = c
        .log
        .records
        .iter()
        .filter(|r| r.kernel && r.text.contains(short));
    let own: Vec<&Record> = own.collect();
    let has = |r: &Record, all: &[&str]| all.iter().all(|w| r.text.contains(w));
    let any = |r: &Record, sets: &[&[&str]]| sets.iter().any(|s| has(r, s));
    let count = |sets: &[&[&str]]| own.iter().filter(|r| any(r, sets)).count();
    let hung: [&[&str]; 6] = [
        &["ring ", " timeout, signaled"],
        &["Timedout job"],
        &["GPU HANG:"],
        &["job timeout, channel"],
        &["Xid (", "): 109,"],
        &["Xid (", "): 8,"],
    ];
    let lost: [&[&str]; 1] = [&["fallen off the bus"]];
    let resets = |begun: &[&[&str]], worked: &[&[&str]], failed: &[&[&str]]| {
        let (w, f) = (count(worked), count(failed));
        [w, f, count(begun) - w - f]
    };
    let mut events = 0;
    let mut last: Option<&Record> = None;
    for r in own.iter().filter(|r| any(r, &hung) || any(r, &lost)) {
        let same = last.is_some_and(|l| l.boot == r.boot && r.up - l.up <= 60.0);
        events += usize::from(!same);
        last = Some(r);
    }
    (
        events,
        count(&hung),
        resets(
            &[&["Starting ", " ring reset"], &["Resetting rcs"]],
            &[&["Ring ", " reset succeeded"]],
            &[&["Ring ", " reset failed"]],
        ),
        resets(
            &[
                &["GPU reset begin"],
                &["Resetting chip"],
                &["GT0: reset started"],
            ],
            &[&["GPU reset(", ") succeeded!"], &["GT0: reset done"]],
            &[&["GPU reset(", ") failed"], &["GT0: reset failed"]],
        ),
    )
}

#[test]
fn the_heads_agree_with_the_records() {
    for c in all() {
        for g in &c.gpus {
            let want = (g.events, g.timeouts, g.engine, g.full);
            assert_eq!(counted(&c, g), want, "{} {}", c.name, g.bdf);
        }
        let cards: BTreeSet<&str> = c.gpus.iter().map(|g| g.bdf.as_str()).collect();
        for f in &read(&c).all {
            let bdf = f.hardware.as_ref().map(|h| h.address.as_str());
            assert!(bdf.is_none_or(|b| cards.contains(b)), "{}: {bdf:?}", c.name);
        }
    }
}

/// Names the kernel gives with a hang: program and number.
fn blamed(r: &Record) -> Option<(&str, u32)> {
    if !r.kernel {
        return None;
    }
    let t = &r.text;
    if let Some((_, x)) = t.split_once(" Process ") {
        let (name, rest) = x.split_once(" pid ")?;
        return Some((name, rest.split(' ').next()?.parse().ok()?));
    }
    if let Some((_, x)) = t.split_once(", pid=") {
        let (pid, rest) = x.split_once(", name=")?;
        return Some((rest.split(',').next()?, pid.parse().ok()?));
    }
    if t.contains("Timedout job") || t.contains("GPU HANG") {
        let (name, pid) = t.split_once(" in ")?.1.split_once(" [")?;
        return Some((name, pid.strip_suffix(']')?.parse().ok()?));
    }
    let (name, rest) = t.split_once(": ")?.1.split_once('[')?;
    let (pid, _) = rest.split_once("]: job timeout")?;
    Some((name, pid.parse().ok()?))
}

#[test]
fn the_links_of_the_cases_follow_their_own_rule() {
    let mut seen = Vec::new();
    for c in all() {
        assert_eq!(c.links.len(), c.crashes.len(), "{}", c.name);
        for x in &c.crashes {
            let hangs = || {
                let own = |r: &&Record| r.boot == x.boot;
                (c.log.records.iter().filter(own)).filter_map(|r| Some((r.at, blamed(r)?)))
            };
            let same = |&(at, (name, pid)): &(f64, (&str, u32))| {
                pid == x.pid && name == x.program && at <= x.at
            };
            let lived = |&(at, _): &(f64, (&str, u32))| x.started.is_none_or(|s| s <= at);
            let bond = if hangs().any(|h| same(&h) && lived(&h)) {
                match x.started {
                    Some(_) => Bond::Confirmed,
                    None => Bond::Likely,
                }
            } else if hangs().any(|(at, _)| (at - x.at).abs() <= 120.0) {
                Bond::Near
            } else {
                Bond::Apart
            };
            let want = c.links.iter().find(|l| (&l.0, l.1) == (&x.boot, x.pid));
            let want = want.unwrap_or_else(|| panic!("{}: {}", c.name, x.pid)).2;
            assert_eq!(bond, want, "{} {}/{}", c.name, x.boot, x.pid);
            seen.push(bond);
        }
    }
    for b in [Bond::Confirmed, Bond::Likely, Bond::Near, Bond::Apart] {
        assert!(seen.contains(&b), "no case for {b:?}");
    }
}

// ---- What the program already does and must go on doing ----

#[test]
fn an_answer_that_is_missing_is_not_a_failure() {
    for name in [
        "synthetic/amd_recovery_not_recorded",
        "synthetic/intel_i915_without_answer",
        "synthetic/nvidia_xid_timeout",
    ] {
        let f = read(&case(name));
        assert!(!f.all.is_empty(), "{name}");
        for x in &f.all {
            assert_eq!(x.outcome, Outcome::Unknown, "{name}: {:?}", x.class);
            assert_ne!(x.pattern, Pattern::FailedRecovery, "{name}");
        }
    }
}

#[test]
fn a_reset_that_really_failed_stays_a_failure() {
    for name in [
        "synthetic/amd_full_reset_failed",
        "synthetic/intel_xe_reset_failed",
    ] {
        let f = read(&case(name));
        let r = f.all.iter().find(|x| x.class == Class::GpuReset).unwrap();
        assert_eq!((r.outcome, r.level), (Outcome::Failed, Level::Critical));
    }
    let f = read(&case("synthetic/nvidia_lost"));
    assert!(f.all.iter().any(|x| x.outcome == Outcome::Failed));
}

#[test]
fn a_hang_is_no_broken_hardware_and_no_end_of_the_system() {
    for c in all() {
        let f = read(&c);
        for x in &f.all {
            assert!(x.class.graphics(), "{}: {:?}", c.name, x.class);
            assert_ne!(x.pattern, Pattern::Crash, "{}", c.name);
        }
        assert!(
            f.boots.iter().all(|b| b.ended != End::Unclean),
            "{}",
            c.name
        );
    }
}

#[test]
fn cards_do_not_borrow_the_recovery_of_another() {
    let f = read(&case("synthetic/amd_two_cards"));
    let reset = |bdf| of(&f, bdf).filter(|x| x.class == Class::GpuReset).count();
    assert_eq!((reset("0000:a3:00.0"), reset("0000:a6:00.0")), (1, 0));
    let other = of(&f, "0000:a6:00.0").next().unwrap();
    assert_eq!(other.outcome, Outcome::Failed);

    let f = read(&case("synthetic/mixed_vendors"));
    let ends = |bdf| of(&f, bdf).map(|x| x.outcome).collect::<Vec<_>>();
    assert_eq!(ends("0000:a3:00.0"), [Outcome::Unknown]);
    assert!(ends("0000:a2:00.0").contains(&Outcome::Recovered));
    assert!(!ends("0000:a2:00.0").contains(&Outcome::Failed));
    assert_eq!(ends("0000:a4:00.0"), [Outcome::Failed]);
}

#[test]
fn crashes_of_programs_change_nothing_about_the_faults() {
    for c in all() {
        let ended = |r: &Record| matches!(r.note, Some(Note::Crashed(_)));
        let mut without = c.log.clone();
        without.records.retain(|r| !ended(r));
        let crashes = c.log.records.len() - without.records.len();
        assert_eq!(crashes, c.crashes.len(), "{}", c.name);
        let host = Host::none();
        let (a, b) = (find_on(&c.log, &host), find_on(&without, &host));
        assert_eq!(a.all, b.all, "{}", c.name);
    }
    // More crashes than timeouts, and a report that was not kept is a crash too.
    let c = case(RECORDED);
    assert_eq!((c.gpus[0].timeouts, c.crashes.len()), (5, 7));
    let kept = |x: &&cases::Crash| x.report.as_deref() == Some("kept");
    assert_eq!(c.crashes.iter().filter(kept).count(), 3);
}

#[test]
fn the_message_after_a_reset_is_unknown_without_one() {
    let f = read(&case("synthetic/amd_parser_without_reset"));
    assert_eq!((f.all.len(), f.unsorted.len()), (0, 1));
}

#[test]
fn hours_apart_are_two_events() {
    let f = read(&case("synthetic/amd_two_events"));
    let r = f.all.iter().find(|x| x.class == Class::GpuRing).unwrap();
    assert_eq!((r.times, r.outcome), (2, Outcome::Recovered));
}

// ---- What the model counts ----

/// What the model of the program says about one card. `None`: it has no such
/// number. Whoever adds one fills it in here.
struct Told {
    events: usize,
    timeouts: Option<usize>,
    engine: Option<Resets>,
    full: Option<Resets>,
    outcome: Option<Outcome>,
}

fn told(f: &Faults, bdf: &str) -> Told {
    let hung = |x: &&Fault| matches!(x.class, Class::GpuRing | Class::GpuDriver);
    let hung: Vec<&Fault> = of(f, bdf).filter(hung).collect();
    let all: Vec<&gpu::Course> = hung.iter().filter_map(|x| x.gpu.as_ref()).collect();
    let resets = |of: fn(&gpu::Course) -> gpu::Resets| {
        let each = || all.iter().map(|g| of(g));
        [
            each().map(|r| r.worked).sum(),
            each().map(|r| r.failed).sum(),
            each().map(|r| r.open).sum(),
        ]
    };
    Told {
        events: all.iter().map(|g| g.events).sum(),
        timeouts: Some(all.iter().map(|g| g.timeouts).sum()),
        engine: Some(resets(|g| g.engine)),
        full: Some(resets(|g| g.full)),
        outcome: hung.last().map(|x| x.outcome),
    }
}

/// Compares one thing of every card and names all that differ.
fn compare(what: &str, one: impl Fn(&Gpu, &Told) -> Option<String>) {
    let mut wrong = Vec::new();
    for c in all() {
        let f = read(&c);
        for g in &c.gpus {
            if let Some(w) = one(g, &told(&f, &g.bdf)) {
                wrong.push(format!("{} {}: {w}", c.name, g.bdf));
            }
        }
    }
    let n = wrong.len();
    assert!(n == 0, "{what}, {n} differ:\n{}", wrong.join("\n"));
}

fn differ<T: PartialEq + std::fmt::Debug>(want: T, got: T) -> Option<String> {
    (want != got).then(|| format!("want {want:?}, got {got:?}"))
}

#[test]
fn events_are_counted() {
    compare("events", |g, t| differ(g.events, t.events));
}

#[test]
fn timeouts_are_counted_apart_from_events() {
    compare("timeouts", |g, t| differ(Some(g.timeouts), t.timeouts));
}

#[test]
fn resets_of_an_engine_and_of_the_chip_are_counted_apart() {
    compare("engine", |g, t| differ(Some(g.engine), t.engine));
    compare("full", |g, t| differ(Some(g.full), t.full));
}

#[test]
fn the_last_recovery_decides_how_it_ended() {
    compare("outcome", |g, t| {
        let want = match g.outcome {
            cases::End::Recovered => Outcome::Recovered,
            cases::End::Failed => Outcome::Failed,
            cases::End::Unknown => Outcome::Unknown,
        };
        // Without a hang there is nothing to end.
        (g.events > 0).then(|| differ(Some(want), t.outcome))?
    });
}

#[test]
fn the_reset_of_a_ring_is_no_reset_of_the_card() {
    for name in ["synthetic/amd_two_events", "synthetic/amd_newer_wording"] {
        let f = read(&case(name));
        let full: Vec<&Fault> = (f.all.iter())
            .filter(|x| x.class == Class::GpuReset)
            .collect();
        assert!(full.is_empty(), "{name}: {full:#?}");
    }
}

#[test]
fn the_newer_words_for_a_recovery_are_no_failure() {
    let f = read(&case("synthetic/amd_newer_wording"));
    for x in &f.all {
        assert_ne!(x.outcome, Outcome::Failed, "{:?} {:?}", x.class, x.level);
    }
}

#[test]
fn the_message_after_a_reset_belongs_to_it() {
    let f = read(&case(RECORDED));
    let texts: Vec<&str> = f.unsorted.iter().map(|u| u.text.as_str()).collect();
    assert!(texts.is_empty(), "{texts:#?}");
}

// ---- Rules of the model beyond the cases ----

const CARD: &str = "amdgpu 0000:a3:00.0";

/// Records of one start: seconds and what follows the name of the card.
fn log(all: &[(f64, &str)]) -> Log {
    let lines = all
        .iter()
        .map(|(at, m)| format!("one 3 {at} kernel: {CARD}: {m}\n"));
    from_case(&format!(
        "one 5 1000 kernel: Linux version 7\n{}",
        lines.collect::<String>()
    ))
}

const HANG: &str = "ring gfx_0.0.0 timeout, signaled seq=1000, emitted seq=1002";

/// `of` with a copy of every record of the kernel, as `change` makes it.
fn with_copies(of: &Log, change: impl Fn(&Record) -> Record) -> Log {
    let mut out = of.clone();
    let copies = of.records.iter().filter(|r| r.kernel).map(change);
    out.records.extend(copies);
    out.records.sort_by(|a, b| a.at.total_cmp(&b.at));
    out
}

/// Keeps a record as the black box does: the time rounded to a thousandth.
fn boxed(log: &mut Log, r: &Record) -> Record {
    let e = crate::tape::Event::new(0, r.at, r.up, &r.text);
    let round = |x: f64| (x * 1000.0).round() / 1000.0;
    let copy = Record {
        at: round(e.at),
        up: round(e.up),
        ..r.clone()
    };
    let own = log.boxed.entry(r.boot.clone()).or_default();
    own.push(crate::tape::Event {
        at: copy.at,
        up: copy.up,
        ..e
    });
    copy
}

/// Ten equal records 0.26 ms apart, as the kernel wrote them in one fault.
fn close_together() -> Log {
    let times: Vec<(f64, &str)> = (0..10)
        .map(|i| (2000.00011 + f64::from(i) * 0.00026, HANG))
        .collect();
    log(&times)
}

#[test]
fn a_record_that_is_there_twice_counts_once() {
    for once in [case(RECORDED).log, close_together()] {
        let same_time = with_copies(&once, Record::clone);
        let mut of_box = once.clone();
        let copies: Vec<Record> = (once.records.iter().filter(|r| r.kernel))
            // Of records at one time the box keeps the first.
            .enumerate()
            .filter(|(i, r)| {
                let same = |b: &Record| b.up == r.up && b.text == r.text && b.boot == r.boot;
                !once.records.iter().filter(|r| r.kernel).take(*i).any(same)
            })
            .map(|(_, r)| boxed(&mut of_box, r))
            .collect();
        of_box.records.extend(copies);
        of_box.records.sort_by(|a, b| a.at.total_cmp(&b.at));
        let a = find_on(&once, &Host::none());
        for twice in [same_time, of_box] {
            assert!(twice.records.len() > once.records.len());
            let b = find_on(&twice, &Host::none());
            assert_eq!(a.all, b.all);
            assert_eq!(a.unsorted, b.unsorted);
        }
    }
}

#[test]
fn the_same_words_within_a_millisecond_are_records_of_their_own() {
    let l = close_together();
    assert!(repeats(&l).is_empty());
    assert_eq!(find_on(&l, &Host::none()).all[0].records, 10);
    // Without the black box a rounded time proves nothing.
    let l = log(&[(2000.0, HANG), (2000.0002, HANG), (2000.001, HANG)]);
    assert!(repeats(&l).is_empty());
}

#[test]
fn one_copy_of_the_black_box_stands_for_one_record() {
    let mut l = log(&[(2000.0001, HANG), (2000.0003, HANG), (2000.00045, HANG)]);
    let r = l.records[2].clone();
    let copy = boxed(&mut l, &r);
    l.records.insert(1, copy);
    assert_eq!(repeats(&l).len(), 1);
    assert_eq!(find_on(&l, &Host::none()).all[0].records, 3);
}

#[test]
fn the_same_words_later_are_another_record() {
    let l = log(&[(2000.0, HANG), (2010.0, HANG)]);
    let f = find_on(&l, &Host::none());
    assert_eq!(f.all[0].gpu.as_ref().unwrap().timeouts, 2);
}

#[test]
fn a_grave_event_that_was_recovered_keeps_its_gravity() {
    let one = [(2000.0, HANG), (2000.1, "Ring gfx_0.0.0 reset succeeded")];
    let f = find_on(&log(&one), &Host::none());
    let x = &f.all[0];
    assert_eq!((x.peak, x.level), (Level::Serious, Level::Warning));
    assert_eq!(
        (x.outcome, x.certainty),
        (Outcome::Recovered, Certainty::Stated)
    );
    // Five hangs within a minute are more than one that passed.
    let f = read(&case(RECORDED));
    let x = f.all.iter().find(|x| x.class == Class::GpuRing).unwrap();
    assert_eq!((x.level, x.outcome), (Level::Serious, Outcome::Recovered));
    assert_eq!(x.pattern, Pattern::Once);
}

#[test]
fn a_reset_that_answers_a_hang_is_part_of_it() {
    let c = case(RECORDED);
    let f = read(&c);
    let hang = f.all.iter().find(|x| x.class == Class::GpuRing).unwrap();
    let reset = f.all.iter().find(|x| x.class == Class::GpuReset).unwrap();
    assert_eq!(reset.part_of.as_ref(), Some(&hang.id));
    // All 35 lines of the driver, and nothing else happened at the time.
    let driver = c.log.records.iter().filter(|r| r.text.contains("amdgpu"));
    assert_eq!(
        (hang.records, hang.raw.len()),
        (driver.count(), hang.records)
    );
    assert!(hang.related.is_empty());
    for r in c.log.records.iter().filter(|r| r.kernel) {
        if let Some((class, _)) = f.place(r) {
            assert_eq!(class, Class::GpuRing, "{}", r.text);
        }
    }
    // One without a hang stands for itself.
    let f = find_on(&log(&[(2000.0, "GPU reset(1) succeeded!")]), &Host::none());
    assert_eq!(
        (f.all[0].class, &f.all[0].part_of),
        (Class::GpuReset, &None)
    );
}

#[test]
fn the_message_after_a_reset_needs_one_of_the_same_card() {
    let after = "[drm] *ERROR* Failed to initialize parser -125!";
    let known = |l: &Log| find_on(l, &Host::none()).unsorted.is_empty();
    assert!(known(&log(&[
        (2000.0, "GPU reset(1) succeeded!"),
        (2000.1, after)
    ])));
    assert!(!known(&log(&[
        (2000.0, "GPU reset(1) succeeded!"),
        (3000.0, after)
    ])));
    let mut other = log(&[(2000.0, "GPU reset(1) succeeded!"), (2000.1, after)]);
    other.records[1].text = "amdgpu 0000:a6:00.0: GPU reset(1) succeeded!".into();
    assert!(!known(&other));
}

#[test]
fn wedged_alone_is_no_reset_of_the_card() {
    for (m, want) in [
        (
            "[drm] device wedged, but recovered through reset",
            Outcome::Recovered,
        ),
        ("[drm] device wedged, needs recovery", Outcome::Failed),
    ] {
        let f = find_on(&log(&[(2000.0, m)]), &Host::none());
        assert_eq!((f.all.len(), f.all[0].class), (1, Class::GpuDriver), "{m}");
        assert_eq!(f.all[0].outcome, want, "{m}");
        assert_eq!(f.all[0].gpu.as_ref().unwrap().full, gpu::Resets::default());
    }
}

#[test]
fn an_error_number_without_a_meaning_is_shown_as_unknown() {
    let f = find_on(
        &from_case("one 4 2000 kernel: NVRM: Xid (PCI:0000:a4:00): 999, pid=41060, name=demo, x\n"),
        &Host::none(),
    );
    assert_eq!((f.all.len(), f.unsorted.len()), (0, 1));
}

#[test]
fn a_hang_without_an_address_belongs_to_the_only_card_of_its_maker() {
    let start = |cards: &[&str]| {
        let list = cards
            .iter()
            .map(|a| format!("one 6 1000 kernel: pci {a}: [1002:73bf] type 00 class 0x030000 x\n"));
        let log = format!(
            "{}one 3 2000 kernel: [drm:amdgpu_job_timedout [amdgpu]] *ERROR* ring gfx timeout, signaled seq=1000, emitted seq=1002\n\
             one 6 2001 kernel: {CARD}: amdgpu: GPU reset(1) succeeded!\n",
            list.collect::<String>()
        );
        let f = find_on(&from_case(&log), &Host::none());
        f.all
            .iter()
            .find(|x| x.class == Class::GpuRing)
            .unwrap()
            .outcome
    };
    assert_eq!(start(&["0000:a3:00.0"]), Outcome::Recovered);
    // With two cards, or without a list, nobody can tell.
    assert_eq!(start(&["0000:a3:00.0", "0000:a6:00.0"]), Outcome::Unknown);
    assert_eq!(start(&[]), Outcome::Unknown);
}

#[test]
fn a_program_named_with_another_fault_did_not_hang() {
    let l = log(&[
        (2000.0, HANG),
        (2000.0, " Process demo pid 41001 thread demo pid 41002"),
        (
            2020.0,
            "[gfxhub] page fault (src_id:0 ring:24 vmid:3 pasid:1)",
        ),
        (2020.0, " Process other pid 41003 thread other pid 41004"),
    ]);
    let f = find_on(&l, &Host::none());
    let hang = f.all.iter().find(|x| x.class == Class::GpuRing).unwrap();
    assert_eq!(hang.gpu.as_ref().unwrap().names(), ["demo"]);
}

#[test]
fn the_acts_of_an_event_are_those_that_are_counted() {
    for c in all() {
        let f = read(&c);
        for g in f.all.iter().filter(|f| f.part_of.is_none()) {
            let Some(g) = &g.gpu else { continue };
            let count = |w: fn(gpu::Deed) -> bool| g.acts.iter().filter(|a| w(a.deed)).count();
            use gpu::Deed::*;
            let ended = |worked, failed, open| gpu::Resets {
                worked,
                failed,
                open,
            };
            let engine = ended(
                count(|d| d == Engine(Some(true))),
                count(|d| d == Engine(Some(false))),
                count(|d| d == Engine(None)),
            );
            let full = ended(
                count(|d| d == Full(Some(true))),
                count(|d| d == Full(Some(false))),
                count(|d| d == Full(None)),
            );
            assert_eq!((engine, full), (g.engine, g.full), "{}", c.name);
            let late = count(|d| matches!(d, Timeout | Late));
            assert_eq!(late, g.timeouts, "{}", c.name);
        }
    }
}

#[test]
fn every_timeout_knows_whose_work_it_was() {
    let f = read(&case(RECORDED));
    let hang = f.all.iter().find(|x| x.class == Class::GpuRing).unwrap();
    let acts = hang.gpu.as_ref().unwrap().acts.iter();
    let who: Vec<u32> = (acts.filter(|a| a.deed.hangs()))
        .map(|a| a.program.as_ref().unwrap().1)
        .collect();
    assert_eq!(who, [41001, 41003, 41003, 41003, 41005]);
}
