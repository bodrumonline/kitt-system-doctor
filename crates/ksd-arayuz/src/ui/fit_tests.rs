use super::*;

const WISH: (u32, u32) = (1320, 820);

#[test]
fn a_window_that_fits_stays_as_it_is() {
    assert_eq!(smaller(WISH, (1920, 1080), 1.0), None);
    assert_eq!(smaller((800, 500), (1280, 720), 1.0), None);
}

#[test]
fn common_small_screens_leave_room_for_panel_and_title() {
    assert_eq!(smaller(WISH, (1600, 900), 1.0), Some((1320, 804)));
    assert_eq!(smaller(WISH, (1366, 768), 1.0), Some((1286, 672)));
    assert_eq!(smaller(WISH, (1280, 720), 1.0), Some((1200, 624)));
}

/// XFCE in the test machine: 1600x900 at 13/12 made it 888 pixels high.
#[test]
fn scaling_counts() {
    let s = 13.0 / 12.0;
    assert_eq!(smaller((1430, 888), (1600, 900), s), Some((1430, 796)));
    assert_eq!(smaller((2640, 1640), (2560, 1440), 2.0), Some((2400, 1248)));
}

#[test]
fn it_never_gets_smaller_than_the_window_allows() {
    assert_eq!(smaller(WISH, (640, 480), 1.0), Some((600, 440)));
    let markup = include_str!("../../ui/app.slint");
    for (side, least) in [("width", LEAST.0), ("height", LEAST.1)] {
        assert!(markup.contains(&format!("    min-{side}: {least}px;")));
    }
}
