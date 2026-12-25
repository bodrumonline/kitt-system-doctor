use super::*;

const DEV: &str = "Inter-|   Receive                                                |  Transmit
 face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed
    lo: 5000 10 0 0 0 0 0 0 5000 10 0 0 0 0 0 0
wlp3s0: 1000000 900 0 1 0 0 0 0 200000 700 0 2 0 0 0 0
docker0: 1 1 0 0 0 0 0 0 1 1 0 0 0 0 0 0
enp8s0:4000 4 0 0 0 0 0 0 8000 8 0 0 0 0 0 0
";

#[test]
fn reads_received_and_sent_bytes_of_real_interfaces() {
    assert_eq!(
        parse(DEV),
        [
            ("enp8s0".to_string(), (4000, 8000)),
            ("wlp3s0".to_string(), (1_000_000, 200_000)),
        ]
    );
}

#[test]
fn rates_need_an_earlier_value_and_never_go_backwards() {
    let mut i = Interfaces::default();
    let mac = |_: &str| String::new();
    assert!(i.rates(DEV, 0.0, mac).iter().all(|n| n.rx_bps == 0.0));
    let later = DEV
        .replace("1000000 900", "3000000 900")
        .replace("enp8s0:4000", "enp8s0:100");
    let n = i.rates(&later, 2.0, mac);
    assert_eq!((n[1].rx_bps, n[1].tx_bps), (1e6, 0.0));
    assert_eq!(n[0].rx_bps, 0.0);
}

#[test]
fn an_unknown_interface_is_unmeasured_not_zero() {
    assert!(bytes("lo").is_ok());
    assert_eq!(bytes("ksd-none"), Err(Why::NotReported));
}
