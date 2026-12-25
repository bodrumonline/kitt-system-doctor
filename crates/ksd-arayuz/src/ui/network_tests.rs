use super::*;
use ksd_olcum::network::{Connection, TcpHealth, UdpSocket, Usage};
use ksd_olcum::reading::Reading;

fn connection(rx: f64, tx: f64, health: TcpHealth) -> Connection {
    Connection {
        local: "192.0.2.1:5000".parse().unwrap(),
        remote: "198.51.100.7:443".parse().unwrap(),
        same_host: false,
        process: Reading::Unmeasured(Why::PermissionDenied),
        service: None,
        cgroup: None,
        rx_bps: rx,
        tx_bps: tx,
        rx_wire_bps: rx,
        tx_wire_bps: tx,
        health,
    }
}

#[test]
fn the_limit_of_a_transfer_names_the_side_that_waits() {
    let slow_reader = TcpHealth {
        unread_bytes: 200_000,
        ..TcpHealth::default()
    };
    let far_side = TcpHealth {
        remote_window_share: 0.8,
        busy_share: 1.0,
        ..TcpHealth::default()
    };
    let lossy = TcpHealth {
        retransmit_bps: 5e4,
        remote_window_share: 0.8,
        ..TcpHealth::default()
    };
    let nothing = TcpHealth::default();
    let of = |rx, tx, h| tables::limit(&connection(rx, tx, h)).0;
    let all = [
        of(1e6, 0.0, slow_reader),
        of(0.0, 1e6, far_side),
        of(0.0, 1e6, lossy),
        of(1e6, 0.0, nothing),
        of(10.0, 10.0, slow_reader),
    ];
    for (i, a) in all.iter().enumerate() {
        assert!(!all[..i].contains(a), "{a}");
    }
}

#[test]
fn candidates_never_carry_numbers_and_verified_ones_come_first() {
    let id = ProcId {
        pid: 7,
        start_ticks: 1,
    };
    let sample = NetworkSample {
        udp: vec![
            UdpSocket {
                local: "0.0.0.0:41641".parse().unwrap(),
                remote: None,
                process: Reading::new(id, "test"),
                cgroup: None,
            },
            UdpSocket {
                local: "192.0.2.1:6000".parse().unwrap(),
                remote: Some("198.51.100.7:443".parse().unwrap()),
                process: Reading::new(id, "test"),
                cgroup: None,
            },
        ],
        ..NetworkSample::default()
    };
    let counted = Counted {
        at: 0.0,
        rows: vec![("browser (9)".into(), 5000.0, 100.0)],
        coverage: Some(1.4),
    };
    let mut names = HashMap::from([(id, "tail".to_string())]);
    let rows = tables::udp(&sample, &mut names, Some(&counted));
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].level, 3);
    assert!(rows[1..].iter().all(|r| r.c == "—" && r.d == "—"));
    assert!(rows[1].e.contains("QUIC"));
    assert!(tables::udp_note(Some(&counted)).contains("100"));
}

#[test]
fn traffic_of_unreadable_processes_is_listed_as_such() {
    let sample = NetworkSample {
        unknown_process: Usage {
            rx_bps: 1000.0,
            tcp_sockets: 2,
            ..Usage::default()
        },
        ..NetworkSample::default()
    };
    let (rows, ids) = tables::processes(&sample, &mut HashMap::new());
    assert_eq!((rows.len(), ids.len()), (1, 0));
    assert_eq!((rows[0].id, rows[0].level), (-1, 1));
    // Two connections that carry nothing: a measured zero, not a gap.
    assert!(rows[0].c.starts_with('0'), "{}", rows[0].c);
}

#[test]
fn a_services_timer_is_named_only_once_it_is_known() {
    let mut c = connection(1e6, 0.0, TcpHealth::default());
    c.service = Some("backup.service".into());
    c.cgroup = Some("/system.slice/backup.service".into());
    let sample = NetworkSample {
        services: vec![ksd_olcum::network::ServiceUsage {
            service: "backup.service".into(),
            usage: Usage::default(),
        }],
        connections: vec![c],
        ..NetworkSample::default()
    };
    let units = tables::units(&sample);
    let row = |o: &HashMap<_, _>| tables::programs(&sample, &units, o).0[0].f.clone();
    let none = row(&HashMap::new());
    let timer = row(&HashMap::from([(
        "backup.service".to_string(),
        Some(vec!["backup.timer".to_string()]),
    )]));
    let unread = row(&HashMap::from([("backup.service".to_string(), None)]));
    assert_eq!(timer, "backup.timer");
    assert!(none != unread && none != timer);
}

#[test]
fn a_dropped_remainder_is_not_a_measured_zero() {
    let r = ksd_olcum::udp::Rates {
        rx_bps: 0.0,
        tx_bps: 5000.0,
    };
    let text = facts::estimate(r);
    assert!(text.starts_with("↓ ~0 ") && !text.ends_with("~0"), "{text}");
}
