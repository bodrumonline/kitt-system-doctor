use super::*;

fn event(at: f64, kind: Kind, device: &str, text: &str) -> Event {
    Event {
        at,
        kind,
        device: device.into(),
        text: text.into(),
    }
}

#[test]
fn the_same_error_is_one_line_with_its_last_time() {
    let list = rows(&[
        event(100.0, Kind::Boot, "", "Linux version 7"),
        event(200.0, Kind::DiskError, "sda", "I/O error, sector 512"),
        event(300.0, Kind::DiskError, "sda", "I/O error, sector 1024"),
        event(400.0, Kind::DiskError, "sdb", "I/O error, sector 1024"),
        event(500.0, Kind::UsbGone, "1-2", "USB disconnect"),
    ]);
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].c, "sdb");
    assert_eq!(list[1].a, when(300.0));
    assert!(list[1].e.starts_with('2'));
}

#[test]
fn a_dropped_wifi_connection_is_not_painted_as_a_fault() {
    let list = rows(&[event(1.0, Kind::WifiDropped(4), "wlan0", "4=INACTIVITY")]);
    assert_eq!(list[0].level, 0);
}

#[test]
fn a_program_at_its_own_limit_is_not_a_full_memory() {
    let list = rows(&[
        event(
            1.0,
            Kind::OutOfMemory,
            "Memory",
            "Memory cgroup out of memory: Killed process 5 (php)",
        ),
        event(
            2.0,
            Kind::OutOfMemory,
            "Out",
            "Out of memory: Killed process 6 (php)",
        ),
    ]);
    assert_eq!(list.len(), 2);
    assert_ne!(list[0].b, list[1].b);
    assert_eq!(list[1].c, "");
}
