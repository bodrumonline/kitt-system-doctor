use super::*;

#[test]
fn the_words_of_each_driver_are_read_and_weighed_later() {
    use Class::{Hid, NvmeIdentity, UsbSetup};
    for (m, class, step, driver, place_) in [
        (
            "hid-generic 0003:1C4F:0202.0003: unknown main item tag 0x0",
            Hid,
            Step::Seen,
            "hid-generic",
            "1C4F:0202",
        ),
        (
            "hid-generic 0003:1C4F:0202.0003: unbalanced collection at end of report description",
            Hid,
            Step::Seen,
            "hid-generic",
            "1C4F:0202",
        ),
        (
            "hid-generic 0003:1C4F:0202.0003: probe with driver hid-generic failed with error -22",
            Hid,
            Step::Undone,
            "hid-generic",
            "1C4F:0202",
        ),
        // Kernels before 6.11.
        (
            "hid-generic: probe of 0003:1C4F:0202.0003 failed with error -22",
            Hid,
            Step::Undone,
            "hid-generic",
            "1C4F:0202",
        ),
        (
            "apple 0005:05AC:0267.0009: unknown main item tag 0x0",
            Hid,
            Step::Seen,
            "apple",
            "05AC:0267",
        ),
        (
            "usb 5-2.2: device descriptor read/64, error -71",
            UsbSetup,
            Step::Seen,
            "",
            "5-2.2",
        ),
        (
            "usb 5-2-port2: unable to enumerate USB device",
            UsbSetup,
            Step::Undone,
            "",
            "5-2.2",
        ),
        (
            "usb usb1-port3: Cannot enable. Maybe the USB cable is bad?",
            UsbSetup,
            Step::Undone,
            "",
            "1-3",
        ),
        (
            "usb 1-4: rejected 1 configuration due to insufficient available bus power",
            UsbSetup,
            Step::Seen,
            "",
            "1-4",
        ),
        (
            "nvme nvme0: missing or invalid SUBNQN field.",
            NvmeIdentity,
            Step::Seen,
            "nvme",
            "nvme0",
        ),
        (
            "nvme nvme1: bad crto:0 cap:8202020ff0103ff",
            NvmeIdentity,
            Step::Seen,
            "nvme",
            "nvme1",
        ),
        (
            "block nvme12n1: No UUID available providing old NGUID",
            NvmeIdentity,
            Step::Seen,
            "nvme",
            "nvme12",
        ),
    ] {
        let l = read(m).unwrap_or_else(|| panic!("not read: {m}"));
        assert_eq!((l.class, l.step, l.driver), (class, step, driver), "{m}");
        assert_eq!(place(&l), place_, "{m}");
        // The words alone are no fault.
        assert_eq!(crate::faults::line::line(m), None, "{m}");
    }
}

#[test]
fn messages_that_only_look_alike_are_left_alone() {
    for m in [
        "hid-generic 0003:1C4F:0202.0002: input,hidraw1: USB HID v1.11 Keyboard [Demo] on usb-0000:a0:00.0-3.3/input0",
        "usb 5-2.1: New USB device found, idVendor=3142, idProduct=0068, bcdDevice= 1.00",
        "usb 5-2.1: Product: unable to enumerate",
        "usb 5-2.1: USB disconnect, device number 3",
        "nvme nvme0: pci function 0000:a0:00.0",
        "nvme nvme0: 16/0/0 default/read/poll queues",
        "nvme nvme0: I/O 1 QID 2 timeout, aborting",
        "demo 0000:a0:00.0: probe with driver demo failed with error -22",
        "demo: bad crto",
    ] {
        assert_eq!(read(m), None, "{m}");
    }
}

#[test]
fn an_input_device_that_was_set_up_tells_its_model() {
    let m = "hid-generic 0003:1C4F:0202.0002: input,hidraw1: USB HID v1.11 Keyboard [Demo] on usb-0000:a0:00.0-3.3/input0";
    assert_eq!(ready(m), Some((0x1c4f, 0x0202)));
    assert_eq!(ready("usb 1-1: hidraw"), None);
    assert_eq!(model("1C4F:0202"), Some((0x1c4f, 0x0202)));
}
