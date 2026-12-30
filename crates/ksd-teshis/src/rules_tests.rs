//! The acceptance cases with recorded or measured values, and the same
//! situations without the problem, which must stay silent.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr};

use ksd_olcum::cpu_temp::Limit;
use ksd_olcum::disks::DiskInfo;
use ksd_olcum::dns::DnsServer;
use ksd_olcum::faults::{self, Faults};
use ksd_olcum::gpu::GpuInfo;
use ksd_olcum::input::{Bus, Mouse};
use ksd_olcum::journal::{self, Activity};
use ksd_olcum::latency::Latency;
use ksd_olcum::memory::Memory;
use ksd_olcum::network::TcpHealth;
use ksd_olcum::pressure::Share;
use ksd_olcum::reading::{Lang, Reading, Why};
use ksd_olcum::route::{Route, Tailscale, TailscalePeer};
use ksd_olcum::udp::Rates;
use ksd_olcum::units::{Details, Unit};
use ksd_olcum::wifi::WifiInfo;

use super::*;
use crate::evidence::*;
use crate::finding::{Certainty, Finding, Place, Severity};

const SERVER: Ipv4Addr = Ipv4Addr::new(203, 0, 113, 7);
const NOW: f64 = 1_768_478_400.0;
const MBIT: f64 = 125_000.0;

fn on<T>(v: T) -> Reading<T> {
    Reading::new(v, "test")
}

/// Puts lines as `journalctl -o short-unix` writes them into the evidence.
fn record(e: &mut Evidence, text: &str) {
    e.events = Ok(journal::parse(text));
    let mut boot = 0;
    let lines = text.lines().filter_map(|l| {
        let (at, rest) = l.trim().split_once(' ')?;
        let (program, m) = rest.split_once(' ')?.1.split_once(": ")?;
        let program = program.split('[').next()?;
        boot += u32::from(m.starts_with("Linux version "));
        Some(format!("b{boot} 4 {at} {program}: {m}\n"))
    });
    e.faults = Ok(faults::find_on(
        &faults::from_case(&lines.collect::<String>()),
        &faults::Host::none(),
    ));
}

fn latency(median_ms: f64) -> Latency {
    Latency {
        sent: 16,
        received: 16,
        min_ms: median_ms * 0.8,
        median_ms,
        p90_ms: median_ms * 1.3,
        max_ms: median_ms * 2.0,
        jitter_ms: 0.0,
    }
}

/// A healthy machine on Wi-Fi with nothing to report.
fn healthy() -> Evidence {
    Evidence {
        symptom: Symptom::General,
        at: NOW,
        period: (NOW - 600.0, NOW),
        observed_secs: 8.0,
        uptime_secs: 7200.0,
        cpu: Cpu {
            cores: vec![4.0; 16],
            temp_c: on(52.0),
            ..Cpu::default()
        },
        pressure: Ok(Stalls::default()),
        memory: Ok(MemoryUse {
            now: Memory {
                total: 64 << 30,
                available: 50 << 30,
                ..Memory::default()
            },
            ..MemoryUse::default()
        }),
        gpus: vec![],
        gpu_memory: vec![],
        disks: vec![],
        programs: HashMap::new(),
        units: vec![],
        events: Ok(vec![]),
        faults: Ok(Faults::default()),
        activity: Ok(Activity {
            records: 900,
            programs: 12,
            longest_gap: 9.0,
        }),
        mice: Ok(vec![]),
        mouse_battery: Reading::Unmeasured(Why::NotReported),
        net: Net {
            route: Ok(Route {
                interface: "wlan0".into(),
                gateway: Some(Ipv4Addr::new(192, 168, 1, 1)),
                tunnel: false,
            }),
            link: Some(Link {
                name: "wlan0".into(),
                rx_bps: on(2000.0),
                tx_bps: on(1000.0),
                wifi: Some(WifiInfo {
                    signal_dbm: on(-52.0),
                    frequency_mhz: on(2437),
                    rx_link_mbps: on(286.0),
                    tx_link_mbps: on(286.0),
                    power_save: on(false),
                    ..WifiInfo::default()
                }),
                repeated: Some(0.02),
                channel_busy: Some(0.2),
            }),
            gateway: Ok(latency(3.0)),
            gateway_awake: Ok(latency(2.5)),
            internet: Ok((SERVER, latency(24.0))),
            provider: None,
            dns: vec![(IpAddr::V4(SERVER), Ok(name_server(3, 12.0)))],
            flows: vec![],
            not_tcp: Rates::default(),
            udp_holders: vec![],
            quic: vec![],
            tailscale: None,
            speed_test: SpeedTest::default(),
        },
    }
}

fn name_server(answered: u32, median_ms: f64) -> DnsServer {
    DnsServer {
        address: IpAddr::V4(SERVER),
        sent: 3,
        answered,
        refused: 0,
        median_ms: (answered > 0).then_some(median_ms),
    }
}

fn program(e: &mut Evidence, pid: u32, parent: u32, name: &str) {
    let p = Program {
        parent: Some(parent),
        name: name.into(),
        ..Program::default()
    };
    e.programs.insert(pid, p);
}

fn unit(e: &mut Evidence, name: &str, pids: &[u32]) -> usize {
    e.units.push(UnitUse {
        unit: Unit {
            path: format!("/system.slice/{name}"),
            name: name.into(),
            memory: Some(50 << 20),
            cpu_us: Some(0),
            pids: pids.to_vec(),
            ..Unit::default()
        },
        details: Details {
            active_since_us: Some(100_000_000),
            ..Details::default()
        },
        cpu_pct: Some(0.0),
        ..UnitUse::default()
    });
    e.units.len() - 1
}

/// A backup that fills the uplink: a timer starts a script, restic, then ssh.
/// The speeds and delays are those of a reproduction in an isolated network.
fn backup(e: &mut Evidence, tx_bps: f64) {
    for (pid, parent, name) in [(70, 1, "bash"), (71, 70, "restic"), (72, 71, "ssh")] {
        program(e, pid, parent, name);
    }
    let i = unit(e, "nightly-backup.service", &[70, 71, 72]);
    e.units[i].details.triggered_by = vec!["nightly-backup.timer".into()];
    e.units[i].net_bps = tx_bps;
    e.net.flows.push(Flow {
        source: Source {
            pid: Some(72),
            cgroup: Some("/system.slice/nightly-backup.service".into()),
        },
        remote: IpAddr::V4(Ipv4Addr::new(198, 51, 100, 9)),
        tunnel: false,
        rx_bps: tx_bps / 60.0,
        tx_bps,
        health: TcpHealth {
            rtt_ms: 21.0,
            min_rtt_ms: 19.0,
            ..TcpHealth::default()
        },
        unread_looks: (0, 16),
    });
}

fn link(e: &mut Evidence) -> &mut Link {
    e.net.link.as_mut().unwrap()
}

