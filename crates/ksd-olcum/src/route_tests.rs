use super::*;

#[test]
fn loopback_route_is_direct() {
    let r = to(Ipv4Addr::LOCALHOST).unwrap();
    assert_eq!(
        (r.interface.as_str(), r.gateway, r.tunnel),
        ("lo", None, false)
    );
}

#[test]
fn local_addresses_have_an_interface() {
    assert_eq!(addresses()[&IpAddr::from([127, 0, 0, 1])], "lo");
}

#[test]
fn tells_internet_from_private_addresses() {
    for ip in ["8.8.8.8", "100.128.0.1", "172.32.0.1"] {
        assert!(is_public(ip.parse().unwrap()), "{ip}");
    }
    for ip in [
        "10.0.0.1",
        "192.168.1.1",
        "172.16.0.1",
        "100.100.100.100",
        "127.0.0.1",
        "169.254.1.1",
        "224.0.0.1",
    ] {
        assert!(!is_public(ip.parse().unwrap()), "{ip}");
    }
}

#[test]
fn reads_relayed_direct_and_exit_peers() {
    let t = parse_tailscale(
        "100.64.0.1  masaustu  ben@  linux    -\n\
         100.64.0.2  sunucu    ben@  linux    active; relay \"sin\", tx 1204 rx 900\n\
         100.64.0.3  telefon   ben@  android  active; direct 203.0.113.7:41641, tx 5 rx 6\n\
         100.64.0.4  cikis     ben@  linux    active; exit node; direct 203.0.113.9:41641\n\
         100.64.0.5  eski      ben@  windows  offline, last seen 26d ago\n\
         100.64.0.6  aday      ben@  linux    idle; offers exit node\n\
         \n# Health check:\n#     - bir uyari var\n",
    );
    let names: Vec<_> = t
        .active
        .iter()
        .map(|p| (p.name.as_str(), p.relay.as_deref()))
        .collect();
    assert_eq!(
        names,
        [("sunucu", Some("sin")), ("telefon", None), ("cikis", None)]
    );
    assert_eq!(t.exit_node.as_deref(), Some("cikis"));
}
