use super::*;
use crate::faults::{Faults, Match, find_on, from_case};

const START: &str = "a 5 1000 kernel: Linux version 7\n";

fn of(lines: &[(f64, &str)]) -> Faults {
    let mut text = START.to_string();
    for (up, m) in lines {
        text += &format!("a 4 {} kernel: {m}\n", 1000.0 + up);
    }
    find_on(&from_case(&text), &Host::none())
}

fn one(lines: &[(f64, &str)], class: Class) -> Fault {
    let all = of(lines).all;
    let mut own = all.into_iter().filter(|f| f.class == class);
    let f = own.next().expect("a fault of this class");
    assert!(own.next().is_none(), "one matter");
    f
}

const PLUG: &str =
    "usb 1-3.3: New USB device found, idVendor=1c4f, idProduct=0202, bcdDevice= 3.21";
const NAME: &str = "usb 1-3.3: Product: Usb KeyBoard";
const KEYS: &str = "hid-generic 0003:1C4F:0202.0002: input,hidraw1: USB HID v1.11 Keyboard [Usb KeyBoard] on usb-0000:a0:00.0-3.3/input0";
const TAG: &str = "hid-generic 0003:1C4F:0202.0003: unknown main item tag 0x0";
const PROBE: &str =
    "hid-generic 0003:1C4F:0202.0003: probe with driver hid-generic failed with error -22";

#[test]
fn a_keyboard_that_works_with_one_function_missing_is_a_note_but_not_called_harmless() {
    let f = one(
        &[
            (3.0, PLUG),
            (3.1, NAME),
            (5.0, KEYS),
            (5.1, TAG),
            (5.11, TAG),
            (5.2, PROBE),
        ],
        Class::Hid,
    );
    let h = f.harm.unwrap();
    assert!(h.worked && h.partly && h.at_setup && !h.trouble && !h.none());
    assert_eq!((f.times, f.records, f.level), (1, 3, Level::Note));
    let d = f.hardware.unwrap();
    assert_eq!(
        (d.address.as_str(), d.name.as_str()),
        ("1-3.3", "Usb KeyBoard")
    );
    assert_eq!(d.matched, Match::Exact);
}

#[test]
fn a_strange_description_alone_is_harmless_once_the_device_works() {
    let f = one(&[(3.0, PLUG), (5.1, TAG), (5.2, KEYS)], Class::Hid);
    assert!(f.harm.unwrap().none());
    assert_eq!(f.level, Level::Note);
}

#[test]
fn an_input_device_that_never_worked_stays_a_warning() {
    let f = one(&[(3.0, PLUG), (5.1, TAG), (5.2, PROBE)], Class::Hid);
    assert!(!f.harm.unwrap().worked);
    assert_eq!(f.level, Level::Warning);
    // Another keyboard says nothing about this one.
    let other = KEYS.replace("1C4F:0202", "046D:C542");
    let f = one(&[(3.0, PLUG), (5.0, &other), (5.2, PROBE)], Class::Hid);
    assert_eq!(f.level, Level::Warning);
}

#[test]
fn plugging_in_again_does_not_make_a_harmless_line_graver() {
    let mut lines = vec![];
    for at in [3.0, 500.0, 1000.0, 1500.0] {
        lines.extend([(at, PLUG), (at + 1.0, KEYS), (at + 1.1, TAG)]);
        lines.push((at + 400.0, "usb 1-3.3: USB disconnect, device number 6"));
    }
    let f = one(&lines, Class::Hid);
    assert_eq!((f.times, f.level), (4, Level::Note));
    assert!(f.harm.unwrap().none());
}

const DISK: [(f64, &str); 2] = [
    (1.0, "nvme nvme0: pci function 0000:a1:00.0"),
    (1.2, "nvme nvme0: 16/0/0 default/read/poll queues"),
];
const ODD: (f64, &str) = (1.1, "nvme nvme0: missing or invalid SUBNQN field.");

#[test]
fn being_plugged_in_counts_as_setup_only_for_a_short_while() {
    let at = 500.0;
    let with = |late| [(at, PLUG), (at + 1.0, KEYS), (at + late, TAG)];
    assert!(one(&with(PLUGGED), Class::Hid).harm.unwrap().none());
    assert!(!one(&with(PLUGGED + 0.5), Class::Hid).harm.unwrap().none());
}

#[test]
fn a_disk_that_works_makes_its_odd_identity_harmless() {
    let old = (9.0, "block nvme0n1: No UUID available providing old NGUID");
    let f = one(&[DISK[0], ODD, DISK[1], old], Class::NvmeIdentity);
    assert!(f.harm.unwrap().none());
    assert_eq!(f.hardware.unwrap().address, "0000:a1:00.0");
}