fn find<'a>(r: &'a Report, id: &str) -> &'a Finding {
    let ids: Vec<_> = r.findings.iter().map(|f| f.id).collect();
    r.findings
        .iter()
        .find(|f| f.id == id)
        .unwrap_or_else(|| panic!("{id} not in {ids:?}"))
}

fn ids(e: &Evidence) -> Vec<&'static str> {
    diagnose(e).findings.iter().map(|f| f.id).collect()
}

fn says(lines: &[Text], part: &str) -> bool {
    lines.iter().any(|t| t.tr.contains(part))
}

#[test]
fn a_healthy_machine_has_no_findings() {
    let r = diagnose(&healthy());
    assert!(r.findings.is_empty(), "{}", r.to_text(Lang::Tr));
    assert!(r.fine.len() >= 6);
}

// Case A: the backup fills the upload line.

fn clogged() -> Evidence {
    let mut e = healthy();
    backup(&mut e, 9.6 * MBIT);
    link(&mut e).tx_bps = on(12.4 * MBIT);
    e.net.flows[0].health.rtt_ms = 1634.0;
    let slow = Latency {
        min_ms: 19.0,
        ..latency(1446.0)
    };
    e.net.internet = Ok((SERVER, slow));
    e
}

#[test]
fn case_a_names_the_backup_its_timer_and_the_queue() {
    let r = diagnose(&clogged());
    let f = &r.findings[0];
    assert_eq!(
        (f.id, f.severity, f.certainty),
        ("queue", Severity::Serious, Certainty::Strong)
    );
    let who = &f.responsible.as_ref().unwrap().tr;
    for part in [
        "restic → ssh",
        "nightly-backup.service",
        "nightly-backup.timer",
    ] {
        assert!(who.contains(part), "{who}");
    }
    assert!(says(&f.evidence, "%77"), "{:?}", f.evidence);
    assert!(says(&f.evidence, "1446 ms"));
    assert!(says(&f.evidence, "Ağ geçidi 3,0 ms içinde"));
    assert!(says(&f.remedies, "systemctl stop nightly-backup.service"));
    // One cause, one finding.
    assert_eq!(r.findings.len(), 1, "{}", r.to_text(Lang::Tr));
}

#[test]
fn a_backup_with_a_speed_limit_is_only_noted() {
    let mut e = healthy();
    backup(&mut e, 4.0 * MBIT);
    link(&mut e).tx_bps = on(4.2 * MBIT);
    let r = diagnose(&e);
    assert_eq!(r.findings.len(), 1, "{}", r.to_text(Lang::Tr));
    let f = find(&r, "copying");
    assert_eq!(f.severity, Severity::Note);
    assert!(f.cause.tr.contains("nightly-backup.timer"));
}

#[test]
fn a_queue_without_own_traffic_blames_nobody_here() {
    let mut e = healthy();
    e.net.internet = Ok((
        SERVER,
        Latency {
            min_ms: 20.0,
            ..latency(400.0)
        },
    ));
    let r = diagnose(&e);
    let f = find(&r, "delay-outside");
    assert_eq!((f.certainty, &f.responsible), (Certainty::Likely, &None));
}

#[test]
fn udp_traffic_is_reported_with_candidates_not_a_culprit() {
    let mut e = clogged();
    e.net.flows.clear();
    e.units.clear();
    program(&mut e, 500, 1, "chrome");
    e.net.udp_holders = vec![Source {
        pid: Some(500),
        cgroup: None,
    }];
    e.net.not_tcp = Rates {
        rx_bps: 0.0,
        tx_bps: 12.0 * MBIT,
    };
    let r = diagnose(&e);
    let f = find(&r, "queue");
    assert_eq!(f.certainty, Certainty::Likely);
    assert!(f.candidates()[0].tr.contains("chrome"));
    let shown: String = f
        .parts(Lang::Tr, r.taken)
        .iter()
        .flat_map(|(_, lines)| lines.join("\n").chars().collect::<Vec<_>>())
        .collect();
    assert_eq!(shown.matches("chrome").count(), 1, "{shown}");
    assert!(shown.contains("hiçbiri doğrulanmadı"));
    assert!(f.places.contains(&Place::Process(500)));
    assert!(says(&f.open, "ayrıcalıksız ölçülemez"));
    assert!(
        r.consumers
            .iter()
            .any(|c| c.who.tr.contains("süreç bazında sayılmıyor"))
    );
}

#[test]
fn far_away_servers_are_not_a_queue() {
    let mut e = healthy();
    e.net.internet = Ok((SERVER, latency(260.0)));
    assert!(ids(&e).is_empty());
}

// Case B: Wi-Fi power saving delays every answer on the local network.

fn sleepy(power_save: Reading<bool>) -> Evidence {
    let mut e = healthy();
    link(&mut e).wifi.as_mut().unwrap().power_save = power_save;
    e.net.gateway = Ok(latency(95.0));
    e.net.gateway_awake = Ok(latency(4.0));
    e.net.internet = Ok((SERVER, latency(118.0)));
    e
}

#[test]
fn case_b_finds_power_saving_and_a_reversible_test() {
    let r = diagnose(&sleepy(on(true)));
    let f = &r.findings[0];
    assert_eq!((f.id, f.certainty), ("local-delay", Certainty::Strong));
    assert!(f.cause.tr.contains("güç tasarrufu"));
    assert!(says(&f.remedies, "iw dev wlan0 set power_save off"));
    assert!(says(&f.open, "ölçüm tekrarlanmalı"));
    assert_eq!(r.findings.len(), 1);
}

#[test]
fn power_saving_is_not_blamed_when_it_is_off_or_unknown() {
    for state in [on(false), Reading::Unmeasured(Why::NotReported)] {
        let r = diagnose(&sleepy(state));
        let f = find(&r, "local-delay");
        assert_eq!(f.certainty, Certainty::Unknown);
        assert!(!f.cause.tr.contains("tasarruf"));
    }
}

#[test]
fn power_saving_without_delay_is_fine() {
    let mut e = healthy();
    link(&mut e).wifi.as_mut().unwrap().power_save = on(true);
    let r = diagnose(&e);
    assert!(r.findings.is_empty());
    assert!(says(&r.fine, "ölçülebilir gecikme eklemiyor"));
}

#[test]
fn a_and_b_together_are_not_separated_under_load() {
    let mut e = clogged();
    link(&mut e).wifi.as_mut().unwrap().power_save = on(true);
    e.net.gateway = Ok(latency(90.0));
    let r = diagnose(&e);
    assert!(says(&find(&r, "queue").open, "güç tasarrufu da açık"));
    assert!(!r.findings.iter().any(|f| f.id == "local-delay"));
}

#[test]
fn weak_signal_is_named_with_its_value() {
    let mut e = healthy();
    link(&mut e).wifi.as_mut().unwrap().signal_dbm = on(-81.0);
    let r = diagnose(&e);
    assert!(says(&find(&r, "weak-signal").evidence, "-81 dBm"));
}

