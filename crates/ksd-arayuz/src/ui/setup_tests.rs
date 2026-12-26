use ksd_teshis::crash::analyse;
use ksd_teshis::crash::example::{CASE, input};

use super::*;

fn state(key: Key) -> State {
    State {
        key: REPORTABLE.iter().position(|k| *k == key).unwrap(),
        ..State::default()
    }
}

#[test]
fn a_time_is_read_as_it_is_shown() {
    let at = typed_time("26.12.2026 02:45").unwrap();
    assert_eq!(shown_time(at), "26.12.2026 02:45");
    for bad in [
        "",
        "26.12.2026",
        "2026-12-26 02:45",
        "31.02.2026 10:00",
        "1.1.2026 25:00",
    ] {
        assert_eq!(typed_time(bad), None, "{bad}");
    }
}

#[test]
fn only_a_whole_report_is_taken() {
    let a = analyse(input(CASE));
    let now = typed_time("26.12.2026 04:00").unwrap();
    let when = "26.12.2026 02:45";
    let s = state(Key::MemorySpeed);
    let told = s.entry(&a, " 6000 ", "4800", when, now).unwrap();
    assert_eq!((told.before.as_str(), told.device), ("6000", None));
    assert_eq!(s.entry(&a, "6000", " ", when, now), Err(Note::NoValue));
    assert_eq!(
        s.entry(&a, "", &"9".repeat(81), when, now),
        Err(Note::NoValue)
    );
    assert_eq!(s.entry(&a, "", "4800", "yesterday", now), Err(Note::NoTime));
    let late = "27.12.2026 02:45";
    assert_eq!(s.entry(&a, "", "4800", late, now), Err(Note::NoTime));

    let mut s = state(Key::RuntimeControl);
    let told = s.entry(&a, "auto", "on", when, now).unwrap();
    assert_eq!(told.device.unwrap().0, (0x1b21, 0x2421));
    s.device = 9;
    assert_eq!(s.entry(&a, "auto", "on", when, now), Err(Note::NoValue));
}

#[test]
fn a_value_nobody_measured_is_shown_as_missing() {
    let a = analyse(input(CASE));
    let agesa = a.setup.items.iter().find(|i| i.key == Key::Agesa).unwrap();
    let r = row(agesa, Lang::En);
    assert!(r.c.starts_with("—") && r.c.contains("administrator"));
}

#[test]
fn a_damaged_file_is_named() {
    let mut s = State::default();
    s.take(Err(io::ErrorKind::InvalidData.into()));
    assert!(s.message().contains("setups.json"));
    s.take(Ok(Notes::default()));
    assert_eq!(s.message(), "");
}
