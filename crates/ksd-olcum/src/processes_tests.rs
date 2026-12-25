use super::*;
use std::time::Duration;

#[test]
fn status_nonzero_cpu_is_running_while_asleep() {
    assert_eq!(derive_status('S', Some(0.5)), "Running");
    assert_eq!(derive_status('D', Some(0.5)), "Running");
}

#[test]
fn status_stopped_and_zombie_win_over_cpu() {
    assert_eq!(derive_status('T', Some(5.0)), "Stopped");
    assert_eq!(derive_status('Z', Some(5.0)), "Zombie");
}

#[test]
fn status_without_cpu_follows_the_kernel_state() {
    for s in ['S', 'I', 'P', 'K', 'W'] {
        assert_eq!(derive_status(s, Some(0.0)), "Idle", "state={s}");
    }
    assert_eq!(derive_status('R', None), "Running");
    assert_eq!(derive_status('D', None), "Waiting");
    assert_eq!(derive_status('t', None), "Stopped");
    assert_eq!(derive_status('?', None), "Unknown");
}

#[test]
fn stat_with_spaces_and_parentheses_in_the_name() {
    let line = "42 (a) b (c) S 1 42 42 0 -1 4194304 5 0 0 0 30 12 0 0 20 0 7 0 9999 2048 3 18446744073709551615";
    let s = parse_stat(line).unwrap();
    assert_eq!(s.comm, "a) b (c");
    assert_eq!((s.state, s.parent, s.cpu_ticks), ('S', 1, 42));
    assert_eq!((s.threads, s.start_ticks), (7, 9999));
    assert_eq!((s.virt_bytes, s.rss_pages), (2048, 3));
    assert!(parse_stat("42 (x) S 1").is_none());
}

#[test]
fn io_counters_ignore_cached_reads() {
    let t = "rchar: 9\nwchar: 8\nsyscr: 1\nsyscw: 1\nread_bytes: 4096\nwrite_bytes: 512\ncancelled_write_bytes: 0\n";
    assert_eq!(parse_io(t), Some((4096, 512)));
    assert_eq!(parse_io("rchar: 9\n"), None);
}

#[test]
fn rate_is_independent_of_the_interval() {
    let t0 = Instant::now();
    for ms in [250u64, 1000, 2000] {
        let bytes = 50 * 1024 * 1024 * ms / 1000;
        let r = rate(bytes, 0, t0 + Duration::from_millis(ms), t0).unwrap();
        assert!((r - 50.0 * 1024.0 * 1024.0).abs() < 1.0, "{ms} ms: {r}");
    }
    assert_eq!(rate(5, 0, t0, t0), None);
}

#[test]
fn first_scan_has_no_rates_and_the_second_does() {
    let me = std::process::id();
    let mut s = ProcessScanner::new();
    let find = |v: Vec<ProcInfo>| v.into_iter().find(|p| p.pid == me).unwrap();
    let first = find(s.scan(true));
    assert_eq!(first.cpu_pct.why(), Some(Why::NoBaseline));
    assert_eq!(first.disk_read_bps.why(), Some(Why::NoBaseline));
    assert!(!first.exe.is_empty() && !first.cmd.is_empty());
    let second = find(s.scan(true));
    assert!(second.cpu_pct.get().is_some());
    assert!(second.disk_write_bps.get().is_some());
    assert_eq!(first.id(), second.id());
    assert_eq!(start_ticks(me), Some(second.start_ticks));
}

#[test]
fn a_reused_pid_does_not_inherit_counters() {
    let me = std::process::id();
    let mut s = ProcessScanner::new();
    s.scan(false);
    s.known.get_mut(&me).unwrap().id.start_ticks += 1;
    s.last = None;
    let p = s.scan(false).into_iter().find(|p| p.pid == me).unwrap();
    assert_eq!(p.cpu_pct.why(), Some(Why::NoBaseline));
}

#[test]
fn find_config_paths_returns_empty_for_unknown_binary() {
    // No `.unlikely_to_exist_xyz_123_ksd` dir under HOME or /etc.
    let paths = find_config_paths("unlikely_to_exist_xyz_123_ksd", "");
    assert!(paths.is_empty(), "expected empty, got {paths:?}");
}

#[test]
fn find_config_paths_empty_inputs_yields_empty() {
    let paths = find_config_paths("", "");
    assert!(paths.is_empty());
}