// Case C: 65.81 Mbit/s in the speed test, one slow source.

fn one_slow_source() -> Evidence {
    let mut e = healthy();
    program(&mut e, 900, 1, "curl");
    e.net.speed_test.down_bps = Some(65.81 * MBIT);
    link(&mut e).rx_bps = on(4.1 * MBIT);
    e.net.flows.push(Flow {
        source: Source {
            pid: Some(900),
            cgroup: None,
        },
        remote: IpAddr::V4(SERVER),
        tunnel: false,
        rx_bps: 4.0 * MBIT,
        tx_bps: 0.05 * MBIT,
        health: TcpHealth {
            rtt_ms: 25.0,
            min_rtt_ms: 23.0,
            ..TcpHealth::default()
        },
        unread_looks: (0, 16),
    });
    e
}

#[test]
fn case_c_places_the_limit_outside_and_keeps_server_and_route_open() {
    let r = diagnose(&one_slow_source());
    let f = &r.findings[0];
    assert_eq!((f.id, f.certainty), ("remote-limit", Certainty::Strong));
    assert!(says(&f.evidence, "65,81 Mbit/sn"));
    assert!(says(&f.open, "ayrılamaz"));
    assert!(f.responsible.as_ref().unwrap().tr.contains("203.0.113.7"));
    assert_eq!(r.findings.len(), 1);
}

#[test]
fn a_slow_download_is_not_remote_when_something_local_explains_it() {
    let mut full = one_slow_source();
    link(&mut full).rx_bps = on(64.0 * MBIT);
    assert!(!ids(&full).contains(&"remote-limit"));

    let mut unread = one_slow_source();
    unread.net.flows[0].unread_looks = (14, 16);
    assert_eq!(ids(&unread), ["slow-reader"]);
    // Neither clearly behind nor clearly keeping up, or never looked at.
    for looks in [(5, 16), (0, 0)] {
        unread.net.flows[0].unread_looks = looks;
        assert_eq!(
            find(&diagnose(&unread), "remote-limit").certainty,
            Certainty::Likely
        );
    }

    let mut queued = one_slow_source();
    queued.net.internet = Ok((
        SERVER,
        Latency {
            min_ms: 20.0,
            ..latency(500.0)
        },
    ));
    assert!(!ids(&queued).contains(&"remote-limit"));
}

#[test]
fn without_a_yardstick_a_download_is_not_called_slow() {
    let mut e = one_slow_source();
    e.net.speed_test = SpeedTest::default();
    assert!(ids(&e).is_empty());
    e.symptom = Symptom::SlowInternet;
    let r = diagnose(&e);
    let f = find(&r, "remote-limit");
    assert_eq!(f.certainty, Certainty::Likely);
    assert!(says(&f.open, "kapasitesi bilinmiyor"));
}

#[test]
fn a_full_line_and_a_slow_receiver_are_recognized() {
    let mut e = one_slow_source();
    e.net.flows[0].rx_bps = 60.0 * MBIT;
    link(&mut e).rx_bps = on(61.0 * MBIT);
    assert_eq!(ids(&e), ["link-full"]);
    link(&mut e).wifi = None;
    assert_eq!(ids(&e), ["link-full"], "also on a cable");

    let mut e = healthy();
    backup(&mut e, 2.0 * MBIT);
    e.net.flows[0].health.remote_window_share = 0.9;
    let r = diagnose(&e);
    assert_eq!(find(&r, "remote-receiver").certainty, Certainty::Proven);
}

// Case D: an AI service nobody uses.

fn model_server(e: &mut Evidence) -> usize {
    program(e, 300, 1, "ollama");
    let i = unit(e, "ollama.service", &[300]);
    e.units[i].unit.memory = Some(6 << 30);
    e.units[i].unit.cpu_us = Some(4_000_000);
    e.units[i].details.enabled = true;
    i
}

#[test]
fn case_d_measures_the_memory_and_only_suggests_that_it_is_unused() {
    let mut e = healthy();
    model_server(&mut e);
    let r = diagnose(&e);
    let f = &r.findings[0];
    assert_eq!((f.id, f.certainty), ("unused-service", Certainty::Likely));
    assert!(f.problem.tr.contains("yapay zekâ"));
    assert!(says(&f.evidence, "6,0 GiB"));
    assert!(says(&f.remedies, "systemctl disable ollama.service"));
}

#[test]
fn a_service_at_work_or_just_started_is_not_unused() {
    let mut working = healthy();
    let i = model_server(&mut working);
    working.units[i].cpu_pct = Some(180.0);
    assert!(ids(&working).is_empty());

    let mut talking = healthy();
    let i = model_server(&mut talking);
    talking.units[i].net_bps = 40_000.0;
    assert!(ids(&talking).is_empty());

    let mut used_before = healthy();
    let i = model_server(&mut used_before);
    used_before.units[i].unit.cpu_us = Some(900_000_000);
    assert!(ids(&used_before).is_empty());

    let mut fresh = healthy();
    let i = model_server(&mut fresh);
    fresh.units[i].details.active_since_us = Some(7_100_000_000);
    assert!(ids(&fresh).is_empty());
}

#[test]
fn graphics_memory_of_a_service_counts_too() {
    let mut e = healthy();
    let i = model_server(&mut e);
    e.units[i].unit.memory = Some(300 << 20);
    e.gpu_memory = vec![(300, "0000:03:00.0".into(), 9 << 30)];
    let r = diagnose(&e);
    assert!(says(
        &find(&r, "unused-service").evidence,
        "Ekran kartı belleği: 9,0 GiB"
    ));
}

// Case E: the mouse stopped, the system did not.

const RECORDED: &str = include_str!("../tests/kayitlar/fare-ve-wifi.txt");

fn mouse_stopped(from: f64, to: f64) -> Evidence {
    let mut e = healthy();
    e.symptom = Symptom::MouseLost;
    e.period = (from, to);
    record(&mut e, RECORDED);
    e.mice = Ok(vec![Mouse {
        name: "Example Wireless Receiver".into(),
        bus: Bus::Usb,
        port: Some("2.4".into()),
    }]);
    e
}

#[test]
fn case_e_tells_a_lost_mouse_from_a_lockup_and_claims_no_battery() {
    // Before the receiver was replaced.
    let r = diagnose(&mouse_stopped(NOW - 660.0, NOW - 60.0));
    let f = find(&r, "mouse");
    assert_eq!(f.certainty, Certainty::Likely);
    assert!(f.problem.tr.contains("sistem kilitlenmedi"));
    assert_eq!(f.responsible.as_ref().unwrap().tr, "ACME Wireless Device");
    assert!(says(&f.evidence, "hiç ayrılmadı"));
    assert!(says(&f.open, "Pil durumu bildirilmiyor"));
    let claims = [&f.problem.tr, &f.cause.tr];
    assert!(
        claims
            .iter()
            .all(|t| !t.contains("pil") && !t.contains("bozuk")),
        "{claims:?}"
    );
    assert!(!r.findings.iter().any(|f| f.id == "unclean-end"));
}

