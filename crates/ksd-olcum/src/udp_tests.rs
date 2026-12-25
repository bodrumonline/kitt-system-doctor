use super::*;
use crate::network::TcpHealth;
use crate::reading::Reading;

fn tcp(rx: f64, tx: f64) -> Connection {
    Connection {
        local: "192.0.2.2:1".parse().unwrap(),
        remote: "198.51.100.1:443".parse().unwrap(),
        same_host: false,
        process: Reading::default(),
        service: None,
        cgroup: None,
        rx_bps: rx,
        tx_bps: tx,
        rx_wire_bps: rx,
        tx_wire_bps: tx,
        health: TcpHealth::default(),
    }
}

#[test]
fn the_rest_of_the_link_is_not_tcp() {
    let c = [tcp(300_000.0, 10_000.0), tcp(200_000.0, 0.0)];
    let r = not_tcp(1_500_000.0, 60_000.0, c.iter());
    assert_eq!(
        r,
        Rates {
            rx_bps: 1_000_000.0,
            tx_bps: 50_000.0
        }
    );
}

#[test]
fn counting_error_is_not_reported_as_udp() {
    let c = [tcp(10_000_000.0, 100_000.0)];
    assert_eq!(not_tcp(10_300_000.0, 110_000.0, c.iter()), Rates::default());
}

#[test]
fn reads_the_kernel_counter() {
    let out = "{\"type\": \"attached_probes\", \"data\": {\"probes\": 6}}\n\
        {\"type\": \"map\", \"data\": {\"@rx\": {\"4242\": 5000000, \"17\": 12}}}\n\
        {\"type\": \"map\", \"data\": {\"@tx\": {\"4242\": 800}}}\n\
        {\"type\": \"map\", \"data\": {\"@v6\": {}}}\n";
    let m = parse_counter(out);
    assert_eq!(m[&4242], (5_000_000, 800));
    assert_eq!(m[&17], (12, 0));
    // The return values only count when no packet was seen being handed over.
    let returned = "{\"type\": \"map\", \"data\": {\"@returned\": {\"4242\": 9000000}}}\n";
    assert_eq!(
        parse_counter(&format!("{returned}{out}"))[&4242],
        (5_000_000, 800)
    );
    assert_eq!(parse_counter(returned)[&4242], (9_000_000, 0));
}

#[test]
fn an_error_is_not_read_as_four_gigabytes() {
    let (program, args) = counter_command(7);
    assert!(!args[3].contains("int64") && args[3].contains("(int32)retval > 0"));
    assert!(program.starts_with('/'));
}

#[test]
fn the_counter_ends_by_itself() {
    let (_, args) = counter_command(7);
    assert!(args[3].contains("interval:s:7 {") && args[3].contains("exit()"));
    assert!(args[3].contains(&format!("/pid == {} && tid == pid/", std::process::id())));
}

#[test]
fn packets_are_found_by_name_not_by_place() {
    let v4 = "Ip: Forwarding ForwDatagrams InDelivers\nIp: 1 7 99\n\
              Udp: InDatagrams NoPorts OutDatagrams\nUdp: 10 3 20\n\
              UdpLite: InDatagrams\nUdpLite: 5\n";
    let v6 = "Ip6OutForwDatagrams  1\nUdp6InDatagrams     2\nUdp6OutDatagrams 4\n";
    assert_eq!(parse_packets(v4, v6), Some([12, 24, 8]));
    assert_eq!(parse_packets(v4, ""), Some([10, 20, 7]));
    assert_eq!(parse_packets("", v6), None);
}

#[test]
fn traffic_without_udp_packets_is_not_called_udp() {
    let rest = Rates {
        rx_bps: 5e6,
        tx_bps: 1e5,
    };
    let quiet = Packets {
        forwarded: 4000.0,
        ..Packets::default()
    };
    let s = split(Rates::default(), rest, Some(quiet));
    assert_eq!((s.udp, s.other), (Rates::default(), rest));
    let busy = Packets {
        received: 4000.0,
        sent: 500.0,
        forwarded: 0.0,
    };
    let s = split(Rates::default(), rest, Some(busy));
    assert_eq!((s.udp, s.other), (rest, Rates::default()));
    // An unreadable counter proves nothing.
    assert_eq!(split(Rates::default(), rest, None).other, rest);
}
