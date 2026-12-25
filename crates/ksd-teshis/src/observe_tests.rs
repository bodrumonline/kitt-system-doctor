use super::*;

#[test]
fn cancelling_ends_the_observation_at_once() {
    let started = Instant::now();
    assert!(observe(&Options::default(), &AtomicBool::new(true)).is_none());
    assert!(started.elapsed() < Duration::from_secs(1));
}

#[test]
fn retries_count_only_when_the_driver_reports_them() {
    let at = |sent, retries, failed| WifiCounters {
        sent: Some(sent),
        retries: Some(retries),
        failed: Some(failed),
        ..WifiCounters::default()
    };
    assert_eq!(repeated(at(100, 10, 0), at(200, 35, 5)), Some(0.3));
    assert_eq!(repeated(at(100, 0, 0), at(200, 0, 0)), None);
    assert_eq!(repeated(at(100, 10, 0), at(110, 20, 0)), None);
}

#[test]
fn a_glimpse_of_the_channel_is_not_a_measurement() {
    let at = |active, busy| WifiCounters {
        channel_active_ms: Some(active),
        channel_busy_ms: Some(busy),
        ..WifiCounters::default()
    };
    assert_eq!(channel_busy(at(0, 0), at(110, 90)), None);
    assert_eq!(channel_busy(at(1000, 100), at(9000, 6500)), Some(0.8));
}
