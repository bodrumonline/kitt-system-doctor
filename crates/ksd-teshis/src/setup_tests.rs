use super::*;
use crate::crash::example::{CASE, input, setup};
use crate::crash::{Ended, analyse};

const NOW: f64 = 120_000.0;
const SWITCH: (u16, u16) = (0x1b21, 0x2421);

fn told(key: Key, at: f64, before: &str, after: &str) -> Told {
    let device = (key == Key::RuntimeControl).then(|| (SWITCH, "device 2421".to_string()));
    Told {
        at,
        key,
        device,
        before: before.into(),
        after: after.into(),
    }
}

fn case() -> Analysis {
    analyse(input(CASE))
}

/// The time between the last crash and the present start.
fn changed(a: &Analysis) -> f64 {
    (a.sessions[1].last + a.sessions[0].first) / 2.0
}

fn change(g: &Group, key: Key) -> &Change {
    g.changes.iter().find(|c| c.key == key).unwrap()
}

fn says(g: &Group, what: &str) -> bool {
    g.verdict.iter().any(|t| t.en.contains(what))
}

#[test]
fn a_new_firmware_is_found_in_the_log_alone() {
    let a = case();
    let all = compare(&a, &Notes::default(), NOW);
    assert_eq!(all.len(), 1);
    let bios = change(&all[0], Key::Bios);
    assert_eq!(
        (bios.before.as_str(), bios.after.as_str()),
        ("1.A82", "1.A94")
    );
    assert_eq!(bios.check, Check::Same);
    assert!(bios.basis.log && !bios.basis.told);
    assert!(!all[0].changes.iter().any(|c| c.key == Key::Kernel));
}

#[test]
fn reported_changes_are_checked_against_today_and_marked_as_reported() {
    let a = case();
    let at = changed(&a);
    let notes = Notes {
        told: vec![
            told(Key::Bios, at, "1.a82", "1.A94"),
            told(Key::Agesa, at, "", "ComboAm5PI 1.3.0.1f Patch A"),
            told(Key::MemorySpeed, at, "6000 MT/s", "4800 MT/s"),
            told(Key::RuntimeControl, at, "auto", "on"),
        ],
        ..Notes::default()
    };
    let all = compare(&a, &notes, NOW);
    assert_eq!(all.len(), 1, "made together");
    let g = &all[0];
    assert_eq!(g.changes.len(), 4, "the firmware is one change, not two");
    let bios = change(g, Key::Bios);
    assert!(bios.basis.log && bios.basis.told);
    let memory = change(g, Key::MemorySpeed);
    assert_eq!(memory.check, Check::Same, "the unit makes no difference");
    assert_eq!(memory.basis.id(), "reported");
    assert_eq!(change(g, Key::RuntimeControl).check, Check::Same);
    assert_eq!(change(g, Key::Agesa).check, Check::Open);
    // Three, because the vendor's part comes with the firmware.
    assert!(says(g, "3 changes were made close together"));

    let wrong = Notes {
        told: vec![told(Key::MemorySpeed, at, "6000", "5600")],
        ..Notes::default()
    };
    let all = compare(&a, &wrong, NOW);
    let memory = change(&all[0], Key::MemorySpeed);
    assert_eq!(memory.check, Check::Other("4800".into()));
}

#[test]
fn a_quiet_hour_is_no_solution() {
    let a = case();
    let g = &compare(&a, &Notes::default(), NOW)[0];
    assert_eq!((g.before.crashes, g.after.crashes), (2, 0));
    assert!(g.before.ran > 0.0 && g.after.starts == 1);
    assert!(says(g, "Too early to tell") && says(g, "does not prove they are gone"));
    assert!(!says(g, "points to an improvement"));
    let gone = g.rows.iter().find(|r| r.subject.contains("2421")).unwrap();
    assert!(gone.before > 0 && gone.after == 0);
}

