use super::*;

const MEMINFO: &str = "MemTotal:       65432100 kB\nMemFree:         1000000 kB\n\
    MemAvailable:   40000000 kB\nSwapCached:            0 kB\n\
    SwapTotal:       8388604 kB\nSwapFree:        8388000 kB\n";
const VMSTAT: &str = "pswpin 3\npswpout 10\noom_kill 2\noom_kill_x 9\n";

#[test]
fn reads_sizes_in_bytes() {
    let m = parse(MEMINFO, VMSTAT, 4096).unwrap();
    assert_eq!(m.total, 65_432_100 * 1024);
    assert_eq!(m.swap_used(), 604 * 1024);
    assert_eq!(
        (m.swapped_in, m.swapped_out, m.oom_kills),
        (12288, 40960, 2)
    );
}

#[test]
fn a_missing_counter_is_not_zero() {
    assert_eq!(parse(MEMINFO, "pswpin 3\npswpout 10\n", 4096), None);
}

#[test]
fn reads_this_machine() {
    let m = read().unwrap();
    assert!(m.total > 0 && m.available <= m.total);
}
