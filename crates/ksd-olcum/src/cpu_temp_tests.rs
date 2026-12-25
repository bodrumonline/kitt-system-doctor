use super::*;

fn chip(root: &Path, dir: &str, name: &str, sensors: &[(&str, &str)]) {
    let d = root.join(dir);
    fs::create_dir_all(&d).unwrap();
    fs::write(d.join("name"), format!("{name}\n")).unwrap();
    for (i, (label, value)) in sensors.iter().enumerate() {
        fs::write(d.join(format!("temp{}_label", i + 1)), label).unwrap();
        fs::write(d.join(format!("temp{}_input", i + 1)), value).unwrap();
    }
}

#[test]
fn package_sensor_wins_and_other_chips_are_ignored() {
    let root = std::env::temp_dir().join(format!("ksd-cputemp-{}", std::process::id()));
    chip(&root, "hwmon0", "amdgpu", &[("edge", "90000")]);
    chip(&root, "hwmon1", "acpitz", &[("", "20000")]);
    chip(
        &root,
        "hwmon2",
        "k10temp",
        &[("Tctl", "58250"), ("Tccd1", "61000")],
    );
    let t = CpuTemp::find_in(&root);
    fs::remove_dir_all(root.join("hwmon0")).unwrap();
    assert_eq!(t.read().get(), Some(58.25));
    fs::remove_dir_all(&root).unwrap();
    assert_eq!(t.read().why(), Some(Why::ReadFailed));
}

#[test]
fn no_cpu_sensor_is_reported_as_such() {
    let t = CpuTemp::find_in(Path::new("/nonexistent"));
    assert_eq!(t.read().why(), Some(Why::NotReported));
}
