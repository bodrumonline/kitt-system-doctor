use super::*;

#[test]
fn reads_limits_and_fans_but_never_a_graphics_card() {
    let root = std::env::temp_dir().join(format!("ksd-sensors-{}", std::process::id()));
    let put = |p: &str, v: &str| {
        let p = root.join(p);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, v).unwrap();
    };
    put("hwmon0/name", "amdgpu\n");
    put("hwmon0/temp1_input", "50000\n");
    put("hwmon1/name", "nvme\n");
    put("hwmon1/device/model", "Example SSD  \n");
    put("hwmon1/temp1_input", "41850\n");
    put("hwmon1/temp1_label", "Composite\n");
    put("hwmon1/temp1_max", "82850\n");
    // The driver's way of saying that there is no limit.
    put("hwmon1/temp1_crit", "65261850\n");
    put("hwmon2/name", "nct6798\n");
    put("hwmon2/fan1_input", "0\n");
    put("hwmon2/fan2_input", "1200\n");
    put("hwmon3/name", "acpi_fan\n");
    let chips = read_in(&root);
    assert_eq!(chips.len(), 2);
    let disk = &chips[0];
    assert_eq!(
        (disk.part, disk.device.as_str()),
        (Part::Disk, "Example SSD")
    );
    assert_eq!(disk.temps[0].celsius.get(), Some(41.85));
    assert_eq!(disk.temps[0].warm, Some(82.85));
    assert_eq!(disk.temps[0].critical, None);
    // A fan that stands still is a measured zero.
    assert_eq!(chips[1].fans[0].rpm.get(), Some(0));
    assert_eq!(chips[1].fans[1].rpm.get(), Some(1200));
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_spinning_disk_is_not_asked() {
    let root = std::env::temp_dir().join(format!("ksd-drivetemp-{}", std::process::id()));
    let put = |p: &str, v: &str| {
        let p = root.join(p);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, v).unwrap();
    };
    for (n, spins) in [("0", "1\n"), ("1", "0\n")] {
        put(&format!("hwmon{n}/name"), "drivetemp\n");
        put(&format!("hwmon{n}/temp1_input"), "35000\n");
        put(&format!("hwmon{n}/device/model"), n);
        put(
            &format!("hwmon{n}/device/block/sd{n}/queue/rotational"),
            spins,
        );
    }
    let chips = read_in(&root);
    fs::remove_dir_all(&root).unwrap();
    assert_eq!(chips[0].temps[0].celsius.why(), Some(Why::Resting));
    assert_eq!(chips[1].temps[0].celsius.get(), Some(35.0));
}
