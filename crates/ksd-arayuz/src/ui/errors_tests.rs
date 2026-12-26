use super::*;
use ksd_olcum::records::{Log, Note, Present, Record as Entry};

fn failed(at: f64, name: &str) -> Entry {
    Entry {
        at,
        priority: 4,
        program: "systemd".into(),
        unit: Some(name.into()),
        note: Some(Note::Failed("exit-code".into())),
        text: format!("{name}: Failed"),
        ..Entry::default()
    }
}

fn disk(at: f64) -> Entry {
    Entry {
        at,
        priority: 3,
        kernel: true,
        program: "kernel".into(),
        text: "I/O error, dev sda, sector 512".into(),
        ..Entry::default()
    }
}

fn state(records: Vec<Entry>) -> State {
    let log = Log {
        records,
        ..Log::default()
    };
    State {
        data: Some(Data {
            incidents: incidents::find(
                &log,
                &faults::find_on(&log, &faults::Host::none()),
                &[],
                &Present::default(),
                1e6,
            ),
            log: None,
            kernel: None,
        }),
        ..State::default()
    }
}

fn sample() -> State {
    state(vec![
        disk(1000.0),
        failed(2000.0, "sync.service"),
        failed(9000.0, "sync.service"),
        failed(9500.0, "run-p1-i2.service"),
    ])
}

#[test]
fn unimportant_ones_are_counted_but_shown_only_on_demand() {
    let mut s = sample();
    assert_eq!(s.visible().len(), 2);
    assert!(overall(&s).2.starts_with("1 "));
    s.toggle_minor();
    assert_eq!(s.visible().len(), 3);
    assert!(s.visible()[2].minor);
}

#[test]
fn an_old_error_is_no_present_alarm() {
    let s = sample();
    let list = s.visible();
    let colour = |a: Area| severity(list.iter().find(|i| i.area == a).unwrap());
    assert_eq!(colour(Area::Disk), -1);
    assert_eq!(colour(Area::Service), 1);
    assert_eq!(overall(&s).0, -1);
    assert_eq!(overall(&state(vec![])).0, 0);
}

#[test]
fn a_filter_leaves_its_area_and_the_first_one_shows_all() {
    let mut s = sample();
    s.choose_area(1);
    assert_eq!(s.visible().len(), 1);
    assert_eq!(s.visible()[0].area, Area::Disk);
    s.choose_area(0);
    assert_eq!(s.visible().len(), 2);
}

#[test]
fn a_heading_stands_only_before_the_first_of_its_kind() {
    let mut s = sample();
    s.toggle_minor();
    let made = items(&s.visible());
    assert!(made.iter().all(|i| !i.heading.is_empty()));
    let twice = [s.visible()[0], s.visible()[0]];
    assert!(items(&twice)[1].heading.is_empty());
}

#[test]
fn the_raw_records_stay_within_reach() {
    let s = sample();
    let at = (s.visible().iter())
        .position(|i| i.area == Area::Service)
        .unwrap();
    // The page of the service first, then its records.
    assert!(matches!(
        s.follow(at, 0),
        Some(Link::Place(Place::Unit { .. }))
    ));
    let Some(Link::Raw(_, _, raw)) = s.follow(at, 1) else {
        panic!("no records");
    };
    assert_eq!(raw.len(), 2);
    assert!(raw[0].text.contains("sync.service") && raw[0].at > raw[1].at);
    assert!(s.follow(99, 0).is_none());
}

#[test]
fn an_unreadable_log_is_not_a_clean_one() {
    let mut s = state(vec![]);
    let quiet = note(&s, 0);
    s.data.as_mut().unwrap().log = Some(Why::PermissionDenied);
    assert_ne!(note(&s, 0), quiet);
    assert_eq!(overall(&s).0, -1);
}
