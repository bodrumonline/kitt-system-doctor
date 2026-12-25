use super::*;

const PDEV: &str = "0000:00:02.0";

/// Work on all engines together, and memory held in the system's.
fn parsed(text: &str) -> Option<(u64, u64, Option<u64>)> {
    let (id, c) = parse_fdinfo(text, PDEV)?;
    let busy = c.engines.values().map(|e| e.busy).sum();
    Some((id, busy, c.held.map(|h| h.system)))
}

#[test]
fn sums_render_and_compute_for_matching_pdev() {
    let fdinfo = "\
drm-client-id:\t475
drm-pdev:\t0000:00:02.0
drm-engine-render:\t1000 ns
drm-engine-copy:\t50 ns
drm-engine-compute:\t250 ns
";
    assert_eq!(parsed(fdinfo), Some((475, 1250, None)));
}

#[test]
fn ignores_other_cards() {
    let fdinfo = "\
drm-client-id:\t1
drm-pdev:\t0000:03:00.0
drm-engine-render:\t999 ns
";
    assert_eq!(parsed(fdinfo), None);
}

#[test]
fn missing_client_id_yields_none() {
    let fdinfo = "\
drm-pdev:\t0000:00:02.0
drm-engine-render:\t1000 ns
";
    assert_eq!(parsed(fdinfo), None);
}

#[test]
fn no_pdev_line_yields_none() {
    let fdinfo = "drm-client-id:\t1\ndrm-engine-render:\t1000 ns\n";
    assert_eq!(parsed(fdinfo), None);
}

#[test]
fn pdev_after_engine_lines_still_matches() {
    let fdinfo = "\
drm-client-id:\t7
drm-engine-render:\t300 ns
drm-pdev:\t0000:00:02.0
";
    assert_eq!(parsed(fdinfo), Some((7, 300, None)));
}

#[test]
fn malformed_engine_value_is_skipped() {
    let fdinfo = "\
drm-client-id:\t2
drm-pdev:\t0000:00:02.0
drm-engine-render:\tnonsense
drm-engine-compute:\t40 ns
";
    assert_eq!(parsed(fdinfo), Some((2, 40, None)));
}

#[test]
fn sums_resident_memory_across_regions() {
    let fdinfo = "\
drm-client-id:\t9
drm-pdev:\t0000:00:02.0
drm-engine-render:\t100 ns
drm-resident-system0:\t2048 KiB
drm-resident-stolen-system0:\t1 MiB
";
    assert_eq!(parsed(fdinfo), Some((9, 100, Some(3 << 20))));
}

#[test]
fn missing_resident_keys_yield_none_memory() {
    let fdinfo = "\
drm-client-id:\t3
drm-pdev:\t0000:00:02.0
drm-engine-render:\t10 ns
drm-total-system0:\t512 KiB
";
    assert_eq!(parsed(fdinfo), Some((3, 10, None)));
}

#[test]
fn malformed_resident_value_is_skipped() {
    let fdinfo = "\
drm-client-id:\t4
drm-pdev:\t0000:00:02.0
drm-resident-system0:\tnonsense
drm-resident-stolen-system0:\t4 KiB
";
    assert_eq!(parsed(fdinfo), Some((4, 0, Some(4096))));
}

#[test]
fn parse_size_handles_units_and_bare_bytes() {
    assert_eq!(parse_size("512"), Some(512));
    assert_eq!(parse_size("2 KiB"), Some(2048));
    assert_eq!(parse_size("3 MiB"), Some(3 << 20));
    assert_eq!(parse_size("1 GiB"), Some(1 << 30));
    assert_eq!(parse_size("1 parsec"), None);
    assert_eq!(parse_size(""), None);
}

const ARC: &str = "drm-driver:\txe\ndrm-client-id:\t5\ndrm-pdev:\t0000:00:02.0\n\
drm-resident-system:\t4 KiB\ndrm-resident-vram0:\t2 MiB\n\
drm-cycles-rcs:\t300\ndrm-total-cycles-rcs:\t1000\n";

#[test]
fn own_memory_and_system_memory_are_kept_apart() {
    let (_, c) = parse_fdinfo(ARC, PDEV).unwrap();
    let held = Held {
        system: 4096,
        own: 2 << 20,
    };
    assert_eq!(c.held, Some(held));
}

#[test]
fn the_newer_driver_counts_cycles() {
    let before = HashMap::from([(
        5,
        HashMap::from([(
            "rcs".to_string(),
            Engine {
                busy: 100,
                passed: Some(600),
            },
        )]),
    )]);
    let now = HashMap::from([parse_fdinfo(ARC, PDEV).unwrap()]);
    assert_eq!(utilization(&before, &now, Some(1.0)).get(), Some(50.0));
    assert_eq!(
        utilization(&before, &now, None).why(),
        Some(Why::NoBaseline)
    );
}

#[test]
fn a_driver_without_engine_counters_has_no_load() {
    let text = "drm-client-id:\t5\ndrm-pdev:\t0000:00:02.0\n";
    let now = HashMap::from([parse_fdinfo(text, PDEV).unwrap()]);
    let load = utilization(&HashMap::new(), &now, Some(1.0));
    assert_eq!(load.why(), Some(Why::NotReported));
}

#[test]
fn power_is_the_energy_between_two_looks() {
    let t = Instant::now();
    let later = t + std::time::Duration::from_secs(2);
    let mut last = None;
    let first = power(Reading::new(1_000_000, "x"), &mut last, t);
    assert_eq!(first.why(), Some(Why::NoBaseline));
    let second = power(Reading::new(61_000_000, "x"), &mut last, later);
    assert_eq!(second.get(), Some(30.0));
    let gone = power(Reading::Unmeasured(Why::Resting), &mut last, later);
    assert_eq!(gone.why(), Some(Why::Resting));
    assert!(last.is_none(), "a pause must not be averaged");
}

#[test]
fn a_card_without_clients_is_idle() {
    let load = utilization(&HashMap::new(), &HashMap::new(), Some(1.0));
    assert_eq!(format!("{:.0}", load.get().unwrap()), "0");
}