#[test]
fn a_long_quiet_time_points_to_an_improvement_but_proves_nothing() {
    let mut a = case();
    a.sessions[0].ran = 50.0 * a.sessions.iter().map(|s| s.ran).sum::<f64>();
    let g = &compare(&a, &Notes::default(), NOW)[0];
    assert!(says(g, "points to an improvement; it is no proof"));
}

#[test]
fn a_crash_after_the_change_is_said_first() {
    let mut a = case();
    a.sessions[0].ended = Ended::Unexpected;
    let g = &compare(&a, &Notes::default(), NOW)[0];
    assert!(g.verdict[0].en.contains("the problem goes on"));
}

#[test]
fn without_a_crash_before_nothing_is_compared() {
    let mut a = case();
    for s in &mut a.sessions {
        s.ended = Ended::Orderly;
    }
    let g = &compare(&a, &Notes::default(), NOW)[0];
    assert!(g.verdict[0].en.contains("nothing to compare"));
}

#[test]
fn a_counter_is_split_into_old_and_new() {
    let a = case();
    let alone = &compare(&a, &Notes::default(), NOW)[0].counters[0];
    assert_eq!((alone.now, alone.earlier), (88, None));
    let notes = Notes {
        saved: vec![setup("1.A82", "6000", "auto", 90_000.0)],
        ..Notes::default()
    };
    let g = compare(&a, &notes, NOW);
    let c = &g[0].counters[0];
    assert_eq!((c.now, c.earlier), (88, Some((90_000.0, 86))));
}

#[test]
fn saved_setups_show_changes_nobody_reported() {
    let a = case();
    let notes = Notes {
        saved: vec![setup("1.A82", "6000", "auto", changed(&a))],
        ..Notes::default()
    };
    let g = &compare(&a, &notes, NOW)[0];
    let power = change(g, Key::RuntimeControl);
    assert_eq!(power.device.as_deref(), Some("device 2421"));
    assert!(power.basis.saved && !power.basis.log);
    assert!(change(g, Key::Bios).basis.log);
    assert_eq!(g.changes.len(), 3);
}

#[test]
fn an_old_saved_setup_does_not_blur_a_time_the_log_knows() {
    let a = case();
    let notes = Notes {
        saved: vec![setup("1.A82", "6000", "auto", 90_000.0)],
        ..Notes::default()
    };
    let g = &compare(&a, &notes, NOW)[0];
    assert_eq!(
        (g.before.to, g.after.from),
        (a.sessions[1].last, a.sessions[0].first)
    );
    assert_eq!(g.before.crashes, 2);
    assert!(says(g, "two saved setups"));
}

#[test]
fn a_missing_card_is_not_taken_for_another_one() {
    let now = setup("a", "1", "on", 1.0);
    let mut two = now.clone();
    let mut twin_of = two.items[3].clone();
    twin_of.part.as_mut().unwrap().bdf = "0000:20:00.0".into();
    two.items.push(twin_of);
    assert!(twin(&now.items[3], &now.items, &two.items).is_none());
    assert!(twin(&now.items[3], &now.items, &now.items).is_some());
}

#[test]
fn changes_far_apart_are_compared_by_themselves() {
    let a = case();
    let long_ago = a.sessions.last().unwrap().first - 5.0 * DAY;
    let notes = Notes {
        told: vec![told(Key::Mesa, long_ago, "26.1", "26.2")],
        ..Notes::default()
    };
    let all = compare(&a, &notes, NOW);
    assert_eq!(all.len(), 2);
    assert_eq!(all[0].changes[0].key, Key::Bios, "the newest is first");
    assert!(all[0].before.from >= long_ago);
}

#[test]
fn values_are_shown_with_their_unit() {
    assert_eq!(value(Key::MemorySpeed, "4800", Lang::En), "4800 MT/s");
    assert_eq!(value(Key::MemorySize, "68719476736", Lang::Tr), "64,0 GiB");
    assert_eq!(value(Key::LinkWidth, "8/16", Lang::En), "x8/x16");
    assert_eq!(value(Key::KernelOptions, "", Lang::En), "none");
    for k in Key::ALL {
        assert!(!label(*k).tr.is_empty() && !label(*k).en.is_empty());
    }
}