#[test]
fn the_same_line_is_unclear_when_the_disk_was_lost_or_never_ready() {
    let f = one(&[DISK[0], ODD], Class::NvmeIdentity);
    assert!(!f.harm.unwrap().none());
    let lost = (
        30.0,
        "nvme nvme0: controller is down; will reset: CSTS=0xffffffff",
    );
    let f = one(&[DISK[0], ODD, DISK[1], lost], Class::NvmeIdentity);
    assert!(f.harm.unwrap().trouble);
    // Trouble of another disk does not count against this one.
    let other = [
        (1.0, "nvme nvme1: pci function 0000:a2:00.0"),
        (
            30.0,
            "nvme nvme1: controller is down; will reset: CSTS=0xffffffff",
        ),
    ];
    let f = one(
        &[DISK[0], other[0], ODD, DISK[1], other[1]],
        Class::NvmeIdentity,
    );
    assert!(f.harm.unwrap().none());
}

const SHOWN: &str = "amdgpu 0000:a3:00.0: [drm] fb0: amdgpudrmfb frame buffer device";
const WAIT: &str =
    "amdgpu 0000:a3:00.0: [drm] REG_WAIT timeout 1us * 100000 tries - optc31_disable_crtc line:145";

#[test]
fn a_slow_step_of_the_screen_is_harmless_only_while_it_is_set_up() {
    let f = one(&[(9.0, SHOWN), (9.3, WAIT)], Class::Display);
    assert!(f.harm.unwrap().none());
    // Later, without a picture, or with a hang right behind it.
    let late = one(&[(9.0, SHOWN), (SETUP + 1.0, WAIT)], Class::Display);
    assert!(!late.harm.unwrap().none());
    let edge = one(&[(9.0, SHOWN), (SETUP, WAIT)], Class::Display);
    assert!(edge.harm.unwrap().none());
    assert!(!one(&[(9.3, WAIT)], Class::Display).harm.unwrap().none());
    let hang = "amdgpu 0000:a3:00.0: ring gfx_0.0.0 timeout, signaled seq=1, emitted seq=3";
    let f = one(&[(9.0, SHOWN), (9.3, WAIT), (20.0, hang)], Class::Display);
    assert!(f.harm.unwrap().trouble);
    let f = one(
        &[(9.0, SHOWN), (9.3, WAIT), (9.4 + RELATED, hang)],
        Class::Display,
    );
    assert!(!f.harm.unwrap().trouble);
}

#[test]
fn a_usb_device_that_answers_later_is_recovered_but_its_fault_is_real() {
    let error = (100.0, "usb 1-3.3: device descriptor read/64, error -71");
    let f = one(&[error, (101.0, PLUG), (101.0, NAME)], Class::UsbSetup);
    let h = f.harm.unwrap();
    assert!(h.worked && !h.none());
    assert_eq!(f.level, Level::Note);
    assert_eq!(f.hardware.as_ref().unwrap().matched, Match::Presumed);
    assert_eq!(f.subject(), "1-3.3");
    let f = one(&[error], Class::UsbSetup);
    assert_eq!(f.level, Level::Warning);
    // Again and again: the connection is bad although it comes back.
    let mut lines = vec![];
    for at in [100.0, 300.0, 500.0] {
        lines.extend([(at, error.1), (at + 1.0, PLUG)]);
    }
    assert_eq!(one(&lines, Class::UsbSetup).level, Level::Warning);
}

#[test]
fn a_hub_and_the_device_below_it_tell_of_one_matter() {
    let all = of(&[
        (100.0, "usb 5-2.2: device descriptor read/64, error -71"),
        (102.0, "usb 5-2-port2: unable to enumerate USB device"),
    ]);
    assert_eq!(all.all.len(), 1);
    assert!(all.other.is_empty(), "not told a second time");
}

#[test]
fn errors_the_kernel_counted_speak_against_harmless() {
    let text = format!("{START}a 4 1009 kernel: {SHOWN}\na 4 1009 kernel: {WAIT}\n");
    let harm = |errors| {
        let host = Host {
            boot: "a".into(),
            errors,
            ..Host::none()
        };
        find_on(&from_case(&text), &host).all[0].harm.unwrap()
    };
    assert!(harm(|_| Some(0)).none());
    assert!(!harm(|_| Some(2)).none());
    // Not counted is not zero, and is told so.
    assert_eq!(harm(|_| None).counter, None);
}

#[test]
fn a_healthy_start_gives_nothing_but_notes() {
    for m in include_str!("healthy.txt").lines() {
        for f in of(&[(5.0, m)]).all {
            assert_eq!(f.level, Level::Note, "{m}");
        }
    }
}