#[test]
fn case_e_replacing_the_receiver_is_not_the_cause() {
    let r = diagnose(&mouse_stopped(NOW - 660.0, NOW));
    let f = find(&r, "mouse");
    assert_eq!(f.certainty, Certainty::Likely);
    assert!(says(&f.evidence, "Wireless Receiver"));
    assert!(says(&f.open, "elle değiştirme gibi"));
}

#[test]
fn a_receiver_that_leaves_and_returns_is_proven() {
    let mut e = mouse_stopped(NOW - 660.0, NOW);
    for x in e.events.as_mut().unwrap() {
        x.text = x.text.replace("Wireless Receiver", "Wireless Device");
    }
    let r = diagnose(&e);
    let f = find(&r, "mouse");
    assert_eq!(f.certainty, Certainty::Proven);
    assert!(f.problem.tr.contains("USB'den ayrıldı"));
}

#[test]
fn errors_of_another_port_are_not_held_against_the_mouse() {
    // With enumeration errors at port 5-2.2.
    let r = diagnose(&mouse_stopped(1_768_470_940.0, 1_768_472_520.0));
    let f = find(&r, "mouse");
    assert!(says(&f.open, "fareyle ilgili olduğunu gösteren kanıt yok"));
    assert_eq!(find(&r, "usb").certainty, Certainty::Unknown);
}

#[test]
fn a_real_lockup_is_not_blamed_on_the_mouse() {
    let mut e = mouse_stopped(NOW - 660.0, NOW - 60.0);
    let extra = format!(
        "{} pc kernel: watchdog: BUG: soft lockup - CPU#3 stuck for 26s! [x:1]\n",
        NOW - 300.0
    );
    record(&mut e, &(RECORDED.to_string() + &extra));
    let r = diagnose(&e);
    let f = find(&r, "mouse");
    assert!(f.problem.tr.contains("Fare değil"));
    assert_eq!(f.responsible, None);
}

#[test]
fn no_records_means_no_verdict() {
    let mut e = mouse_stopped(NOW - 660.0, NOW - 60.0);
    e.activity = Ok(Activity::default());
    let r = diagnose(&e);
    assert_eq!(find(&r, "mouse").certainty, Certainty::Unknown);
    e.events = Err(Why::PermissionDenied);
    let r = diagnose(&e);
    assert_eq!(find(&r, "mouse").certainty, Certainty::Unknown);
    assert!(says(&r.unmeasured, "Çekirdek günlüğü"));
}

#[test]
fn a_freeze_that_left_no_trace_is_not_confirmed() {
    let mut e = healthy();
    e.symptom = Symptom::Freeze;
    let r = diagnose(&e);
    let f = find(&r, "freeze");
    assert_eq!(f.certainty, Certainty::Likely);
    assert!(says(&f.open, "Masaüstünün tek başına donması"));
}

#[test]
fn a_start_without_shutdown_is_reported_without_a_cause() {
    let mut e = healthy();
    let cut = "10.0 pc kernel: Linux version 7\n500.0 pc kernel: Linux version 7\n";
    record(&mut e, cut);
    let r = diagnose(&e);
    assert_eq!(find(&r, "unclean-end").certainty, Certainty::Unknown);
    let orderly = "10.0 pc kernel: Linux version 7\n400.0 pc systemd-shutdown[1]: Syncing.\n500.0 pc kernel: Linux version 7\n";
    record(&mut e, orderly);
    assert!(ids(&e).is_empty());
}

#[test]
fn recorded_wifi_drops_name_the_access_point_not_the_reason_behind() {
    let mut e = healthy();
    record(&mut e, RECORDED);
    let r = diagnose(&e);
    let f = find(&r, "wifi-drops");
    assert_eq!(f.certainty, Certainty::Proven);
    assert!(says(&f.evidence, "neden kodu 2"));
    assert!(says(&f.open, "altındaki nedeni"));
}

// Everything else that slows a machine down.

#[test]
fn full_processor_and_single_core_are_different_problems() {
    let mut e = healthy();
    program(&mut e, 40, 1, "cc1plus");
    e.programs.get_mut(&40).unwrap().cpu_pct = 1500.0;
    e.cpu.cores = vec![98.0; 16];
    e.pressure = Ok(Stalls {
        cpu: Share {
            some: 0.6,
            full: 0.0,
        },
        ..Stalls::default()
    });
    let r = diagnose(&e);
    assert_eq!(find(&r, "cpu-full").severity, Severity::Serious);

    let mut e = healthy();
    program(&mut e, 41, 1, "encoder");
    let p = e.programs.get_mut(&41).unwrap();
    (p.cpu_pct, p.thread_pct) = (100.0, Some(99.0));
    e.cpu.cores[0] = 100.0;
    assert_eq!(ids(&e), ["single-core"]);

    // Two busy threads sum up to the same load without a limit.
    e.programs.get_mut(&41).unwrap().thread_pct = Some(50.0);
    assert!(ids(&e).is_empty());
}

#[test]
fn work_held_back_by_its_own_limit_does_not_fill_the_processor() {
    let mut e = healthy();
    e.pressure = Ok(Stalls {
        cpu: Share {
            some: 0.53,
            full: 0.0,
        },
        ..Stalls::default()
    });
    e.cpu.cores = vec![3.0; 16];
    let r = diagnose(&e);
    assert!(r.findings.iter().all(|f| f.id != "cpu-full"));
    let said = |f: &Text| f.get(Lang::En).contains("although cores were free");
    assert!(r.fine.iter().any(said));
    e.cpu.cores = vec![80.0; 16];
    let r = diagnose(&e);
    assert_eq!(find(&r, "cpu-full").severity, Severity::Serious);
}

#[test]
fn memory_shortage_needs_waiting_or_an_empty_reserve() {
    let mut e = healthy();
    // Swap in use alone is normal.
    let m = e.memory.as_mut().unwrap();
    (m.now.swap_total, m.now.swap_free) = (8 << 30, 1 << 30);
    assert!(ids(&e).is_empty());
    e.memory.as_mut().unwrap().swap_in_bps = 40e6;
    e.pressure = Ok(Stalls {
        memory: Share {
            some: 0.35,
            full: 0.2,
        },
        ..Stalls::default()
    });
    let r = diagnose(&e);
    let f = find(&r, "memory");
    assert_eq!(
        (f.severity, f.certainty),
        (Severity::Serious, Certainty::Proven)
    );
}

