use std::sync::mpsc::channel;
use std::time::Duration;

use super::*;

fn soon() -> Instant {
    Instant::now() + Duration::from_millis(50)
}

#[test]
fn a_source_that_hangs_costs_its_own_values_only() {
    let (go, wait) = channel::<()>();
    let mut stuck = Worker::start(
        || 0,
        move |n| {
            *n += 1;
            if *n == 1 {
                let _ = wait.recv();
            }
            *n
        },
    );
    let mut fine = Worker::start(|| (), |_| 7);
    for _ in 0..3 {
        stuck.ask();
        fine.ask();
        let until = soon();
        assert_eq!(stuck.answer(until), None);
        assert_eq!(fine.answer(until + Duration::from_secs(5)), Some(7));
    }
    // It answers again: the old reading is dropped, the next one counts.
    go.send(()).unwrap();
    let mut got = None;
    for _ in 0..100 {
        stuck.ask();
        got = stuck.answer(soon());
        if got.is_some_and(|n| n > 1) {
            break;
        }
    }
    assert_eq!(got, Some(2));
}

#[test]
fn a_source_that_cannot_even_be_found_holds_nothing_up() {
    let (_go, wait) = channel::<()>();
    let mut w = Worker::start(move || wait.recv(), |_| 1);
    w.ask();
    let before = Instant::now();
    assert_eq!(w.answer(soon()), None);
    assert!(before.elapsed() < Duration::from_secs(5));
}
