use super::*;

const DEV: &str = "\
Inter-|   Receive                                                |  Transmit
 face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed
    lo: 100 1 0 0 0 0 0 0 100 1 0 0 0 0 0 0
wlan0: 5000 9 1 2 0 0 0 0 700 8 3 4 0 0 5 0
";

#[test]
fn losses_are_read_from_their_own_columns() {
    let all = parse(DEV);
    assert_eq!(all.len(), 2);
    let c = &all[1].1;
    assert_eq!((c.rx_bytes, c.tx_bytes), (5000, 700));
    assert_eq!((c.rx_errors, c.rx_dropped), (1, 2));
    assert_eq!((c.tx_errors, c.tx_dropped, c.carrier_lost), (3, 4, 5));
}

#[test]
fn an_unplugged_cable_has_no_speed() {
    let dir = std::env::temp_dir().join(format!("ksd-links-{}", std::process::id()));
    let put = |link: &str, file: &str, text: &str| {
        let d = dir.join(link);
        fs::create_dir_all(d.join("device")).unwrap();
        fs::write(d.join(file), text).unwrap();
    };
    put("eth0", "speed", "-1\n");
    put("eth0", "operstate", "down\n");
    put("eth1", "speed", "2500\n");
    put("eth1", "operstate", "up\n");
    put("eth1", "duplex", "full\n");
    fs::create_dir_all(dir.join("virbr0")).unwrap();
    let off = describe(&dir, "eth0");
    let on = describe(&dir, "eth1");
    let bridge = describe(&dir, "virbr0");
    fs::remove_dir_all(&dir).unwrap();
    assert_eq!(
        (off.kind, off.connected, off.speed_mbps),
        (Kind::Ethernet, false, None)
    );
    assert_eq!((on.connected, on.speed_mbps), (true, Some(2500)));
    assert_eq!(on.full_duplex, Some(true));
    assert_eq!(bridge.kind, Kind::Virtual);
}