#[test]
fn memory_kills_tell_a_limit_from_an_empty_machine() {
    let mut e = healthy();
    record(
        &mut e,
        "1.0 pc kernel: Memory cgroup out of memory: Killed process 7 (php) total-vm:1kB\n",
    );
    let r = diagnose(&e);
    let f = find(&r, "oom-limit");
    assert_eq!(f.responsible.as_ref().unwrap().tr, "php (PID 7)");
    record(
        &mut e,
        "1.0 pc kernel: Out of memory: Killed process 9 (blender) total-vm:1kB\n",
    );
    assert_eq!(ids(&e), ["oom"]);
}

#[test]
fn disk_waiting_names_the_process_that_causes_it() {
    let mut e = healthy();
    program(&mut e, 60, 1, "updatedb");
    e.programs.get_mut(&60).unwrap().disk_bps = Some(180e6);
    e.pressure = Ok(Stalls {
        io: Share {
            some: 0.6,
            full: 0.4,
        },
        ..Stalls::default()
    });
    let r = diagnose(&e);
    let f = find(&r, "disk-wait");
    assert_eq!(f.certainty, Certainty::Strong);
    assert!(f.responsible.as_ref().unwrap().tr.contains("updatedb"));
    // Nobody to be seen: say so.
    e.programs.clear();
    let r = diagnose(&e);
    assert_eq!(find(&r, "disk-wait").certainty, Certainty::Unknown);
}

#[test]
fn graphics_card_heat_and_memory() {
    let mut e = healthy();
    program(&mut e, 80, 1, "python3");
    e.gpus = vec![GpuInfo {
        name: "Test GPU".into(),
        util_pct: on(40.0),
        mem_used: on(15_500 << 20),
        mem_total: on(16_000 << 20),
        temp_c: on(108.0),
        thermal_limit: on(true),
        address: "0000:03:00.0".into(),
        ..GpuInfo::default()
    }];
    e.gpu_memory = vec![(80, "0000:03:00.0".into(), 15_000 << 20)];
    let r = diagnose(&e);
    assert_eq!(find(&r, "gpu-hot").certainty, Certainty::Proven);
    assert!(
        find(&r, "vram")
            .responsible
            .as_ref()
            .unwrap()
            .tr
            .contains("python3")
    );
}

#[test]
fn left_behind_needs_proof_that_no_window_is_possible() {
    let mut e = healthy();
    program(&mut e, 90, 1, "helper");
    let i = unit(&mut e, "app-gnome-editor-88.scope", &[90]);
    e.units[i].unit.memory = Some(900 << 20);
    for state in [None, Some(true)] {
        e.units[i].on_display = state;
        assert!(ids(&e).is_empty());
    }
    e.units[i].on_display = Some(false);
    assert_eq!(ids(&e), ["left-behind"]);

    // In a sandbox the starter and the display connection may be out of sight.
    e.units[i].unit.hidden = true;
    let r = diagnose(&e);
    assert!(r.findings.is_empty() && r.leftovers.is_empty());
    assert_eq!(r.unmeasured.len(), 1);
    e.units[i].unit.hidden = false;

    // Small ones are listed without being called a problem.
    e.units[i].unit.memory = Some(20 << 20);
    let r = diagnose(&e);
    assert!(r.findings.is_empty());
    assert_eq!(r.leftovers.len(), 1);

    // A name in systemd without a process is nothing that runs.
    e.units[i].unit.pids.clear();
    assert!(diagnose(&e).leftovers.is_empty());
}

#[test]
fn hardware_records_never_name_a_broken_part() {
    let mut e = healthy();
    record(
        &mut e,
        "1.0 pc kernel: mce: [Hardware Error]: Machine check events logged\n\
         2.0 pc kernel: nvme0n1: I/O error, dev nvme0n1, sector 5 op 0x0\n",
    );
    let r = diagnose(&e);
    assert!(!r.findings.is_empty());
    for f in &r.findings {
        assert_eq!(
            (f.certainty, &f.responsible),
            (Certainty::Unknown, &None),
            "{:?}",
            f.problem
        );
    }
}

#[test]
fn name_server_problems_are_kept_apart_from_a_slow_line() {
    let mut e = healthy();
    e.net.dns[0].1 = Ok(name_server(0, 0.0));
    let r = diagnose(&e);
    assert_eq!(find(&r, "dns").severity, Severity::Serious);

    e.net.dns[0].1 = Ok(name_server(3, 400.0));
    assert_eq!(ids(&e), ["dns"]);

    let mut slow_line = clogged();
    slow_line.net.dns[0].1 = Ok(name_server(3, 1500.0));
    assert_eq!(ids(&slow_line), ["queue"]);
}

#[test]
fn tunnels_and_relays_are_stated_as_facts() {
    let mut e = healthy();
    e.net.tailscale = Some(Tailscale {
        names: vec![],
        active: vec![
            TailscalePeer {
                name: "nas".into(),
                relay: Some("fra".into()),
            },
            TailscalePeer {
                name: "phone".into(),
                relay: None,
            },
        ],
        exit_node: None,
    });
    assert_eq!(ids(&e), ["relay"]);
    e.net.tailscale.as_mut().unwrap().exit_node = Some("nas".into());
    assert_eq!(ids(&e), ["tunnel", "relay"]);
}

#[test]
fn no_route_is_reported_once() {
    let mut e = healthy();
    e.net.route = Err(Why::NoTarget);
    e.net.link = None;
    e.net.internet = Err(Why::NoTarget);
    e.net.gateway = Err(Why::NoTarget);
    e.net.dns.clear();
    assert_eq!(ids(&e), ["no-route"]);
}

#[test]
fn a_route_that_could_not_be_read_is_not_a_missing_one() {
    let mut e = healthy();
    e.net.route = Err(Why::PermissionDenied);
    e.net.link = None;
    assert!(!ids(&e).contains(&"no-route"));
    assert!(!diagnose(&e).unmeasured.is_empty());
    // A machine with IPv6 only has a link but no IPv4 router to ask.
    let mut e = healthy();
    e.net.route = Ok(Route {
        interface: e.net.route.unwrap().interface,
        ..Route::default()
    });
    e.net.gateway = Err(Why::NoTarget);
    e.net.internet = Err(Why::NoTarget);
    assert!(!ids(&e).contains(&"no-route"));
}

#[test]
fn what_could_not_be_measured_is_listed_with_the_reason() {
    let mut e = healthy();
    e.net.internet = Err(Why::TimedOut);
    e.net.gateway = Err(Why::TimedOut);
    e.pressure = Err(Why::NotReported);
    e.events = Err(Why::PermissionDenied);
    let r = diagnose(&e);
    assert!(r.findings.is_empty(), "{}", r.to_text(Lang::Tr));
    assert!(r.unmeasured.len() >= 4, "{:?}", r.unmeasured);
}

