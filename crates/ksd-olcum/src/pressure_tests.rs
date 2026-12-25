use super::*;

const IO: &str = "some avg10=0.54 avg60=0.36 avg300=0.47 total=4953036\n\
                  full avg10=0.54 avg60=0.35 avg300=0.44 total=4808349\n";

#[test]
fn reads_both_totals() {
    let s = parse(IO).unwrap();
    assert_eq!((s.some_us, s.full_us), (4_953_036, 4_808_349));
}

#[test]
fn missing_full_line_is_no_stall_and_garbage_is_an_error() {
    assert_eq!(parse("some avg10=0.00 total=7\n").unwrap().full_us, 0);
    assert_eq!(parse("nonsense"), None);
}

#[test]
fn share_is_relative_to_the_elapsed_time() {
    let before = Stall {
        some_us: 1_000_000,
        full_us: 0,
    };
    let now = Stall {
        some_us: 3_500_000,
        full_us: 500_000,
    };
    assert_eq!(
        now.since(before, 5.0),
        Share {
            some: 0.5,
            full: 0.1
        }
    );
}
