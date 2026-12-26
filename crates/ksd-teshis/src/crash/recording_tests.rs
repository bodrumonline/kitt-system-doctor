use ksd_olcum::reading::Why;
use ksd_olcum::tape::Tape;

use super::super::example::{CASE, input, recorded, tape};
use super::super::{Ended, Past, analyse};
use super::*;
use crate::text::Text;

fn has(all: &[Text], part: &str) -> bool {
    all.iter().any(|t| t.en.contains(part))
}

fn crashed(tape: Tape) -> Recording {
    Recording::new(tape, vec![], Some(98_484.7), Ended::Unexpected)
}

fn past<'a>(all: &'a [Past], boot: &str) -> &'a Past {
    all.iter().find(|p| p.boot == boot).unwrap()
}

#[test]
fn it_belongs_to_the_start_it_was_made_in() {
    let a = analyse(recorded());
    let one = past(&a.sessions, "one");
    let r = one.recording.as_ref().unwrap();
    assert!(r.at_end && (r.rest - 3.3).abs() < 0.01);
    assert!(has(&one.proof, "3.3 s before the last known record"));
    assert!(!has(&one.open, "no recording of the black box"));
    assert!(past(&a.sessions, "two").recording.is_none());
    assert!(past(&a.sessions, "three").recording.is_none());
    assert!(has(
        &past(&a.sessions, "three").open,
        "does not show there was no fault"
    ));
    let a = analyse(input(CASE));
    assert!(has(
        &past(&a.sessions, "one").open,
        "no recording of the black box"
    ));
}

#[test]
fn a_device_that_never_woke_and_a_lost_message_are_named() {
    let a = analyse(recorded());
    let one = past(&a.sessions, "one");
    let r = one.recording.as_ref().unwrap();
    assert!(has(
        &r.notes,
        "device 2421 (0000:0f:00.0): at the last measurement it had been trying to wake up for 3 min"
    ));
    assert_eq!(r.extra.len(), 1);
    assert!(has(&r.notes, "found only in the black box: 1"));
    let lost = |s: &&super::super::Step| s.text.contains("flip_done timed out");
    assert_eq!(one.steps.iter().filter(lost).count(), 1);
    assert!(!has(&r.notes, "out of the ordinary"));
    let sleeps = r.sleeps();
    assert_eq!(sleeps.len(), 1);
    assert_eq!((sleeps[0].2, sleeps[0].3), ('S', 'r'));
}

#[test]
fn quiet_values_are_no_proof_of_health() {
    let mut t = tape();
    for s in &mut t.samples {
        s.power = "SSA".into();
    }
    t.events.clear();
    let r = crashed(t);
    assert!(has(&r.notes, "does not show the hardware is sound"));
    assert!(has(
        &r.open,
        "last seconds before a freeze or a power cut may be missing"
    ));
}

#[test]
fn heat_memory_and_waiting_are_facts_not_causes() {
    let mut t = tape();
    let n = t.samples.len();
    t.samples[n - 3].celsius = Ok(97.0);
    t.samples[n - 2].free = Ok(300.0);
    t.samples[n - 2].waits.io_all = Ok(85.0);
    t.samples[n - 1].cards[1].load = Err(Why::TimedOut);
    // Half an hour ago is another story.
    t.samples[0].waits.memory_all = Ok(99.0);
    let r = crashed(t);
    assert!(has(
        &r.notes,
        "97 °C in the last minutes. A high temperature alone is no proof"
    ));
    assert!(has(&r.notes, "300 MiB were left"));
    assert!(has(&r.notes, "waited for the disk 85 %"));
    assert!(has(
        &r.notes,
        "device 13c0 (0000:73:00.0): in the last 1 measurements the driver did not answer"
    ));
    assert!(!has(&r.notes, "waited for memory"));
}

#[test]
fn one_that_was_stopped_before_the_end_says_so() {
    let mut t = tape();
    t.samples.truncate(100);
    let up = t.last();
    t.ended = Some((up + 1001.0, up + 1.0));
    let r = crashed(t.clone());
    assert!(!r.at_end && has(&r.open, "stopped 21 min"));
    // Without the mark it was killed or its disk failed.
    t.ended = None;
    let r = crashed(t.clone());
    assert!(!r.at_end && has(&r.open, "fell silent"));
    assert!(
        !has(&r.notes, "hardware is sound"),
        "it did not see the end"
    );
    let r = Recording::new(t, vec![], Some(98_484.7), Ended::Orderly);
    assert!(has(&r.open, "no mark of its end"));
}

#[test]
fn damage_and_gaps_are_said() {
    let mut t = tape();
    t.damaged = 2;
    t.samples.drain(100..200);
    let r = crashed(t);
    assert!(has(&r.open, "2 lines") && has(&r.open, "gap of 8 min 25 s"));
    let mut t = tape();
    t.samples.drain(100..200);
    t.samples[100].slept = true;
    assert!(!has(&crashed(t).open, "gap of"), "the computer slept");
}

#[test]
fn curves_have_gaps_where_nothing_was_measured() {
    let r = crashed(tape());
    let late = r.curves(300.0);
    let of = |id: &str| late.iter().find(|c| c.id == id).unwrap();
    assert!(late.iter().all(|c| c.points.len() == POINTS));
    let cpu = of("cpu");
    assert!(cpu.points.iter().all(|p| p.is_ok()));
    assert_eq!(cpu.last, *cpu.points.last().unwrap());
    let asleep = of("gpu0-load");
    assert!(asleep.points.iter().all(|p| *p == Err(Why::Asleep)));
    assert_eq!(asleep.peak, Err(Why::Asleep));
    assert_eq!(of("gpu1-power").last, Err(Why::NotReported));
    let all = r.curves(1800.0);
    assert_eq!(all[0].points.len(), POINTS);
    assert!(all[0].points.iter().all(|p| p.is_ok()));
    let mut t = tape();
    t.samples.drain(330..340);
    let cpu = &crashed(t).curves(300.0)[0];
    assert_eq!(cpu.points.iter().filter(|p| p.is_err()).count(), 10);
}

#[test]
fn a_start_the_log_never_had_is_known_from_the_black_box() {
    let mut i = input(CASE);
    let mut t = tape();
    t.head.boot = "volatile".into();
    super::super::add_recorded(&mut i.sessions, std::slice::from_ref(&t));
    i.tapes = vec![t];
    i.tapes_lost = 1;
    let a = analyse(i);
    let v = past(&a.sessions, "volatile");
    assert_eq!(v.ended, Ended::Unknown);
    assert!((v.ran - 98_481.7).abs() < 0.1, "as long as it was measured");
    let r = v.recording.as_ref().unwrap();
    assert!(r.at_end && !has(&r.notes, "record of the log"));
    assert!(has(&a.limits, "1 files of the black box could not be read"));
}
