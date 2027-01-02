//! An invented computer for the tests. Nothing in it exists.

use std::sync::Arc;

use ksd_cozum::seal::{Origin, Secrets};
use ksd_olcum::cpu_info::CpuState;
use ksd_olcum::disks::{Bus, DiskInfo, Hardware, Partition};
use ksd_olcum::faults::{self, Faults};
use ksd_olcum::links::{Counters, Kind as LinkKind, Link};
use ksd_olcum::network::NetworkSample;
use ksd_olcum::processes::ProcInfo;
use ksd_olcum::reading::{Reading, Why};
use ksd_olcum::services::{ServiceInfo, ServiceScope};
use ksd_olcum::setup::Key;
use ksd_olcum::startup::StartupEntry;
use ksd_olcum::system::SystemSummary;
use ksd_olcum::units;
use ksd_teshis::crash;
use ksd_teshis::evidence::UnitUse;
use ksd_teshis::finding::{Finding, Place, Taken, Who};
use ksd_teshis::incidents::{Area, Incident, State};
use ksd_teshis::remedy::Remedy;
use ksd_teshis::setup::{Notes, Told};
use ksd_teshis::text::{Lang, Text};
use ksd_teshis::{Certainty, Report, Severity};

use crate::build::{Choice, build};
use crate::doc::{Doc, Kind, Method, Stat, Unit};
use crate::gather::{Answers, Raw};
use crate::meter::Series;
use crate::privacy::Identity;
use crate::targets::Handles;
use crate::write::{Format, write};

pub const NOW: f64 = 1_800_000_000.0;

pub fn both(s: &str) -> Text {
    Text::name(s)
}

pub fn process(pid: u32, parent: u32, name: &str, cpu: f32, cmd: &str) -> ProcInfo {
    ProcInfo {
        pid,
        start_ticks: u64::from(pid),
        parent: Some(parent).filter(|p| *p > 0),
        name: name.into(),
        exe: String::new(),
        cmd: cmd.into(),
        user: "alice".into(),
        cpu_pct: Reading::new(cpu, "test"),
        mem_bytes: 50 << 20,
        virt_bytes: 0,
        disk_read_bps: Reading::new(0.0, "test"),
        disk_write_bps: Reading::new(2e6, "test"),
        net_rx_bps: Reading::Unmeasured(Why::PermissionDenied),
        net_tx_bps: Reading::Unmeasured(Why::PermissionDenied),
        net_partial: false,
        status: "Running".into(),
        threads: 1,
        start_time: NOW as u64 - 100,
        app_id: None,
    }
}

pub fn finding(id: &'static str, severity: Severity, certainty: Certainty) -> Finding {
    Finding {
        id,
        severity,
        problem: both("Disk sda is slow"),
        responsible: Some(Who::from(both("backup (PID 20)"))),
        cause: both("backup writes to /home/me/Private Notes/copy.img"),
        certainty,
        evidence: vec![both("Requests took 80 ms")],
        impact: both("Programs wait"),
        open: vec![both("The log of the drive was not read")],
        remedies: vec![both("Let the copy finish")],
        places: vec![Place::Disk("sda".into()), Place::Process(20)],
    }
}

pub fn incident(problem: &str, subject: &str, state: State, last: f64) -> Incident {
    Incident {
        area: Area::Service,
        state,
        weight: 1,
        minor: false,
        problem: both(problem),
        subject: subject.into(),
        sign: String::new(),
        origin: None,
        meaning: both("systemd counts it as failed"),
        codes: vec![("1".into(), both("general error"))],
        basis: both("Happened twice"),
        first: Some(last - 600.0),
        last: Some(last),
        times: 2,
        records: 4,
        lines: 5,
        hidden: false,
        proven: vec![both("The program wrote that a check failed")],
        likely: vec![both("The card could not be opened before")],
        causes: vec![both("A wrong setting")],
        remedies: vec![Remedy::free(both("Read its own records"))],
        harm: vec![],
        gravity: vec![both("A service could not do its work")],
        cards: vec![],
        said: None,
        open: vec![],
        chain: vec![],
        unrecovered: false,
        together: vec![],
        places: vec![],
        faults: vec![],
        raw: vec![
            (
                last,
                "example[7]: =cmd|'/c calc'!A1 for alice from 10.0.0.3".into(),
            ),
            (
                last - 600.0,
                "wpa: associated SSID 'Alice Home 5G' password=hunter2 | # x".into(),
            ),
        ],
    }
}

pub fn identity() -> Identity {
    Identity {
        users: vec!["alice".into()],
        full_names: vec!["Alice Testperson".into()],
        homes: vec!["/home/me".into()],
        hosts: vec!["atlas-box".into()],
        wifi: vec!["Alice Home 5G".into()],
        serials: vec!["SN12345XYZ".into()],
        peers: vec!["bobs-phone".into()],
    }
}

fn series(key: &str, unit: Unit, values: &[f64]) -> Series {
    Series {
        key: key.into(),
        unit,
        stat: Stat::of(values.iter().copied()).ok_or(Why::NotReported),
    }
}

fn handles() -> Handles {
    let secrets = Secrets {
        computer: "invented".into(),
        boot: "first".into(),
    };
    Handles {
        origin: Some(Origin::new(&secrets, [7; 16], NOW as u64)),
        secrets,
        applications: vec![StartupEntry {
            path: "/home/me/.config/autostart/alice-notes.desktop".into(),
            name: "Notes of alice".into(),
            enabled: true,
            ..StartupEntry::default()
        }],
        wifi_tool: true,
        ..Handles::default()
    }
}

