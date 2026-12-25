use super::*;

fn event(at: f64, kind: Kind, port: &str, text: &str) -> Event {
    Event {
        at,
        kind,
        device: port.into(),
        text: text.into(),
    }
}

#[test]
fn a_device_that_left_keeps_its_name_and_repeats_are_counted() {
    let events = [
        event(1.0, Kind::UsbFound, "1-2", "Wireless Receiver"),
        event(2.0, Kind::UsbGone, "1-2", "USB disconnect, device number 5"),
        event(3.0, Kind::UsbFound, "1-2", "Wireless Receiver"),
        event(4.0, Kind::UsbGone, "1-2", "USB disconnect, device number 6"),
        event(5.0, Kind::DiskError, "sda", "I/O error"),
    ];
    let rows = event_rows(&events, &[]);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].d, "Wireless Receiver");
    assert!(rows[0].e.starts_with('2'));
    // A device that leaves is no error by itself.
    assert_eq!(rows[0].level, 0);
}

#[test]
fn speeds_read_like_on_the_box() {
    assert_eq!(speed(480.0), "480 Mbit/s");
    assert!(speed(1.5) == "1.5 Mbit/s" || speed(1.5) == "1,5 Mbit/s");
    assert_eq!(speed(10_000.0), "10 Gbit/s");
}
