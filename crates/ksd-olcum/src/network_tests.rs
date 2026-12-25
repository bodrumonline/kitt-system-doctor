use super::*;
use crate::netlink::put_attr;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;

fn diag_message(inode: u32, received: u64, sent: u64) -> Vec<u8> {
    let mut b = vec![0u8; MSG_LEN];
    b[0] = libc::AF_INET as u8;
    b[4..6].copy_from_slice(&5000u16.to_be_bytes());
    b[6..8].copy_from_slice(&443u16.to_be_bytes());
    b[8..12].copy_from_slice(&[10, 0, 0, 2]);
    b[24..28].copy_from_slice(&[1, 2, 3, 4]);
    b[44..52].copy_from_slice(&77u64.to_ne_bytes());
    b[68..72].copy_from_slice(&inode.to_ne_bytes());
    let mut info = vec![0u8; TCP_INFO_MIN];
    info[68..72].copy_from_slice(&44_000u32.to_ne_bytes());
    info[128..136].copy_from_slice(&received.to_ne_bytes());
    info[200..208].copy_from_slice(&sent.to_ne_bytes());
    put_attr(&mut b, INET_DIAG_INFO, &info);
    put_attr(&mut b, INET_DIAG_CGROUP_ID, &9u64.to_ne_bytes());
    b
}

#[test]
fn parses_addresses_identity_and_counters() {
    let s = parse(&diag_message(123, 1000, 50)).unwrap();
    assert_eq!(s.remote.to_string(), "1.2.3.4:443");
    assert_eq!(s.local.to_string(), "10.0.0.2:5000");
    assert_eq!((s.cookie, s.inode, s.cgroup), (77, 123, 9));
    assert_eq!((s.counters.received, s.counters.sent), (1000, 50));
    assert_eq!(s.health.rtt_ms, 44.0);
}

#[test]
fn messages_without_tcp_info_are_ignored() {
    assert!(parse(&[0u8; MSG_LEN]).is_none());
    assert!(parse(&[0u8; 10]).is_none());
}

#[test]
fn rates_and_limits_use_the_interval() {
    let s = parse(&diag_message(1, 3000, 500)).unwrap();
    let t = Tracked {
        counters: s.counters,
        inode: 1,
        cgroup: None,
        owner: None,
    };
    let before = Counters {
        received: 1000,
        ..Default::default()
    };
    let c = connection(&s, before, &t, 2.0);
    assert_eq!((c.rx_bps, c.tx_bps), (1000.0, 250.0));
    assert!(!c.same_host);
    assert_eq!(c.process.why(), Some(Why::PermissionDenied));
}

#[test]
fn udp_only_process_is_unmeasured_not_zero() {
    let id = ProcId {
        pid: 1,
        start_ticks: 2,
    };
    let mut n = NetworkSample {
        status: Reading::new((), SOURCE),
        ..Default::default()
    };
    n.processes.entry(id).or_default().udp_sockets = 1;
    let (rx, _, partial) = n.process(id, true);
    assert_eq!((rx.why(), partial), (Some(Why::NotReported), true));
    let other = ProcId {
        pid: 3,
        start_ticks: 4,
    };
    assert_eq!(n.process(other, true).0.get(), Some(0.0));
    assert_eq!(n.process(other, false).0.why(), Some(Why::PermissionDenied));
}

#[test]
fn socket_links() {
    assert_eq!(socket_inode("socket:[991]"), Some(991));
    assert_eq!(socket_inode("/dev/null"), None);
}

fn transfer(bytes: usize) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap();
    let t = thread::spawn(move || {
        let mut v = Vec::new();
        l.accept().unwrap().0.read_to_end(&mut v).unwrap();
        v.len()
    });
    TcpStream::connect(addr)
        .unwrap()
        .write_all(&vec![1; bytes])
        .unwrap();
    assert_eq!(t.join().unwrap(), bytes);
}

/// Opened and closed between two samples: only the close notification knows.
#[test]
fn short_connections_are_counted() {
    let mut n = NetworkCollector::new();
    assert_eq!(n.sample().status.why(), Some(Why::NoBaseline));
    let started = n.last.unwrap();
    const BYTES: usize = 3_000_000;
    transfer(BYTES);
    thread::sleep(Duration::from_millis(100));
    let s = n.sample();
    if s.incomplete {
        eprintln!("skipped: close notifications unavailable here");
        return;
    }
    let secs = n.last.unwrap().duration_since(started).as_secs_f64();
    // Both ends are local, so the bytes appear once sent and once received.
    let seen = s.tcp.same_host_bps * secs;
    assert!(seen >= 2.0 * BYTES as f64, "seen {seen}");
}