/// The recorded case of a switch that did not wake.
fn faults() -> Faults {
    let text = include_str!("../../ksd-olcum/src/faults/case.txt");
    faults::find_on(&faults::from_case(text), &faults::Host::none())
}

pub fn raw() -> Raw {
    let disk = DiskInfo {
        name: "/dev/sda".into(),
        read_bps: Reading::new(1e6, "test"),
        write_bps: Reading::new(5e7, "test"),
        latency_ms: Reading::Unmeasured(Why::NoTarget),
        temp_c: Reading::Unmeasured(Why::NotReported),
        hardware: Hardware {
            model: "Example Disk SN12345XYZ".into(),
            bus: Bus::Sata,
            size: 1 << 40,
            partitions: vec![Partition {
                name: "sda1".into(),
                size: 1 << 40,
                fs: "ext4".into(),
                mounts: vec!["/home/me/archive".into()],
                space: Some((1 << 40, 1 << 39)),
            }],
            ..Hardware::default()
        },
        ..DiskInfo::default()
    };
    Raw {
        method: Method::Timed,
        created: NOW,
        from: NOW - 12.0,
        secs: 10.0,
        system: SystemSummary {
            host_name: "atlas-box".into(),
            os_name: "Example Linux 1".into(),
            kernel: "7.0.0".into(),
            uptime_secs: 7200,
            cpu_total: 25.0,
            per_core: vec![90.0, 10.0],
            cpu_brand: "Example Processor".into(),
            physical_cores: 2,
            logical_cores: 2,
            ram_total: 8 << 30,
            ram_used: 2 << 30,
            disks: vec![disk],
            ..SystemSummary::default()
        },
        series: vec![
            series("cpu.load", Unit::Percent, &[20.0, 30.0]),
            series("memory.used", Unit::Bytes, &[2e9, 2.2e9]),
            series("disk.sda.write", Unit::BytesPerSec, &[4e7, 6e7]),
            series("net.eth0.received", Unit::BytesPerSec, &[1000.0, 3000.0]),
            series("net.veth1.received", Unit::BytesPerSec, &[0.0, 0.0]),
            series("cpu.temperature", Unit::Celsius, &[]),
        ],
        processes: vec![
            process(1, 0, "systemd", 0.0, "/sbin/init"),
            process(10, 1, "sh", 0.0, "sh -c run"),
            process(
                20,
                10,
                "backup",
                12.0,
                "/usr/bin/backup --password hunter2 --to=/home/me/x secretfile",
            ),
        ],
        network: Arc::new(NetworkSample::default()),
        split: None,
        links: vec![Link {
            name: "eth0".into(),
            kind: LinkKind::Ethernet,
            connected: true,
            speed_mbps: None,
            full_duplex: None,
            mtu: None,
            driver: None,
            addresses: vec!["10.0.0.3".parse().expect("valid address")],
            rx_bps: 0.0,
            tx_bps: 0.0,
            counters: Counters::default(),
        }],
        answers: Answers::default(),
        cpu: CpuState::default(),
        gpus: vec![],
        chips: vec![],
        health: vec![("/dev/sda".into(), Err(Why::NotReported))],
        usb: Ok(vec![]),
        battery: None,
        report: Some(Report {
            findings: vec![
                finding("disk-wait", Severity::Serious, Certainty::Strong),
                Finding {
                    problem: both("The processor is at its limit"),
                    places: vec![Place::Cpu],
                    ..finding("cpu-full", Severity::Note, Certainty::Likely)
                },
                Finding {
                    problem: both("The kernel ended a program"),
                    ..finding("oom", Severity::Warning, Certainty::Proven)
                },
            ],
            unmeasured: vec![both("Wi-Fi was not looked at")],
            taken: Taken {
                at: NOW - 2.0,
                secs: 10.0,
            },
            ..Report::default()
        }),
        units: vec![UnitUse {
            unit: units::Unit {
                name: "backup.service".into(),
                pids: vec![20],
                ..units::Unit::default()
            },
            ..UnitUse::default()
        }],
        services: vec![ServiceInfo {
            name: "example.service".into(),
            active: "failed".into(),
            sub: "failed".into(),
            description: "Example".into(),
            scope: ServiceScope::System,
            ..ServiceInfo::default()
        }],
        faults: faults(),
        crash: Some(crash::analyse(crash::example::recorded())),
        incidents: vec![
            incident(
                "Service failed",
                "example.service",
                State::Ongoing,
                NOW - 60.0,
            ),
            incident("Program crashed", "viewer", State::Past, NOW - 9000.0),
        ],
        notes: Notes {
            saved: vec![crash::example::setup("1.A82", "6000", "auto", 90_000.0)],
            told: vec![Told {
                at: 100_000.0,
                key: Key::Agesa,
                device: None,
                before: "unknown to alice".into(),
                after: "1.3.0.1f".into(),
            }],
        },
        notes_lost: false,
        log_from: NOW - 86_400.0,
        log: None,
        kernel_log: None,
        identity: identity(),
        handles: handles(),
    }
}

pub fn doc(kind: Kind, lang: Lang, anonymous: bool) -> Doc {
    build(
        &raw(),
        &Choice {
            kind,
            areas: vec![],
            lang,
            anonymous,
        },
    )
}

pub fn text(doc: &Doc) -> String {
    String::from_utf8(write(doc, Format::Text)).expect("the text is written as UTF-8")
}
