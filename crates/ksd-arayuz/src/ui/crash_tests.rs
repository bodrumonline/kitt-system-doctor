use ksd_teshis::crash::example::{CASE, input};

use super::*;

fn state() -> State {
    State {
        data: Some(crash::analyse(input(CASE))),
        ..State::default()
    }
}

#[test]
fn the_latest_crash_is_chosen_until_the_user_picks_another() {
    let mut s = state();
    assert_eq!(s.past().unwrap().boot, "three");
    s.choose(3);
    assert_eq!(s.past().unwrap().boot, "one");
    s.choose_section(2);
    s.latest();
    assert_eq!((s.section, s.past().unwrap().boot.as_str()), (0, "three"));
}

#[test]
fn the_page_never_turns_green_for_want_of_records() {
    let mut a = crash::analyse(input(CASE));
    let (level, head, below) = overall(&a);
    assert!(level == 1 && head.contains(':') && below.contains('4'));
    a.sessions.retain(|s| !s.ended.is_crash());
    assert_eq!(overall(&a).0, -1);
}

#[test]
fn steps_count_back_before_the_end_and_forward_after_it() {
    let s = state();
    let p = s.past().unwrap();
    let before = step(&p.steps[0], true, Lang::En);
    assert!(before.apart.starts_with('-') && !before.text.is_empty());
    assert!(!before.device.is_empty() && before.detail.contains("0000:"));
}

#[test]
fn a_moved_device_is_shown_with_its_address_of_today() {
    let s = state();
    let all = &s.past().unwrap().gear;
    let moved = all.iter().find(|g| g.hardware.address == "0000:72:00.0");
    let line = gear(moved.unwrap(), Lang::En);
    assert!(line.body.contains("0000:73:00.0") && line.body.contains("1002:13c0"));
}

#[test]
fn records_open_newest_first() {
    let mut s = state();
    assert!(s.records().is_none(), "they could not be read");
    s.choose(3);
    let (_, _, records) = s.records().unwrap();
    assert_eq!(records[0].text, "game: last words");
    let (title, below, raw) = s.follow(0).unwrap();
    assert!(!title.is_empty() && below.contains("event-"));
    assert!(raw[0].at > raw[raw.len() - 1].at);
    assert!(s.follow(99).is_none());
}

#[test]
fn only_devices_that_matter_are_listed() {
    let s = state();
    let a = s.data.as_ref().unwrap();
    let shown: Vec<&str> = (a.devices.iter())
        .filter(|d| worth_showing(d, a))
        .map(|d| d.bdf.as_str())
        .collect();
    assert_eq!(shown.len(), 4, "the bridge had a fault, so it is there");
    let inside = a.devices.iter().find(|d| d.role == Role::BuiltIn).unwrap();
    assert!(
        device(inside, &a.devices, Lang::En)
            .body
            .contains("HDMI-A-2")
    );
}
