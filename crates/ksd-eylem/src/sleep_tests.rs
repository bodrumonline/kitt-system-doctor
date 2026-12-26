use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use super::*;

const ADDRESS: &str = "0000:0f:00.0";

/// A folder that looks like one of a device; the test needs no administrator.
struct Bus(PathBuf);

impl Bus {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("ksd-sleep-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join(ADDRESS).join("power")).unwrap();
        fs::write(dir.join(ADDRESS).join("vendor"), "0x1b21\n").unwrap();
        fs::write(dir.join(ADDRESS).join("device"), "0x2421\n").unwrap();
        fs::write(dir.join(ADDRESS).join("power/control"), "auto\n").unwrap();
        Self(dir)
    }

    fn control(&self) -> String {
        fs::read_to_string(self.0.join(ADDRESS).join("power/control")).unwrap()
    }

    fn run(&self, r: &Request) -> admin::Ended {
        admin::wait_for(SHELL, &r.args(&self.0), &AtomicBool::new(false)).unwrap()
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_device_that_was_approved_takes_the_setting() {
    let bus = Bus::new("takes");
    let on = Request::new(ADDRESS, 0x1b21, 0x2421, false).unwrap();
    assert_eq!(bus.run(&on).code, Some(0));
    assert_eq!(bus.control(), "on\n");
    let back = Request::new(ADDRESS, 0x1b21, 0x2421, true).unwrap();
    assert_eq!(bus.run(&back).code, Some(0));
    assert_eq!(bus.control(), "auto\n");
}

#[test]
fn another_device_at_the_same_address_is_not_touched() {
    let bus = Bus::new("other");
    for (vendor, device) in [(0x1b21, 0x2425), (0x1002, 0x2421)] {
        let r = Request::new(ADDRESS, vendor, device, false).unwrap();
        let done = bus.run(&r);
        assert_eq!(done.code, Some(1));
        assert!(done.err.contains("another device"), "{}", done.err);
    }
    let gone = Request::new("0000:10:00.0", 0x1b21, 0x2421, false).unwrap();
    assert_ne!(bus.run(&gone).code, Some(0));
    assert_eq!(bus.control(), "auto\n");
}

#[test]
fn only_an_address_is_taken_for_one() {
    for bad in [
        "",
        "0f:00.0",
        "0000:0F:00.0",
        "0000:0f:00.0/",
        "../../../etc",
        "0000:0f:00.0/../../x",
        "0000:0f:00;0",
        "0000:0f:00.0\n",
    ] {
        assert_eq!(Request::new(bad, 1, 1, true), None, "{bad:?}");
    }
}

#[test]
fn the_command_shown_names_address_and_device() {
    let r = Request::new(ADDRESS, 0x1b21, 0x2421, false).unwrap();
    let c = r.command_line();
    assert!(c.starts_with("pkexec /bin/sh -c 'cd "));
    assert!(c.ends_with("sh /sys/bus/pci/devices/0000:0f:00.0 0x1b21 0x2421 on"));
}
