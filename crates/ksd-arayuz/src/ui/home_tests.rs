use super::*;
use ksd_olcum::reading::{Reading, Why};
use ksd_olcum::system::SystemSummary;

fn snap(cpu: f32, ram: f32) -> Snapshot {
    let system = SystemSummary {
        cpu_total: cpu,
        ram_used_pct: ram,
        ..SystemSummary::default()
    };
    Snapshot {
        ready: true,
        system,
        ..Snapshot::default()
    }
}

fn state(cpu: f64, memory: f64, io: f64) -> State {
    State {
        waits: Some(Waits { cpu, memory, io }),
        ..State::default()
    }
}

#[test]
fn full_use_alone_is_no_bottleneck() {
    // Work that nobody waits for may use the whole processor.
    assert_eq!(
        tiles(&snap(99.0, 40.0), state(0.0, 0.0, 0.0).waits)[0].level,
        1
    );
    assert_eq!(
        tiles(&snap(99.0, 40.0), state(0.5, 0.0, 0.0).waits)[0].level,
        2
    );
    assert_eq!(state(0.0, 0.0, 0.0).alarms(&snap(20.0, 40.0)), 0);
    assert_eq!(state(0.0, 0.3, 0.0).alarms(&snap(20.0, 40.0)), 2);
    let mut lost = snap(20.0, 40.0);
    lost.offline = true;
    assert_eq!(state(0.0, 0.0, 0.0).alarms(&lost), OFFLINE);
}

#[test]
fn a_sleeping_card_is_not_idle_at_zero() {
    let mut s = snap(1.0, 1.0);
    s.gpus = vec![ksd_olcum::gpu::GpuInfo {
        util_pct: Reading::Unmeasured(Why::Asleep),
        ..Default::default()
    }];
    let all = tiles(&s, None);
    let card = all.iter().find(|t| t.id == "gpu0").unwrap();
    assert_eq!((card.value.as_str(), card.level), ("—", 0));
    assert!(card.share < 0.0 && !card.detail.is_empty());
}

#[test]
fn traffic_without_tcp_is_shown_without_a_culprit() {
    let mut s = snap(1.0, 1.0);
    s.network = std::sync::Arc::new(ksd_olcum::network::NetworkSample {
        status: Reading::new((), "test"),
        ..Default::default()
    });
    s.split.udp.rx_bps = 2e6;
    let (rows, note) = users(&s);
    assert_eq!(rows.len(), 1);
    assert!(rows[0].who.starts_with("UDP/QUIC") && !note.is_empty());
}

#[test]
fn a_hot_processor_stands_out_without_load() {
    let mut s = snap(30.0, 40.0);
    s.system.cpu_temp_c = Reading::new(93.0, "test");
    let calm = state(0.0, 0.0, 0.0);
    assert_eq!(calm.alarms(&s), HOT);
    s.system.cpu_temp_c = Reading::new(80.0, "test");
    assert_eq!(calm.alarms(&s), 0);
}
