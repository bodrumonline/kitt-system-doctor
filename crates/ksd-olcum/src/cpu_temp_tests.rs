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

#[test]
fn only_exactly_the_listed_models_have_a_published_limit() {
    assert_eq!(
        published("AMD Ryzen 7 9800X3D 8-Core Processor"),
        Some(95.0)
    );
    assert_eq!(
        published("AMD Ryzen 7 7800X3D 8-Core Processor"),
        Some(89.0)
    );
    assert_eq!(published("AMD Ryzen 7 5800X 8-Core Processor"), Some(90.0));
    assert_eq!(published("AMD Ryzen 7 5800 8-Core Processor"), Some(95.0));
    assert_eq!(published("AMD Ryzen 7 5800H with Radeon Graphics"), None);
    assert_eq!(
        published("AMD Ryzen Threadripper 9950X 32-Cores"),
        None,
        "not a Ryzen 9"
    );
    assert_eq!(published("Intel(R) Core(TM) i7-9700K CPU @ 3.60GHz"), None);
    assert_eq!(published(""), None);
}

#[test]
fn the_limit_the_driver_reports_comes_first() {
    let root = std::env::temp_dir().join(format!("ksd-cpulimit-{}", std::process::id()));
    chip(
        &root,
        "hwmon0",
        "coretemp",
        &[("Package id 0", "70000"), ("Core 0", "68000")],
    );
    fs::write(root.join("hwmon0/temp1_crit"), "100000\n").unwrap();
    let model = "AMD Ryzen 7 9800X3D 8-Core Processor";
    let reported = CpuTemp::find_in(&root).limit(model).unwrap();
    assert_eq!((reported.celsius, reported.reported), (100.0, true));

    // A driver that writes nonsense, and one that writes nothing.
    fs::write(root.join("hwmon0/temp1_crit"), "0\n").unwrap();
    let listed = CpuTemp::find_in(&root).limit(model).unwrap();
    assert_eq!((listed.celsius, listed.reported), (95.0, false));
    assert_eq!(CpuTemp::find_in(&root).limit("Unknown"), None);

    // Where the firmware turns the computer off is no limit of the processor.
    fs::write(root.join("hwmon0/name"), "acpitz\n").unwrap();
    fs::write(root.join("hwmon0/temp1_crit"), "119000\n").unwrap();
    assert_eq!(CpuTemp::find_in(&root).limit("Unknown"), None);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn near_the_limit_depends_on_the_model() {
    let limit = |celsius| {
        Some(Limit {
            celsius,
            reported: false,
        })
    };
    assert!(is_near(94.0, limit(95.0)) && !is_near(89.0, limit(95.0)));
    assert!(is_near(86.0, limit(89.0)) && !is_near(86.0, limit(95.0)));
    assert!(is_near(91.0, None) && !is_near(89.0, None));
}
