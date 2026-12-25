use super::*;

fn attr(kind: u16, payload: &[u8]) -> Vec<u8> {
    let mut b = Vec::new();
    put_attr(&mut b, kind, payload);
    b
}

#[test]
fn derives_quality_pct_from_dbm() {
    assert_eq!(dbm_to_pct(-50.0), 100.0);
    assert_eq!(dbm_to_pct(-75.0), 50.0);
    assert_eq!(dbm_to_pct(-100.0), 0.0);
    // Clamped beyond the usable range.
    assert_eq!(dbm_to_pct(-30.0), 100.0);
    assert_eq!(dbm_to_pct(-120.0), 0.0);
}

#[test]
fn station_signal_and_rates() {
    let mut b = attr(STA_SIGNAL, &[(-39i8) as u8]);
    let mut rate = attr(RATE_BITRATE, &722u16.to_ne_bytes());
    rate.extend(attr(RATE_BITRATE32, &722u32.to_ne_bytes()));
    b.extend(attr(STA_TX_BITRATE, &rate));
    let s = parse_station(&b);
    assert_eq!(s.signal_dbm, Some(-39.0));
    assert_eq!(s.tx_mbps, Some(72.2));
    assert_eq!(s.rx_mbps, None);
}

#[test]
fn zero_dbm_is_a_missing_reading() {
    assert_eq!(parse_station(&attr(STA_SIGNAL, &[0])).signal_dbm, None);
}

#[test]
fn interface_without_a_name_is_skipped() {
    assert!(parse_interface(&attr(ATTR_IFINDEX, &3u32.to_ne_bytes())).is_none());
}

#[test]
fn channel_is_read_from_multi_link_data() {
    let mut link = attr(ATTR_WIPHY_FREQ, &5180u32.to_ne_bytes());
    link.extend(attr(ATTR_CHANNEL_WIDTH, &3u32.to_ne_bytes()));
    let mut b = attr(ATTR_IFINDEX, &3u32.to_ne_bytes());
    b.extend(attr(ATTR_IFNAME, b"wlan0\0"));
    b.extend(attr(ATTR_MLO_LINKS, &attr(1, &link)));
    let (i, name, info) = parse_interface(&b).unwrap();
    assert_eq!((i, name.as_str()), (3, "wlan0"));
    assert_eq!(info.frequency_mhz.get(), Some(5180));
    assert_eq!(info.width_mhz.get(), Some(80));
}
