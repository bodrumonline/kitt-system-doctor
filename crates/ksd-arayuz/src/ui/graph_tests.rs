use super::*;

fn values(m: ModelRc<f32>) -> Vec<f32> {
    m.iter().collect()
}

#[test]
fn unmeasured_samples_become_a_gap_and_never_nan() {
    let v = values(norm_f32(&VecDeque::from([50.0, f32::NAN, 0.0]), 100.0));
    assert_eq!(v.len(), SLOTS);
    assert_eq!(v[SLOTS - 3..], [0.5, GAP, 0.0]);
}

#[test]
fn time_before_the_first_sample_is_a_gap() {
    let v = values(norm_f64(&VecDeque::from([1.0]), 1.0));
    assert!(v[..SLOTS - 1].iter().all(|x| *x == GAP));
    assert_eq!(v[SLOTS - 1], 1.0);
}

#[test]
fn the_same_values_keep_their_model() {
    let quiet = VecDeque::from([0.0, 0.0]);
    let first = norm_f64(&quiet, 1.0);
    assert!(norm_f64(&quiet, 1.0) == first);
    assert!(norm_f64(&VecDeque::from([0.0, 1.0]), 1.0) != first);
}

#[test]
fn a_line_is_painted_where_its_value_lies() {
    let (w, h) = (100, 50);
    let s = paint(&[0.5, 0.5, 0.5], w, h, 2.0, 0.2);
    let at = |x: usize, y: usize| s[y * w + x];
    for x in [0, 49, 50, 99] {
        assert_eq!(at(x, 10), 0, "above the line");
        assert_eq!(at(x, 24), 255, "on the line");
        assert_eq!(at(x, 40), 51, "below the line");
    }
}

#[test]
fn both_ends_of_the_scale_stay_visible_and_gaps_stay_empty() {
    let (w, h) = (90, 40);
    let full = |v: f32, row: usize| paint(&[v, v], w, h, 2.0, 0.2)[row * w + 40];
    assert_eq!((full(1.0, 0), full(0.0, h - 1)), (255, 255));
    let s = paint(&[1.0, GAP, 1.0, 1.0], w, h, 2.0, 0.2);
    assert!((0..h).all(|y| s[y * w + 30] == 0));
    assert_eq!(s[80], 255);
}

#[test]
fn a_spike_is_connected_from_bottom_to_top() {
    let (w, h) = (60, 100);
    let s = paint(&[0.0, 1.0, 0.0], w, h, 2.0, 0.0);
    assert!((1..h).all(|y| (0..30).any(|x| s[y * w + x] > 100)));
}