#[test]
fn every_finding_has_all_parts_in_both_languages() {
    let mut loud = clogged();
    model_server(&mut loud);
    record(&mut loud, RECORDED);
    for e in [
        loud,
        sleepy(on(true)),
        one_slow_source(),
        mouse_stopped(NOW - 660.0, NOW),
    ] {
        for f in diagnose(&e).findings {
            for l in [Lang::Tr, Lang::En] {
                let names: Vec<_> = f
                    .parts(l, Taken::default())
                    .into_iter()
                    .map(|(n, _)| n)
                    .collect();
                assert!(names.len() >= 6, "{} {names:?}", f.id);
            }
            assert_ne!(f.problem.tr, f.problem.en);
            assert!(!f.evidence.is_empty() && !f.remedies.is_empty(), "{}", f.id);
        }
    }
}

#[test]
fn an_unreadable_line_counter_is_never_called_no_load() {
    let mut e = healthy();
    backup(&mut e, 9.6 * MBIT);
    e.net.internet = Ok((SERVER, latency(1446.0)));
    link(&mut e).rx_bps = Reading::Unmeasured(Why::NotReported);
    link(&mut e).tx_bps = Reading::Unmeasured(Why::NotReported);
    let r = diagnose(&e);
    let f = r.findings.iter().find(|f| f.id == "delay-outside").unwrap();
    assert_eq!(f.certainty, Certainty::Unknown);
    let text = r.to_text(Lang::Tr);
    assert!(
        !text.contains("trafiği az") && !text.contains("doldurmuyor"),
        "{text}"
    );
    assert!(text.contains("Hattın toplam trafiği:"), "{text}");
}

#[test]
fn packets_a_full_queue_drops_are_not_a_second_problem() {
    let mut e = clogged();
    let (server, l) = e.net.internet.unwrap();
    e.net.internet = Ok((
        server,
        Latency {
            received: l.sent - 4,
            ..l
        },
    ));
    let r = diagnose(&e);
    assert!(says(
        &find(&r, "queue").evidence,
        "16 internet denemesinden 4"
    ));
    assert!(r.findings.iter().all(|f| f.id != "loss"));
}

#[test]
fn a_best_value_from_inside_the_queue_does_not_hide_it() {
    let mut e = clogged();
    e.net.flows[0].health.min_rtt_ms = 1200.0;
    e.net.internet = Ok((
        SERVER,
        Latency {
            min_ms: 1200.0,
            ..latency(1446.0)
        },
    ));
    assert!(ids(&e).contains(&"queue"));
}

fn squeezed() -> Evidence {
    let mut e = healthy();
    program(&mut e, 95, 1, "converter");
    let i = unit(&mut e, "convert.service", &[95]);
    e.units[i].unit.limit = Some(300 << 20);
    e.units[i].unit.charged = Some(299 << 20);
    e.units[i].limit_hits = 800;
    if let Ok(m) = &mut e.memory {
        m.swap_in_bps = 60e6;
    }
    e
}

#[test]
fn a_program_at_its_own_limit_is_not_a_full_machine() {
    let r = diagnose(&squeezed());
    let f = find(&r, "memory-limit");
    assert_eq!(f.certainty, Certainty::Proven);
    assert!(
        f.responsible
            .as_ref()
            .unwrap()
            .tr
            .contains("convert.service")
    );
    assert!(r.findings.iter().all(|f| f.id != "memory"));
}

#[test]
fn a_limit_that_did_not_bite_is_not_blamed() {
    for (hits, charged) in [(0, 299 << 20), (800, 100 << 20)] {
        let mut e = squeezed();
        e.units[0].limit_hits = hits;
        e.units[0].unit.charged = Some(charged);
        let r = diagnose(&e);
        let f = find(&r, "memory");
        assert_eq!(f.certainty, Certainty::Likely);
        assert!(!f.problem.tr.contains("yetmiyor"), "{}", f.problem.tr);
    }
}

#[test]
fn a_full_machine_is_still_called_full() {
    let mut e = squeezed();
    if let Ok(m) = &mut e.memory {
        m.now.available = 2 << 30;
    }
    assert!(
        find(&diagnose(&e), "memory")
            .problem
            .tr
            .contains("yetmiyor")
    );
}

#[test]
fn old_memory_kills_are_dated_and_only_noted() {
    let mut e = healthy();
    let line = |at: f64| {
        Ok(journal::parse(&format!(
            "{at:.1} pc kernel: Memory cgroup out of memory: Killed process 7 (php) x\n"
        )))
    };
    e.events = line(NOW - 60.0);
    assert_eq!(find(&diagnose(&e), "oom-limit").severity, Severity::Warning);
    e.events = line(NOW - 18.0 * 3600.0);
    let r = diagnose(&e);
    let f = find(&r, "oom-limit");
    assert_eq!(f.severity, Severity::Note);
    assert!(says(&f.evidence, "18 sa"), "{:?}", f.evidence);
}

#[test]
fn work_split_over_many_processes_is_charged_to_their_unit() {
    let mut e = healthy();
    e.cpu.cores = vec![100.0; 16];
    let pids: Vec<u32> = (200..216).collect();
    for pid in &pids {
        program(&mut e, *pid, 1, "cc1");
        e.programs.get_mut(pid).unwrap().cpu_pct = 98.0;
    }
    unit(&mut e, "build.service", &pids);
    let r = diagnose(&e);
    let f = find(&r, "cpu-full");
    assert!(f.responsible.as_ref().unwrap().tr.contains("build.service"));
    assert_eq!(
        f.places,
        [
            Place::Unit {
                name: "build.service".into(),
                user: false
            },
            Place::Cpu
        ]
    );
}

#[test]
fn disk_traffic_without_an_owner_lowers_the_certainty() {
    let mut e = healthy();
    program(&mut e, 60, 1, "db");
    e.programs.get_mut(&60).unwrap().disk_bps = Some(4.7e6);
    e.pressure = Ok(Stalls {
        io: Share {
            some: 0.3,
            full: 0.2,
        },
        ..Stalls::default()
    });
    e.disks = vec![DiskInfo {
        name: "/dev/nvme0n1".into(),
        write_bps: on(24e6),
        ..DiskInfo::default()
    }];
    let r = diagnose(&e);
    let f = find(&r, "disk-wait");
    assert_eq!(f.certainty, Certainty::Likely);
    assert_eq!(
        f.places,
        [Place::Process(60), Place::Disk("/dev/nvme0n1".into())]
    );
}

#[test]
fn one_slow_connection_is_no_queue_when_the_probe_is_fast() {
    let mut e = healthy();
    backup(&mut e, 8.0 * MBIT);
    link(&mut e).tx_bps = on(8.4 * MBIT);
    e.net.flows[0].health.rtt_ms = 1297.0;
    assert!(!ids(&e).contains(&"queue"));
    // Without a probe the connection's own delay is all there is.
    e.net.internet = Err(Why::NotAsked);
    let r = diagnose(&e);
    assert_eq!(find(&r, "queue").certainty, Certainty::Likely);
}

