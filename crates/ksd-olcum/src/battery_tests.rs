use super::*;

fn s(v: &str) -> Option<String> {
    Some(v.to_string())
}

fn energy_raw() -> Raw {
    Raw {
        status: s("Discharging"),
        capacity: s("87"),
        energy_now: s("49000000"),         // 49 Wh
        energy_full: s("56000000"),        // 56 Wh
        energy_full_design: s("61000000"), // 61 Wh
        power_now: s("8400000"),           // 8.4 W
        cycle_count: s("123"),
        technology: s("Li-poly"),
        model_name: s("DELL XYZ"),
        ..Default::default()
    }
}

#[test]
fn builds_from_energy_set() {
    let b = build(&energy_raw(), false);
    assert_eq!(b.capacity_pct.get(), Some(87.0));
    assert!(matches!(b.status, Status::Discharging));
    assert!((b.energy_now_wh.get().unwrap() - 49.0).abs() < 1e-3);
    assert!((b.energy_full_wh.get().unwrap() - 56.0).abs() < 1e-3);
    assert!((b.energy_full_design_wh.get().unwrap() - 61.0).abs() < 1e-3);
    assert!((b.power_w.get().unwrap() - 8.4).abs() < 1e-3);
    assert_eq!(b.cycle_count.get(), Some(123));
    assert_eq!(b.technology, "Li-poly");
    assert_eq!(b.model, "DELL XYZ");
    assert!(!b.ac_online);
}

#[test]
fn falls_back_to_charge_set() {
    let raw = Raw {
        status: s("Charging"),
        charge_now: s("3000000"),          // 3 Ah
        charge_full: s("4000000"),         // 4 Ah
        charge_full_design: s("5000000"),  // 5 Ah
        voltage_min_design: s("11400000"), // 11.4 V
        current_now: s("2000000"),         // 2 A
        voltage_now: s("12000000"),        // 12 V
        ..Default::default()
    };
    let b = build(&raw, true);
    assert!((b.energy_now_wh.get().unwrap() - 34.2).abs() < 1e-3);
    assert!((b.energy_full_wh.get().unwrap() - 45.6).abs() < 1e-3);
    assert!((b.energy_full_design_wh.get().unwrap() - 57.0).abs() < 1e-3);
    // No power_now: derived from current × voltage.
    assert!((b.power_w.get().unwrap() - 24.0).abs() < 1e-3);
    // No capacity file: derived from energy_now / energy_full.
    assert!((b.capacity_pct.get().unwrap() - 75.0).abs() < 0.1);
    assert!(b.ac_online);
}

#[test]
fn negative_current_yields_positive_power() {
    let raw = Raw {
        current_now: s("-1500000"),
        voltage_now: s("10000000"),
        ..Default::default()
    };
    assert!((build(&raw, false).power_w.get().unwrap() - 15.0).abs() < 1e-3);
}

#[test]
fn unknown_or_missing_status() {
    assert!(matches!(
        build(&Raw::default(), false).status,
        Status::Unknown
    ));
    let raw = Raw {
        status: s("Not charging"),
        ..Default::default()
    };
    assert!(matches!(build(&raw, false).status, Status::NotCharging));
}

#[test]
fn missing_values_stay_unmeasured() {
    let b = build(&Raw::default(), false);
    let missing = [
        b.capacity_pct,
        b.power_w,
        b.energy_now_wh,
        b.energy_full_wh,
        b.energy_full_design_wh,
        b.health_pct,
    ];
    for r in missing {
        assert_eq!(r.why(), Some(Why::NotReported));
    }
    assert!(b.cycle_count.get().is_none());
    assert!(b.time_left_secs().is_none());
}

#[test]
fn a_rate_of_zero_is_real_only_when_nothing_is_drawn() {
    let power = |status: &str| {
        let raw = Raw {
            status: s(status),
            power_now: s("0"),
            cycle_count: s("0"),
            ..Default::default()
        };
        build(&raw, true).power_w.get()
    };
    assert_eq!(power("Full"), Some(0.0));
    assert_eq!(power("Discharging"), None);
}

#[test]
fn health_and_charge_need_no_voltage() {
    let raw = Raw {
        charge_now: s("2000000"),
        charge_full: s("4000000"),
        charge_full_design: s("5000000"),
        ..Default::default()
    };
    let b = build(&raw, false);
    assert_eq!(b.health_pct.get(), Some(80.0));
    assert_eq!(b.capacity_pct.get(), Some(50.0));
    assert!(b.energy_now_wh.get().is_none());
}

#[test]
fn two_batteries_count_as_one() {
    let second = Raw {
        status: s("Unknown"),
        energy_now: s("7000000"),
        energy_full: s("14000000"),
        energy_full_design: s("20000000"),
        power_now: s("0"),
        model_name: s("OTHER"),
        ..Default::default()
    };
    let b = join(build(&energy_raw(), false), build(&second, false));
    assert_eq!(b.count, 2);
    assert!(b.status == Status::Discharging);
    assert_eq!(b.energy_now_wh.get(), Some(56.0));
    assert_eq!(b.capacity_pct.get(), Some(80.0));
    assert_eq!(b.cycle_count.get(), Some(123));
    assert_eq!(b.model, "DELL XYZ + OTHER");
    // One of them silent about its energy: no total, not half a total.
    let b = join(build(&energy_raw(), false), build(&Raw::default(), false));
    assert!(b.energy_now_wh.get().is_none() && b.capacity_pct.get().is_none());
}

#[test]
fn only_batteries_of_the_computer_itself_count() {
    let root = std::env::temp_dir().join(format!("ksd-battery-{}", std::process::id()));
    let supply = |name: &str, files: &[(&str, &str)]| {
        let d = root.join(name);
        fs::create_dir_all(&d).unwrap();
        for (f, v) in files {
            fs::write(d.join(f), v).unwrap();
        }
    };
    let mouse = [
        ("type", "Battery\n"),
        ("scope", "Device\n"),
        ("capacity", "40\n"),
    ];
    supply("hidpp_battery_0", &mouse);
    assert!(collect_from(&root).is_none(), "a mouse is not a laptop");
    supply("BAT0", &[("type", "Battery\n"), ("capacity", "70\n")]);
    supply("BAT1", &[("type", "Battery\n"), ("present", "0\n")]);
    supply("ucsi-source-psy-1", &[("type", "USB\n"), ("online", "1\n")]);
    let b = collect_from(&root).unwrap();
    fs::remove_dir_all(&root).unwrap();
    assert_eq!((b.count, b.capacity_pct.get()), (1, Some(70.0)));
    assert!(b.ac_online);
}

#[test]
fn time_left_discharging_and_charging() {
    let mut b = build(&energy_raw(), false);
    // 49 Wh at 8.4 W → 5.83 h.
    assert_eq!(b.time_left_secs(), Some(21000));
    b.status = Status::Charging;
    // (56 − 49) Wh at 8.4 W → 50 min.
    assert_eq!(b.time_left_secs(), Some(3000));
    b.status = Status::Full;
    assert_eq!(b.time_left_secs(), None);
    b.status = Status::Discharging;
    b.power_w = Reading::new(0.1, SOURCE); // below the extrapolation threshold
    assert_eq!(b.time_left_secs(), None);
}

#[test]
fn health_from_design_capacity() {
    let b = build(&energy_raw(), false);
    let h = b.health_pct.get().unwrap();
    assert!((h - 91.8).abs() < 0.1);
}
