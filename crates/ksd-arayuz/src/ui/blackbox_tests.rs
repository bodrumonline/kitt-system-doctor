use ksd_teshis::crash::Ended;
use ksd_teshis::crash::example::tape;
use slint::Model;

use super::*;

fn unit(load: &str, active: &str, file: &str) -> Result<UnitState, Why> {
    Ok(UnitState {
        load: load.into(),
        active: active.into(),
        file: file.into(),
        ..UnitState::default()
    })
}

fn found(unit: Result<UnitState, Why>, runs: bool) -> Found {
    Found {
        unit,
        runs,
        files: 1,
        bytes: 440_000,
        tapes: vec![tape()],
        lost: 0,
        unreadable: false,
    }
}

fn state(f: Found) -> State {
    State {
        found: Some(f),
        ..State::default()
    }
}

#[test]
fn off_unknown_and_not_installed_are_three_things() {
    let mode = |u, runs| found(u, runs).mode();
    assert_eq!(
        mode(unit("loaded", "inactive", "disabled"), false),
        Mode::Off
    );
    assert_eq!(
        mode(unit("loaded", "active", "disabled"), true),
        Mode::Running
    );
    assert_eq!(
        mode(unit("not-found", "inactive", ""), false),
        Mode::NotInstalled
    );
    assert_eq!(mode(Err(Why::TimedOut), false), Mode::Unknown);
    // Started in a terminal: running, whatever systemd says.
    assert_eq!(mode(unit("not-found", "inactive", ""), true), Mode::Running);
}

#[test]
fn buttons_ask_for_the_opposite_of_what_is() {
    let asks = |f: Found, own| state(f).request(own).map(|r| r.action);
    let off = || found(unit("loaded", "inactive", "disabled"), false);
    let on = || found(unit("loaded", "active", "enabled"), true);
    assert_eq!(asks(off(), false), Some(Action::Start));
    assert_eq!(asks(on(), false), Some(Action::Stop));
    assert_eq!(asks(off(), true), Some(Action::Enable));
    assert_eq!(asks(on(), true), Some(Action::Disable));
    assert!(
        State::default().request(false).is_none(),
        "nothing read yet"
    );
    let r = state(off()).request(false).unwrap();
    assert_eq!((r.name.as_str(), r.scope), (UNIT, ServiceScope::User));
}

#[test]
fn the_page_says_who_can_stop_it() {
    let names =
        |f: &Found| -> Vec<String> { lines(f).iter().map(|l| l.name.to_string()).collect() };
    let terminal = names(&found(unit("loaded", "inactive", "disabled"), true));
    let own = names(&found(unit("loaded", "active", "disabled"), true));
    assert_eq!(terminal.len(), own.len() + 1);
    let mut f = found(unit("loaded", "active", "disabled"), true);
    f.lost = 2;
    assert!(lines(&f).last().unwrap().body.lines().count() == 3);
}

#[test]
fn an_open_recording_runs_only_when_it_is_the_newest() {
    let ends = |newest, runs| row(&tape(), newest, runs, Lang::En).e;
    assert_ne!(ends(true, true), ends(true, false));
    assert_eq!(ends(false, true), ends(true, false));
}

#[test]
fn curves_have_one_scale_and_gaps() {
    let r = Recording::new(tape(), vec![], None, Ended::Unknown);
    let all = r.curves(300.0);
    let of = |id: &str| curve(all.iter().find(|c| c.id == id).unwrap(), Lang::En);
    let cpu = of("cpu");
    assert_eq!((cpu.kind, cpu.values.row_count()), (0, graph::SLOTS));
    assert!(cpu.values.iter().all(|v| (0.0..=1.0).contains(&v)));
    let asleep = of("gpu0-load");
    assert!(asleep.values.iter().all(|v| v < 0.0), "a gap, not a zero");
    assert!(!asleep.peak.contains('0'), "{}", asleep.peak);
}