#[test]
fn an_open_quic_conversation_makes_a_better_candidate() {
    let mut e = healthy();
    program(&mut e, 50, 1, "avahi");
    program(&mut e, 51, 1, "browser");
    let of = |pid| Source {
        pid: Some(pid),
        cgroup: None,
    };
    e.net.udp_holders = vec![of(50), of(51)];
    e.net.quic = vec![of(51)];
    let who = &super::network::udp_candidates(&e)[0].tr;
    assert!(who.starts_with("browser (PID 51) (açık QUIC"), "{who}");
}

#[test]
fn swapping_keeps_a_busy_reader_from_being_blamed_for_all_the_waiting() {
    let mut e = healthy();
    program(&mut e, 60, 1, "reader");
    e.programs.get_mut(&60).unwrap().disk_bps = Some(339e6);
    e.pressure = Ok(Stalls {
        io: Share {
            some: 0.35,
            full: 0.3,
        },
        ..Stalls::default()
    });
    e.disks = vec![DiskInfo {
        name: "/dev/nvme0n1".into(),
        read_bps: on(350e6),
        ..DiskInfo::default()
    }];
    assert_eq!(
        find(&diagnose(&e), "disk-wait").certainty,
        Certainty::Strong
    );
    let quiet = find(&diagnose(&e), "disk-wait").open.len();
    e.memory.as_mut().unwrap().swap_in_bps = 55e6;
    let r = diagnose(&e);
    let f = find(&r, "disk-wait");
    assert_eq!((f.certainty, f.open.len()), (Certainty::Likely, quiet + 1));
}

#[test]
fn what_happens_now_comes_before_what_the_log_remembers() {
    let mut e = mouse_stopped(1_768_470_940.0, 1_768_472_520.0);
    program(&mut e, 41, 1, "encoder");
    let p = e.programs.get_mut(&41).unwrap();
    (p.cpu_pct, p.thread_pct) = (100.0, Some(99.0));
    e.cpu.cores[0] = 100.0;
    let r = diagnose(&e);
    let at = |id: &str| r.findings.iter().position(|f| f.id == id).unwrap();
    assert_eq!(find(&r, "usb").severity, find(&r, "single-core").severity);
    assert!(at("single-core") < at("usb"));
}

#[test]
fn a_full_link_is_a_limit_and_no_problem() {
    let mut e = one_slow_source();
    e.net.flows[0].rx_bps = 60.0 * MBIT;
    link(&mut e).rx_bps = on(61.0 * MBIT);
    let r = diagnose(&e);
    assert_eq!(find(&r, "link-full").standing(), Standing::AtLimit);
    let s = r.summary();
    assert_eq!((s.serious, s.warnings, s.at_limit), (0, 0, 1));
    // Without a probe nothing may be said about latency.
    e.net.internet = Err(Why::NotAsked);
    let r = diagnose(&e);
    assert!(says(&find(&r, "link-full").open, "gecikme ölçülmedi"));
}

#[test]
fn a_busy_processor_nobody_waits_for_is_no_problem() {
    let mut e = healthy();
    e.cpu.cores = vec![98.0; 16];
    let r = diagnose(&e);
    assert_eq!(find(&r, "cpu-full").standing(), Standing::AtLimit);
    e.pressure = Err(Why::NotReported);
    let r = diagnose(&e);
    assert_eq!(find(&r, "cpu-full").standing(), Standing::Problem);
}

#[test]
fn records_of_the_past_are_counted_apart() {
    let r = diagnose(&mouse_stopped(1_768_470_940.0, 1_768_472_520.0));
    let s = r.summary();
    assert!(s.past > 0);
    assert_eq!((s.serious, s.warnings, s.at_limit), (0, 0, 0));
    let usb = find(&r, "usb");
    assert!(usb.places.contains(&Place::Usb));
    let time = usb.parts(Lang::Tr, r.taken);
    assert!(time.last().unwrap().1[0].starts_with("Geçmiş olay"));
}

#[test]
fn every_present_finding_says_when_and_over_how_long() {
    let r = diagnose(&clogged());
    let time = &r.findings[0].parts(Lang::Tr, r.taken);
    let (name, lines) = time.last().unwrap();
    assert_eq!(*name, "Zaman");
    assert!(lines[0].contains("8 saniyenin ortalaması"), "{lines:?}");
}

fn hot(celsius: f32, load: f32) -> Evidence {
    let mut e = healthy();
    e.cpu.cores = vec![load; 16];
    e.cpu.temp_c = on(celsius);
    e.cpu.peak_c = Some(celsius + 1.0);
    e.cpu.limit = Some(Limit {
        celsius: 95.0,
        reported: false,
    });
    e.cpu.fastest_mhz = Some(5150.0);
    e.cpu.base_mhz = Some(4700);
    e
}

#[test]
fn a_processor_near_its_limit_is_reported_beside_the_load() {
    let e = hot(94.0, 98.0);
    let r = diagnose(&e);
    find(&r, "cpu-full");
    let f = find(&r, "cpu-hot");
    assert_eq!(f.severity, Severity::Warning);
    assert_eq!(f.certainty, Certainty::Strong);
    // No counter: throttling is neither claimed nor ruled out.
    assert!(says(&f.open, "doğrulanamaz"), "{:?}", f.open);
    assert!(f.impact.tr.contains("Ölçülen bir yavaşlama yok"));
    assert!(says(&f.evidence, "95 °C") && says(&f.evidence, "5,15 GHz"));
}

#[test]
fn warm_is_not_hot() {
    assert!(!ids(&hot(82.0, 98.0)).contains(&"cpu-hot"));
    // The same temperature is close to the limit of another model.
    let mut e = hot(86.0, 98.0);
    assert!(!ids(&e).contains(&"cpu-hot"));
    e.cpu.limit = Some(Limit {
        celsius: 89.0,
        reported: false,
    });
    assert!(ids(&e).contains(&"cpu-hot"));
}

#[test]
fn an_unknown_limit_lowers_the_certainty() {
    let mut e = hot(92.0, 98.0);
    e.cpu.limit = None;
    let r = diagnose(&e);
    let f = find(&r, "cpu-hot");
    assert_eq!(f.certainty, Certainty::Likely);
    assert!(says(&f.open, "sınırı bilinmiyor"), "{:?}", f.open);
}

#[test]
fn only_the_counter_proves_throttling() {
    let mut e = hot(97.0, 98.0);
    e.cpu.throttled = on(0);
    let r = diagnose(&e);
    let f = find(&r, "cpu-hot");
    assert!(says(&f.evidence, "yavaşlatma saymadı") && f.open.is_empty());

    e.cpu.throttled = on(12);
    let r = diagnose(&e);
    let f = find(&r, "cpu-throttled");
    assert_eq!(f.certainty, Certainty::Proven);
    assert!(!ids(&e).contains(&"cpu-hot"));

    // A clock below the base may have two reasons and stays a suspicion.
    let mut e = hot(94.5, 98.0);
    e.cpu.fastest_mhz = Some(3900.0);
    let r = diagnose(&e);
    let f = find(&r, "cpu-hot");
    assert!(says(&f.open, "güç sınırı"), "{:?}", f.open);
    assert_ne!(f.certainty, Certainty::Proven);
}

