use super::*;

const DELAY: Option<Duration> = Some(Duration::from_secs(5));

fn at(start: Instant, secs: u64) -> Instant {
    start + Duration::from_secs(secs)
}

#[test]
fn idle_card_rests_longer_than_its_autosuspend_delay() {
    let t = Instant::now();
    let mut r = Rest::default();
    for s in 0..3 {
        r.after_read(at(t, s), true, DELAY);
        assert!(!r.is_resting(at(t, s)), "second {s}");
    }
    r.after_read(at(t, 3), true, DELAY);
    assert!(r.is_resting(at(t, 9)));
    assert!(!r.is_resting(at(t, 10)));
    // Still awake and idle: rest again after a single read.
    r.after_read(at(t, 10), true, DELAY);
    assert!(r.is_resting(at(t, 11)));
}

#[test]
fn load_restarts_the_settle_time() {
    let t = Instant::now();
    let mut r = Rest::default();
    r.after_read(t, true, DELAY);
    r.after_read(at(t, 2), false, DELAY);
    r.after_read(at(t, 4), true, DELAY);
    assert!(!r.is_resting(at(t, 4)));
}

#[test]
fn pinned_card_is_always_read() {
    let t = Instant::now();
    let mut r = Rest::default();
    for s in 0..10 {
        r.after_read(at(t, s), true, None);
        assert!(!r.is_resting(at(t, s)));
    }
}
