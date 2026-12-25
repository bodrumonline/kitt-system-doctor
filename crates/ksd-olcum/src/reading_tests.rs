use super::*;

#[test]
fn unmeasured_has_no_value() {
    let r: Reading<f32> = Reading::Unmeasured(Why::Asleep);
    assert_eq!(r.get(), None);
    assert_eq!(r.why(), Some(Why::Asleep));
    assert_eq!(r.map(|v| v * 2.0).why(), Some(Why::Asleep));
}

#[test]
fn measured_zero_differs_from_unmeasured() {
    assert_eq!(Reading::new(0.0, "t").get(), Some(0.0));
    assert_eq!(Reading::<f64>::default().get(), None);
}

#[test]
fn io_errors_map_to_reasons() {
    use std::io::{Error, ErrorKind};
    let r = Reading::<u8>::from_result(Err(Error::from(ErrorKind::PermissionDenied)), "t");
    assert_eq!(r.why(), Some(Why::PermissionDenied));
}

#[test]
fn total_keeps_track_of_missing_parts() {
    assert_eq!(Total::of([None, None]).sum, None);
    let t = Total::of([Some(1.0), None, Some(2.0)]);
    assert_eq!((t.sum, t.partial), (Some(3.0), true));
    assert!(!Total::of([Some(0.0)]).partial);
}