#[test]
fn a_processor_without_a_sensor_is_not_called_cool() {
    let mut e = hot(94.0, 98.0);
    e.cpu.temp_c = Reading::Unmeasured(Why::NotReported);
    let r = diagnose(&e);
    assert!(!r.findings.iter().any(|f| f.id == "cpu-hot"));
    assert!(says(&r.unmeasured, "İşlemci sıcaklığı"));
}

#[test]
fn a_build_is_charged_with_its_ended_compilers_and_names_who_started_it() {
    let mut e = healthy();
    e.cpu.cores = vec![98.0; 16];
    program(&mut e, 10, 1, "assistant");
    program(&mut e, 11, 10, "bash");
    program(&mut e, 12, 11, "cargo");
    for pid in 13..16 {
        program(&mut e, pid, 12, "rustc");
        e.programs.get_mut(&pid).unwrap().cpu_pct = 190.0;
    }
    unit(&mut e, "app-org.example.Assistant-7.scope", &[10, 11]);
    let i = unit(&mut e, "build-1.scope", &[12, 13, 14, 15]);
    // The kernel's own sum, with the compilers that ended meanwhile.
    e.units[i].cpu_pct = Some(1500.0);
    let r = diagnose(&e);
    let f = find(&r, "cpu-full");
    let who = &f.responsible.as_ref().unwrap().tr;
    assert!(who.contains("build-1.scope"), "{who}");
    assert!(who.contains("başlatan: assistant"), "{who}");
    assert!(says(&f.evidence, "15,0 çekirdeklik"), "{:?}", f.evidence);
    assert!(says(&f.evidence, "rustc, 3 süreç, 5,7 çekirdek"));
}

const CRASH: &str = include_str!("../../ksd-olcum/src/faults/case.txt");

fn crashed() -> Evidence {
    let mut e = healthy();
    // The first of the two crashes and the start after it.
    let (first, _) = CRASH.split_once("# \"three\"").unwrap();
    e.faults = Ok(faults::find_on(
        &faults::from_case(first),
        &faults::Host::none(),
    ));
    e
}

#[test]
fn a_switch_that_never_woke_and_lost_fences_are_not_called_fine() {
    let r = diagnose(&crashed());
    let about = |s: &str| {
        (r.findings.iter())
            .find(|f| f.problem.en.contains(s))
            .unwrap_or_else(|| panic!("{s}: {}", r.to_text(Lang::En)))
    };
    let p = about("did not come back from sleep: 0000:0f:00.0");
    assert_eq!(p.severity, Severity::Serious);
    assert!(says(&p.evidence, "Başarısız kurtarma"));
    assert_eq!(p.certainty, Certainty::Unknown);
    let g = about("(fence): 0000:73:00.0");
    assert!(says(&g.evidence, "3 kez"));
    assert!(says(&g.open, "neden-sonuç"));
    let end = find(&r, "unclean-end");
    assert!(says(
        &end.evidence,
        "Bitişten önceki 15 dakikada: PCIe aygıtı"
    ));
    assert!(!r.fine.iter().any(|t| t.en.contains("kernel log")));
    // The card in the slot is not accused.
    assert!(!r.to_text(Lang::En).contains("0000:03:00.0"));
}

#[test]
fn small_warnings_of_every_start_are_no_findings_but_are_mentioned() {
    let mut e = healthy();
    record(
        &mut e,
        "1.0 pc kernel: Linux version 7\n\
         2.0 pc kernel: amdgpu 0000:73:00.0: [drm] REG_WAIT timeout 1us * 100000 tries - optc31_disable_crtc line:145\n",
    );
    let r = diagnose(&e);
    assert!(r.findings.is_empty(), "{}", r.to_text(Lang::En));
    assert!(says(&r.fine, "1 küçük uyarı"));
}

#[test]
fn unknown_errors_and_an_unreadable_log_are_not_called_fine() {
    let mut e = healthy();
    let log = faults::from_case("a 3 1 kernel: strange_driver 0000:09:00.0: something broke\n");
    e.faults = Ok(faults::find_on(&log, &faults::Host::none()));
    let r = diagnose(&e);
    assert!(says(&r.unmeasured, "1 hata kaydını"));

    e.faults = Err(Why::PermissionDenied);
    let r = diagnose(&e);
    assert!(says(&r.unmeasured, "Donanım ve sürücü olayları"));
    assert!(!r.fine.iter().any(|t| t.en.contains("kernel log")));
}

#[path = "gpu_tests.rs"]
mod gpu_tests;

/// A short view shows only the first line of the evidence.
#[test]
fn the_first_line_about_past_records_names_the_latest() {
    let fs = "EXT4-fs error (device sda1): ext4_lookup:1: inode #@: comm x: bad entry";
    let disk = "I/O error, dev sdb, sector @ op 0x0:(READ)";
    let hot = "CPU@: Core temperature above threshold, cpu clock throttled";
    let usb = "usb 5-2: device descriptor read/64, error -@";
    let (two_tr, two_en) = ("2 kayıt; en sonuncusu: ", "2 records; the latest: ");
    let (five_tr, five_en) = ("5 kayıt; en sonuncusu: ", "5 records; the latest: ");
    let port_tr = "5-2 yuvasında 3 hata kaydı; en sonuncusu: ";
    let port_en = "3 error records at port 5-2; the latest: ";
    for (line, id, n, tr, en, lines) in [
        (fs, "kernel-record", 1, "1 kayıt: ", "1 record: ", 1),
        (fs, "kernel-record", 5, five_tr, five_en, 3),
        (disk, "kernel-record", 2, two_tr, two_en, 2),
        (hot, "kernel-record", 2, two_tr, two_en, 2),
        (usb, "usb", 3, port_tr, port_en, 2),
    ] {
        let nth = |i: u32| line.replace('@', &i.to_string());
        let log = (1..=n).map(|i| format!("{i}.0 pc kernel: {}\n", nth(i)));
        let mut e = healthy();
        record(&mut e, &log.collect::<String>());
        let r = diagnose(&e);
        let evidence = &find(&r, id).evidence;
        let newest = nth(n);
        let newest = newest.trim_start_matches("usb 5-2: ");
        assert_eq!(evidence.len(), lines, "{tr}");
        for (said, head) in [(&evidence[0].tr, tr), (&evidence[0].en, en)] {
            assert!(said.starts_with(head) && said.ends_with(newest), "{said}");
        }
    }
}
