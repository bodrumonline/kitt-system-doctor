use super::*;

const ROUTES: &str = "\
Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT
wlan0\t00000000\t0100A8C0\t0003\t0\t0\t600\t00000000\t0\t0\t0
eth0\t00000000\t0101A8C0\t0003\t0\t0\t100\t00000000\t0\t0\t0
eth0\t0001A8C0\t00000000\t0001\t0\t0\t100\t00FFFFFF\t0\t0\t0
";

#[test]
fn lowest_metric_default_route_wins() {
    let (gw, iface) = parse_gateway(ROUTES).unwrap();
    assert_eq!(
        (gw, iface.as_str()),
        (Ipv4Addr::new(192, 168, 1, 1), "eth0")
    );
    assert!(parse_gateway("header\n").is_none());
}

#[test]
fn loss_is_visible_and_total_loss_has_no_latency() {
    let l = summarize(4, vec![3.0, 1.0, 2.0]).unwrap();
    assert_eq!((l.sent, l.received), (4, 3));
    assert_eq!((l.min_ms, l.median_ms, l.max_ms), (1.0, 2.0, 3.0));
    assert!(summarize(4, vec![]).is_none());
    assert_eq!(l.loss(), 0.25);
}

#[test]
fn jitter_is_the_change_between_neighbours_not_the_spread() {
    let even = summarize(4, vec![10.0, 20.0, 30.0, 40.0]).unwrap();
    let restless = summarize(4, vec![10.0, 40.0, 10.0, 40.0]).unwrap();
    assert_eq!((even.jitter_ms, restless.jitter_ms), (10.0, 30.0));
}

#[test]
fn a_ping_that_is_told_to_stop_counts_only_what_it_sent() {
    let go_on = AtomicBool::new(false);
    if let Ok(Some(l)) = ping_while(Ipv4Addr::LOCALHOST, 50, Duration::from_millis(20), &go_on) {
        assert_eq!((l.sent, l.received), (1, 1));
    }
}

#[test]
fn the_way_to_this_machine_ends_at_once() {
    if let Ok((hops, reached)) = trace(Ipv4Addr::LOCALHOST) {
        assert!(reached);
        assert_eq!(hops.len(), 1);
    }
}

#[test]
fn loopback_answers() {
    let l = ping(Ipv4Addr::LOCALHOST, 2, Duration::from_millis(1));
    // Environments that forbid ping sockets must report it, not invent data.
    match l {
        Ok(Some(l)) => assert!(l.received == 2 && l.max_ms < 1000.0),
        Ok(None) => panic!("loopback did not answer"),
        Err(e) => assert!(matches!(
            e.kind(),
            io::ErrorKind::PermissionDenied | io::ErrorKind::Unsupported
        )),
    }
}

#[test]
fn an_answered_series_ends_without_waiting_for_latecomers() {
    let started = Instant::now();
    if let Ok(Some(l)) = ping(Ipv4Addr::LOCALHOST, 5, Duration::from_millis(20)) {
        assert_eq!(l.received, 5);
        assert!(started.elapsed() >= Duration::from_millis(80), "paced");
        assert!(started.elapsed() < LATE);
    }
}
