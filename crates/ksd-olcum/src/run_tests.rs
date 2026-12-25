use super::*;

const LIMIT: Duration = Duration::from_secs(5);

#[test]
fn returns_output_larger_than_a_pipe() {
    let out = output("head", &["-c", "300000", "/dev/zero"], LIMIT).unwrap();
    assert_eq!(out.len(), 300_000);
}

#[test]
fn says_why_there_is_no_output() {
    assert_eq!(
        output("ksd-no-such-program", &[], LIMIT),
        Err(Why::NotReported)
    );
    assert_eq!(output("false", &[], LIMIT), Err(Why::ReadFailed));
}

#[test]
fn ends_a_command_that_takes_too_long() {
    let started = Instant::now();
    let r = output("sleep", &["30"], Duration::from_millis(100));
    assert_eq!(r, Err(Why::TimedOut));
    assert!(started.elapsed() < Duration::from_secs(5));
}
