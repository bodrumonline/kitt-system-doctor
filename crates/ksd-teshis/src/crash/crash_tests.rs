use super::example::{CASE, input};
use super::*;
use crate::text::Lang;
use ksd_olcum::faults::Loose;

fn session<'a>(a: &'a Analysis, boot: &str) -> &'a Past {
    a.sessions.iter().find(|s| s.boot == boot).unwrap()
}

fn has(all: &[Text], part: &str) -> bool {
    all.iter().any(|t| t.en.contains(part))
}

#[test]
fn ends_are_told_apart() {
    let a = analyse(input(CASE));
    let ends: Vec<Ended> = a.sessions.iter().map(|s| s.ended).collect();
    assert_eq!(
        ends,
        [
            Ended::Running,
            Ended::Unexpected,
            Ended::Orderly,
            Ended::Unexpected
        ]
    );
    assert_eq!((a.crashes, a.orderly, a.last_crash()), (2, 1, Some(1)));
    let one = session(&a, "one");
    assert!(has(&one.proof, "no shutdown record") && has(&one.proof, "not closed"));
    assert!(has(&one.proof, "3 min 5 s later"), "{:?}", one.proof);
    assert!(has(&one.open, "cannot tell a freeze from a power cut"));
    assert!(has(&session(&a, "two").proof, "has the shutdown record"));
    assert!(session(&a, "two").suspects.is_empty());
}

#[test]
fn the_time_line_belongs_to_its_own_start() {
    let a = analyse(input(CASE));
    let one = session(&a, "one");
    let resume = (one.steps.iter())
        .find(|s| s.text.contains("65535ms"))
        .expect("the switch that did not wake is in the time line");
    assert_eq!((resume.outcome, resume.records), (Outcome::Failed, 7));
    assert!((resume.apart - 195.9).abs() < 0.1, "{}", resume.apart);
    assert!(one.steps.is_sorted_by(|a, b| a.apart >= b.apart));
    // The next start writes the same two warnings as every start.
    assert_eq!(one.after.len(), 2);
    assert!(one.after.is_sorted_by(|a, b| a.apart <= b.apart));
    assert!(one.steps.iter().all(|s| s.at <= one.last));
    assert!(one.after.iter().all(|s| s.at > one.last));
    assert!(session(&a, "two").after.is_empty());
}

#[test]
fn faults_are_given_to_the_right_graphics() {
    let a = analyse(input(CASE));
    let gear = |boot: &str, bdf: &str| {
        let s = session(&a, boot);
        s.gear
            .iter()
            .find(|g| g.hardware.address == bdf)
            .unwrap()
            .clone()
    };
    let inside = gear("one", "0000:73:00.0");
    assert_eq!(inside.role, Role::BuiltIn);
    // One start later the same chip had another address.
    let moved = gear("three", "0000:72:00.0");
    assert_eq!(
        (moved.role, moved.hardware.id),
        (Role::BuiltIn, inside.hardware.id)
    );
    assert_eq!(moved.today, ["0000:73:00.0"]);
    assert_eq!(gear("three", "0000:03:00.0").role, Role::Card);
    let bridge = gear("one", "0000:0f:00.0");
    assert_eq!(bridge.below, ["device 2425 (0000:72:00.0)"]);
    // At another address it says nothing about what hangs on it.
    assert!(gear("three", "0000:0e:00.0").below.is_empty());
    let one = session(&a, "one");
    assert!(
        one.gear
            .iter()
            .all(|g| g.hardware.address != "0000:03:00.0")
    );
}

#[test]
fn suspects_come_with_reasons_and_never_as_proven() {
    let a = analyse(input(CASE));
    let one = session(&a, "one");
    let first = &one.suspects[0];
    assert_eq!(first.subject, "device 2421");
    assert_eq!(first.certainty, Certainty::Likely);
    assert!(has(&first.reasons, "recorded that it failed"));
    assert!(has(&first.reasons, "before 2 of the 2 unexpected ends"));
    let all = a.sessions.iter().flat_map(|s| &s.suspects);
    assert!(all.clone().count() > 3);
    assert!(all.clone().all(|s| s.certainty < Certainty::Strong));
    assert!(all.clone().all(|s| !s.causes.is_empty()));
}

