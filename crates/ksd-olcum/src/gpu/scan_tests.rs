use std::os::unix::fs::symlink;

use super::*;

fn device(bus: &Path, address: &str, class: &str, vendor: &str, driver: Option<&str>) {
    let d = bus.join(address);
    fs::create_dir_all(&d).unwrap();
    fs::write(d.join("class"), class).unwrap();
    fs::write(d.join("vendor"), vendor).unwrap();
    if let Some(name) = driver {
        symlink(
            format!("../../../../bus/pci/drivers/{name}"),
            d.join("driver"),
        )
        .unwrap();
    }
}

#[test]
fn every_display_device_is_found_even_without_a_driver() {
    let bus = std::env::temp_dir().join(format!("ksd-scan-{}", std::process::id()));
    device(&bus, "0000:01:00.0", "0x030000\n", "0x10de\n", None);
    device(&bus, "0000:00:02.0", "0x030000\n", "0x8086\n", Some("i915"));
    device(
        &bus,
        "0000:02:00.0",
        "0x030200\n",
        "0x10de\n",
        Some("vfio-pci"),
    );
    device(
        &bus,
        "0000:01:00.1",
        "0x040300\n",
        "0x10de\n",
        Some("snd_hda_intel"),
    );
    let found = cards_in(&bus);
    fs::remove_dir_all(&bus).unwrap();
    let seen: Vec<_> = found
        .iter()
        .map(|f| (f.vendor, f.driver.as_str()))
        .collect();
    assert_eq!(seen, [(INTEL, "i915"), (NVIDIA, ""), (NVIDIA, "vfio-pci")]);
}

#[test]
fn a_machine_without_a_pci_bus_has_no_cards() {
    assert!(cards_in(Path::new("/nonexistent")).is_empty());
}
