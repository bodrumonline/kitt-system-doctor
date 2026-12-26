use std::time::Instant;

use super::*;

fn words(all: &[&str]) -> Vec<String> {
    all.iter().map(|s| s.to_string()).collect()
}

#[test]
fn arguments_reach_the_program_as_they_are() {
    let odd = "a b; $(reboot) 'x' `y`";
    let never = AtomicBool::new(false);
    let done = wait_for("printf", &words(&["%s", odd]), &never).unwrap();
    assert_eq!((done.code, done.out.as_str()), (Some(0), odd));
    assert_eq!(shown("x", &words(&["a", "b c", ""])), "x a 'b c' ''");
}

#[test]
fn a_waiting_command_can_be_stopped() {
    let stop = AtomicBool::new(false);
    let started = Instant::now();
    thread::scope(|s| {
        let run = s.spawn(|| wait_for("sleep", &words(&["30"]), &stop));
        thread::sleep(Duration::from_millis(100));
        stop.store(true, Ordering::Relaxed);
        let done = run.join().unwrap();
        assert_eq!(done.err(), Some(Failure::Cancelled));
    });
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_missing_program_and_an_error_are_told_apart() {
    let never = AtomicBool::new(false);
    let missing = wait_for("ksd-no-such-program", &[], &never);
    assert_eq!(missing.err(), Some(Failure::Missing));
    let failed = wait_for("ls", &words(&["/no/such/place"]), &never).unwrap();
    assert!(failed.code != Some(0) && failed.err.contains("No such file"));
}
