use super::*;

#[test]
fn reads_cores_clocks_and_heat_limits() {
    let root = std::env::temp_dir().join(format!("ksd-cpu-{}", std::process::id()));
    let put = |p: &str, v: &str| {
        let p = root.join(p);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, v).unwrap();
    };
    for (cpu, core) in [(0, 0), (1, 1), (2, 0), (3, 1)] {
        put(&format!("cpu{cpu}/topology/physical_package_id"), "0\n");
        put(&format!("cpu{cpu}/topology/core_id"), &format!("{core}\n"));
        put(&format!("cpu{cpu}/cpufreq/scaling_cur_freq"), "4200000\n");
    }
    put("cpu0/cpufreq/cpuinfo_max_freq", "5000000\n");
    put("cpufreq/boost", "1\n");
    let s = read_in(&root, 4, None);
    assert_eq!(s.info.cores[2], (0, 0));
    assert_eq!(s.info.packages(), 1);
    assert_eq!(s.info.max_mhz, Some(5000));
    assert_eq!(s.info.boost, Some(true));
    assert_eq!(s.mhz[3].get(), Some(4200));
    // AMD has no such counter: unknown, not "never".
    assert_eq!(s.throttled.why(), Some(Why::NotReported));
    for cpu in 0..4 {
        put(
            &format!("cpu{cpu}/thermal_throttle/core_throttle_count"),
            "2",
        );
    }
    assert_eq!(read_in(&root, 4, None).throttled.get(), Some(8));
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn what_is_known_is_not_read_again() {
    let known = CpuInfo {
        governor: Some("performance".into()),
        ..CpuInfo::default()
    };
    let state = read_in(Path::new("/nonexistent"), 1, Some(known.clone()));
    assert_eq!(state.info, known);
}
