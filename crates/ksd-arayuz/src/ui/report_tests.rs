use std::fs;
use std::thread;
use std::time::{Duration, Instant};

use ksd_olcum::Snapshot;

use super::*;

fn wait(s: &mut State, done: impl Fn(&State) -> bool) {
    let started = Instant::now();
    while !done(s) {
        assert!(started.elapsed() < Duration::from_secs(60));
        s.poll();
        thread::sleep(Duration::from_millis(10));
    }
}

fn nothing() -> Window {
    Window {
        snapshot: Arc::new(Snapshot::default()),
        report: None,
    }
}

#[test]
fn every_kind_of_the_page_is_reachable() {
    let mut s = State::default();
    let kinds: Vec<&str> = (0..KINDS.len())
        .map(|i| {
            s.pick_kind(i);
            s.choice().kind.id()
        })
        .collect();
    assert_eq!(
        kinds,
        [
            "full", "problems", "network", "hardware", "errors", "crash", "software", "single",
            "custom"
        ]
    );
    s.pick_kind(99);
    assert_eq!(s.choice().kind, Kind::Custom);
}

#[test]
fn names_need_a_second_click() {
    let mut s = State::default();
    assert!(s.choice().anonymous);
    s.toggle_anonymous();
    assert!(s.choice().anonymous && s.asking);
    s.answer(false);
    assert!(s.choice().anonymous && !s.asking);
    // An answer nobody asked for changes nothing.
    s.answer(true);
    assert!(s.choice().anonymous);
    s.toggle_anonymous();
    s.answer(true);
    assert!(!s.choice().anonymous);
    s.toggle_anonymous();
    assert!(s.choice().anonymous && !s.asking);
}

#[test]
fn sections_can_be_left_out() {
    let mut s = State::default();
    assert_eq!(s.choice().areas, Area::ALL);
    s.toggle_part(0);
    s.toggle_part(99);
    assert_eq!(s.choice().areas, Area::ALL[1..]);
}

#[test]
fn nothing_is_measured_or_saved_unasked() {
    let mut s = State::default();
    s.pick_kind(3);
    s.pick_format(2);
    s.save("/nonexistent");
    assert!(!s.poll());
    assert!(s.run.is_none() && s.saving.is_none() && s.for_ai().is_none());
    assert!(!s.latency);
}

#[test]
fn a_long_measurement_can_be_cancelled() {
    let mut s = State {
        duration: 4,
        ..State::default()
    };
    s.begin(nothing(), false, ("", ""));
    let progress = s.run.as_ref().unwrap().progress.clone();
    s.cancel();
    assert!(progress.cancelled() && s.run.is_none());
    assert!(matches!(s.message, Some(Message::Cancelled)));
    s.poll();
    assert!(s.drawn.is_none());
}

#[test]
fn makes_saves_and_compares_a_report() {
    let folder = std::env::temp_dir().join(format!("ksd-test-page-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let at = folder.to_string_lossy().into_owned();
    let mut s = State::default();
    s.begin(nothing(), false, ("", ""));
    wait(&mut s, |s| s.drawn.is_some() && s.drawing.is_none());
    assert!(s.for_ai().unwrap().contains("\n# "));

    let json = Format::ALL.iter().position(|f| *f == Format::Json).unwrap();
    s.pick_format(json);
    assert!(s.doc().is_none(), "the old one must not be saved now");
    wait(&mut s, |s| s.drawing.is_none());
    for _ in 0..2 {
        s.save(&at);
        wait(&mut s, |s| s.saving.is_none());
        assert!(s.saved().is_some(), "{:?}", s.message);
    }
    s.duration = 1;
    s.message = None;
    assert!(!s.status().1.is_empty());

    s.compare(true, &at);
    assert!(s.drawn.is_none());
    let files: Vec<String> = (0..2)
        .map(|i| s.found(i).unwrap().to_string_lossy().into_owned())
        .collect();
    s.begin(nothing(), false, (&files[0], &files[1]));
    wait(&mut s, |s| s.drawn.is_some());
    assert_eq!(s.doc().unwrap().kind, Kind::Comparison);

    s.begin(nothing(), false, (&files[0], "/nonexistent.json"));
    wait(&mut s, |s| s.message.is_some());
    assert!(matches!(
        s.message,
        Some(Message::Wrong(true, Wrong::Unreadable))
    ));
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_folder_that_does_not_exist_is_named() {
    let (level, text) = message(&Message::NotSaved(io::ErrorKind::NotFound.into()));
    assert_eq!(level, 2);
    assert!(text.contains("klasör yok") || text.contains("no such folder"));
}

#[test]
fn files_are_listed_by_day_and_kind() {
    let label = file_label(Path::new("/x/ksd-full-20261225-140309.json"));
    assert!(label.starts_with("25.12.2026 14:03 · "), "{label}");
    assert_eq!(file_label(Path::new("/x/ksd-özel.json")), "ksd-özel");
    assert_eq!(file_label(Path::new("/x/ksd-a-é-ü.json")), "ksd-a-é-ü");
}

#[test]
fn the_crash_page_leads_to_its_report_without_starting_it() {
    let mut s = State::default();
    s.choose_crash();
    assert_eq!(s.choice().kind, Kind::Crash);
    assert!(s.run.is_none());
}
