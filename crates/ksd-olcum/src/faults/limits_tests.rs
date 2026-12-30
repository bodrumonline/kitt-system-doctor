use super::*;

#[test]
fn a_burst_ends_after_a_quiet_minute() {
    let t = [0.0, 10.0, 20.0];
    assert!(burst(&t, 20.0));
    assert!(burst(&t, 20.0 + QUIET - 0.1));
    assert!(!burst(&t, 20.0 + QUIET));
    // The clock was set back: nothing is known about now.
    assert!(!burst(&t, 19.0));
}

#[test]
fn two_strokes_are_no_burst_and_three_are() {
    assert!(!burst(&[], 1.0));
    assert!(!burst(&[0.0], 1.0));
    assert!(!burst(&[0.0, 10.0], 11.0));
    assert!(burst(&[0.0, 10.0, 20.0], 21.0));
}

#[test]
fn many_lines_at_one_moment_are_one_stroke() {
    let lines: Vec<f64> = (0..50).map(|i| f64::from(i) * 0.01).collect();
    assert!(!burst(&lines, 1.0));
    assert!(!burst(&[0.0, 0.9, 1.8], 2.0));
    assert!(burst(&[0.0, 1.0, 2.0], 2.0));
}

#[test]
fn strokes_too_far_apart_are_not_one_burst() {
    assert!(burst(&[0.0, TOGETHER, 2.0 * TOGETHER], 121.0));
    assert!(!burst(&[0.0, TOGETHER + 0.1, 2.0 * TOGETHER], 121.0));
}

#[test]
fn a_slow_run_is_measured_at_its_borders() {
    let t = [0.0, 30.0, 60.0];
    assert!(run(&t, 60.0 + FRESH));
    assert!(!run(&t, 60.1 + FRESH));
    assert!(!run(&[0.0, 30.0, 59.9], 61.0));
    assert!(!run(&[0.0, 60.0], 61.0));
    // The first one is too old to count.
    assert!(run(&[0.0, 1700.0, 1800.0], RECENT));
    assert!(!run(&[0.0, 1700.0, 1801.0], RECENT + 1.0));
}