#[test]
fn what_crashes_share_is_compared_with_orderly_starts() {
    let a = analyse(input(CASE));
    let c = &a.common[0];
    assert_eq!((c.near, c.crashes, c.orderly), (2, 2, 0));
    let of = |part: &str| a.common.iter().find(|c| c.title.en.contains(part));
    assert_eq!(of("did not come back from sleep").unwrap().near, 2);
    // A warning of every start preceded no crash by less than an hour.
    assert!(
        a.common
            .iter()
            .all(|c| c.subject != "device 13c0" || c.near == 2)
    );
}

#[test]
fn a_fault_that_orderly_starts_have_too_is_doubted() {
    let more = CASE.replace(
        "two 6 102600.0",
        "two 4 101000.0 kernel: pcieport 0000:0f:00.0: not ready 65535ms after resume; giving up\n\
         two 6 102600.0",
    );
    let more = more.replace(
        "two 6 99670.5 kernel: pci 0000:73",
        "two 6 99670.5 kernel: pci 0000:0f:00.0: [1b21:2421] type 01 class 0x060400 PCIe Switch Upstream Port\n\
         two 6 99670.5 kernel: pci 0000:73",
    );
    let a = analyse(input(&more));
    let s = &session(&a, "one").suspects;
    let bridge = s.iter().find(|s| s.subject == "device 2421").unwrap();
    assert!(has(
        &bridge.doubts,
        "in 1 of 1 sessions that ended in order"
    ));
}

#[test]
fn a_crash_the_kernel_recorded_is_proven() {
    let a = analyse(input(
        "a 5 1 kernel: Linux version 7\n\
         a 0 50 kernel: Kernel panic - not syncing: Fatal exception\n\
         b 5 90 kernel: Linux version 7\n",
    ));
    let s = session(&a, "a");
    assert_eq!(s.ended, Ended::Crashed);
    assert_eq!(s.suspects[0].certainty, Certainty::Proven);
    assert!(has(&s.proof, "Recorded by the system itself"));
}

#[test]
fn an_end_without_any_fault_is_not_called_harmless() {
    let a = analyse(input(
        "a 5 1 kernel: Linux version 7\na 6 50 kernel: usb connected\nb 5 90 kernel: Linux version 7\n",
    ));
    let s = session(&a, "a");
    assert_eq!((s.ended, s.suspects.len()), (Ended::Unexpected, 0));
    assert!(has(&s.open, "does not show there was none"));
}

#[test]
fn what_cannot_be_read_is_said() {
    let mut i = input(CASE);
    i.sessions.drain(..3);
    let a = analyse(i);
    assert!(has(&a.limits, "earlier ones cannot be reached"));
    assert_eq!(a.last_crash(), None);

    let mut i = input(CASE);
    i.faults = Faults::default();
    i.kernel = Some(Why::PermissionDenied);
    let a = analyse(i);
    assert!(has(&a.limits, "kernel's records could not be read"));
    assert!(
        !has(&a.limits, "No unexpected end was found in"),
        "it was not looked for"
    );
    let past = a.sessions.iter().filter(|s| s.ended != Ended::Running);
    assert!(past.clone().count() == 3);
    assert!(
        past.clone()
            .all(|s| s.ended == Ended::Unknown && has(&s.open, "is unknown"))
    );

    let mut i = input(CASE);
    i.log = Some(Why::PermissionDenied);
    assert!(has(
        &analyse(i).limits,
        "Earlier sessions cannot be examined"
    ));
}

#[test]
fn the_last_records_are_kept_or_their_lack_is_named() {
    let a = analyse(input(CASE));
    assert_eq!(
        session(&a, "one").tail,
        [(99_484.0, "game: last words".into())]
    );
    let three = session(&a, "three");
    assert!(three.tail.is_empty() && has(&three.open, "could not be read"));
}

#[test]
fn a_dump_of_the_time_of_the_crash_is_named() {
    let mut i = input(CASE);
    i.dumps.kept = Ok(vec![("later".into(), 110_000.0), ("own".into(), 99_675.0)]);
    let a = analyse(i);
    assert!(has(&session(&a, "one").proof, "pstore/own"));
    assert!(!has(&session(&a, "three").proof, "pstore/"));
}

#[test]
fn a_clock_set_back_is_said_and_keeps_the_order() {
    let mut i = input(CASE);
    i.faults.boots[0].set_back = 3600.0;
    let a = analyse(i);
    let one = session(&a, "one");
    assert!(has(&one.open, "clock was set back"));
    assert!(one.steps.is_sorted_by(|a, b| a.apart >= b.apart));
}

