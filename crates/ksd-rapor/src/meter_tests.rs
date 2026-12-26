use super::*;

#[test]
fn missing_samples_do_not_lower_the_average() {
    let mut log = Log::default();
    log.add("a", Unit::Percent, Ok(40.0));
    log.add("a", Unit::Percent, Err(Why::ReadFailed));
    log.add("a", Unit::Percent, Ok(60.0));
    log.add("b", Unit::Percent, Err(Why::Asleep));
    let s = log.done();
    let a = s[0].stat.unwrap();
    assert_eq!(
        (a.mean, a.min, a.max, a.last, a.samples),
        (50.0, 40.0, 60.0, 60.0, 2)
    );
    assert_eq!(s[1].stat, Err(Why::Asleep));
}

#[test]
fn gaps_in_the_window_history_are_not_values() {
    let s = Stat::of([f64::NAN, 10.0, f64::INFINITY, 20.0]).unwrap();
    assert_eq!((s.mean, s.samples), (15.0, 2));
    assert_eq!(Stat::of([f64::NAN]), None);
}

#[test]
fn an_empty_window_has_no_averages() {
    let m = of_window(&Snapshot::default());
    let load = m.series.iter().find(|s| s.key == "cpu.load");
    assert!(load.is_none_or(|s| s.stat.is_err()));
}

#[test]
fn a_cancelled_measurement_ends_at_once() {
    let progress = Progress::default();
    progress.cancel();
    let started = Instant::now();
    assert!(matches!(run(300, false, &progress), Err(Stop::Cancelled)));
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[test]
fn measures_this_computer() {
    let m = run(1, false, &Progress::default()).ok().unwrap();
    assert!((0.9..5.0).contains(&m.secs));
    let load = m.series.iter().find(|s| s.key == "cpu.load").unwrap();
    assert!((0.0..=100.0).contains(&load.stat.unwrap().mean));
    assert!(!m.processes.is_empty());
}
