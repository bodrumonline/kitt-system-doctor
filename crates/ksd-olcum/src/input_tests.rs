use super::*;

const DEVICES: &str = "\
I: Bus=0003 Vendor=1234 Product=0002 Version=0111
N: Name=\"Example Wireless Receiver Mouse\"
S: Sysfs=/devices/pci0000:00/0000:0d:00.0/usb1/1-2/1-2.4/1-2.4:1.0/0003:1234:0002.0002/input/input4
H: Handlers=mouse0 event4 

I: Bus=0003 Vendor=1c4f Product=0202 Version=0110
N: Name=\"Usb KeyBoard Usb KeyBoard\"
S: Sysfs=/devices/pci0000:00/usb1/1-3/1-3.3/1-3.3:1.0/0003:1C4F:0202.0003/input/input5
H: Handlers=sysrq kbd event5 leds 

I: Bus=0005 Vendor=004c Product=0269 Version=0001
N: Name=\"Magic Mouse\"
S: Sysfs=/devices/virtual/misc/uhid/0005:004C:0269.0007/input/input20
H: Handlers=mouse1 event20 
";

#[test]
fn finds_mice_and_their_port() {
    let m = parse(DEVICES);
    assert_eq!(m.len(), 2);
    assert_eq!((m[0].bus, m[0].port.as_deref()), (Bus::Usb, Some("1-2.4")));
    assert_eq!((m[1].bus, m[1].port.as_deref()), (Bus::Bluetooth, None));
    assert!(m.iter().all(Mouse::is_wireless));
}

#[test]
fn a_cable_mouse_is_not_wireless() {
    assert!(!is_wireless_name("PixArt USB Optical Mouse"));
}
