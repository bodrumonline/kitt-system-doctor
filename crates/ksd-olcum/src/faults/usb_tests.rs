use super::*;

fn inventory(lines: &[(f64, &str)]) -> Inventory {
    let mut all = Inventory::default();
    for (up, m) in lines {
        assert!(needed(m), "{m}");
        all.learn(*up, m);
    }
    all
}

#[test]
fn a_port_belongs_to_what_was_plugged_in_at_that_moment() {
    let all = inventory(&[
        (
            5.0,
            "usb 1-3: New USB device found, idVendor=1c4f, idProduct=0202, bcdDevice= 3.21",
        ),
        (5.1, "usb 1-3: Product: Usb KeyBoard"),
        (90.0, "usb 1-3: USB disconnect, device number 6"),
        (
            95.0,
            "usb 1-3: New USB device found, idVendor=0781, idProduct=5567, bcdDevice= 1.00",
        ),
    ]);
    let id = |s: Option<&Stay>| s.map(|s| (s.vendor, s.product));
    assert_eq!(id(all.at("1-3", 50.0)), Some((0x1c4f, 0x0202)));
    assert_eq!(all.at("1-3", 50.0).unwrap().name, "Usb KeyBoard");
    assert_eq!(all.at("1-3", 92.0), None);
    assert_eq!(id(all.after("1-3", 92.0)), Some((0x0781, 0x5567)));
    assert_eq!(id(all.at("1-3", 200.0)), Some((0x0781, 0x5567)));
    assert_eq!(all.at("1-4", 50.0), None);
    assert_eq!(all.of(0x1c4f, 0x0202, 50.0).len(), 1);
    assert!(all.of(0x1c4f, 0x0202, 200.0).is_empty());
}

#[test]
fn a_serial_number_is_never_kept() {
    for m in [
        "usb 1-3: SerialNumber: 0123456789",
        "usb 1-3: New USB device strings: Mfr=1, Product=2, SerialNumber=3",
        "usb 1-3: Manufacturer: Someone",
    ] {
        assert!(!needed(m), "{m}");
    }
}

#[test]
fn a_device_no_list_knows_keeps_its_own_name() {
    let found = HashMap::from([
        ((1, 1), ("SiGma Micro".to_string(), String::new())),
        ((1, 2), ("SiGma Micro".to_string(), "HID controller".into())),
    ]);
    let all = [
        (1, 1, "Usb KeyBoard".to_string()),
        (1, 2, "x".to_string()),
        (1, 3, String::new()),
        (9, 9, "Own name".to_string()),
    ];
    let names = called(&all, &found);
    assert_eq!(names[&(1, 1)], "SiGma Usb KeyBoard");
    assert_eq!(names[&(1, 2)], "SiGma HID controller");
    assert_eq!(names.get(&(1, 3)), None);
    assert_eq!(names[&(9, 9)], "Own name");
}

#[test]
fn a_hub_names_the_port_below_it() {
    assert_eq!(port("5-2-port2"), "5-2.2");
    assert_eq!(port("usb1-port3"), "1-3");
    assert_eq!(port("5-2.2"), "5-2.2");
}