#[test]
fn a_long_storm_is_shortened_and_counted() {
    let mut text = "a 5 1 kernel: Linux version 7\n".to_string();
    for t in 0..100 {
        text += &format!(
            "a 3 {} kernel: something nobody knows number {t}\n",
            10 + t * 5
        );
    }
    text += "b 5 900 kernel: Linux version 7\n";
    let a = analyse(input(&text));
    let s = session(&a, "a");
    assert_eq!((s.steps.len(), s.more, s.counts.2), (STEPS, 40, 100));
    assert!(s.steps.last().unwrap().text.ends_with("number 99"));
}

#[test]
fn times_apart_are_exact_where_it_matters() {
    assert_eq!(span(Lang::En, 126.0), "2 min 6 s");
    assert_eq!(span(Lang::Tr, 6.0), "6,0 sn");
    assert_eq!(span(Lang::En, 7320.0), "2 h 2 min");
}

#[test]
fn every_end_and_role_has_words() {
    for e in [
        Ended::Running,
        Ended::Orderly,
        Ended::Unexpected,
        Ended::Crashed,
        Ended::Unknown,
    ] {
        assert!(!e.text().tr.is_empty() && !e.id().is_empty());
    }
    for r in [Role::Card, Role::BuiltIn, Role::Usb4, Role::Other] {
        assert_ne!(role(r).tr, role(r).en);
    }
}

#[test]
fn a_start_without_a_record_of_the_kernel_has_no_invented_length() {
    let mut i = input(CASE);
    i.sessions[0].span = Some((1_798_233_436.0, 1_798_233_508.0));
    let b = &mut i.faults.boots[0];
    (b.first, b.last, b.up, b.from_start) = (0.0, 0.0, 0.0, false);
    let a = analyse(i);
    assert_eq!(session(&a, "one").ran, 72.0);
}

#[test]
fn a_disk_error_before_the_end_is_in_the_time_line() {
    let mut i = input(CASE);
    i.faults.all.retain(|f| f.boot != "one");
    let error = |at: f64, dev: &str| {
        let text = format!("critical medium error, dev {dev}, sector 4660 op 0x0:(READ)");
        let boot = "one".to_string();
        (
            Other::DiskError,
            Loose {
                at,
                up: at - 1000.0,
                boot,
                text,
            },
        )
    };
    i.faults.other = vec![
        error(99_480.0, "sda"),
        error(99_481.0, "sda"),
        error(99_482.0, "sdb"),
    ];
    let a = analyse(i);
    let one = session(&a, "one");
    let disk: Vec<_> = (one.steps.iter())
        .filter(|s| s.title.en == "Disk read or write error")
        .map(|s| (s.subject.as_str(), s.records))
        .collect();
    assert_eq!(disk, [("sda", 2), ("sdb", 1)]);
    let says = |part: &str| one.open.iter().any(|t| t.en.contains(part));
    assert!(says("heat or USB: 3"));
    assert!(!says("no record of a known fault"));
    assert!(one.suspects.is_empty(), "shown, not accused");
}

#[test]
fn a_device_that_was_not_set_up_is_no_failed_recovery_before_a_crash() {
    let log = "one 5 1000.0 kernel: Linux version 7\n\
        one 3 3900.0 kernel: hid-generic 0003:045E:0745.0002: probe with driver hid-generic failed with error -22\n\
        one 4 3950.0 kernel: demo 0000:a9:00.0: PM: failed to resume: error -5\n\
        one 6 4100.0 demo: last line\n\
        two 5 5000.0 kernel: Linux version 7\n";
    let a = analyse(input(log));
    let of = |title: &str| {
        let all = &session(&a, "one").suspects;
        let hit = all.iter().find(|s| s.title.en.contains(title));
        hit.unwrap_or_else(|| panic!("{title}: {all:?}"))
    };
    let (input, device) = (of("(HID)"), of("power"));
    for s in [input, device] {
        assert!(has(&s.reasons, "A step of the driver or the kernel failed"));
        assert!(!has(&s.reasons, "recover"));
    }
    assert_eq!(input.certainty, Certainty::Unknown);
    assert_eq!(device.certainty, Certainty::Likely);
}
