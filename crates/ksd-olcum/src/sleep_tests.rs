use super::*;

#[test]
fn a_sleep_is_noticed_once() {
    let mut s = Sleep {
        asleep: Duration::from_secs(100),
    };
    assert!(!s.compare(Duration::from_millis(100_004)));
    assert!(s.compare(Duration::from_secs(3700)));
    assert!(!s.compare(Duration::from_secs(3700)));
}

#[test]
fn a_running_computer_does_not_sleep() {
    assert!(!Sleep::default().noticed());
}
