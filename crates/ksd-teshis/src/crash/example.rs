//! The recorded crash of the tests, for all crates that show an analysis.

use std::collections::HashMap;

use ksd_olcum::devices::{Connector, Device, Power, Role};
use ksd_olcum::faults::{self, End, Host, pci};
use ksd_olcum::reading::Why;
use ksd_olcum::records::{self, Log, Record};
use ksd_olcum::sessions::{Dumps, Session};
use ksd_olcum::setup::{Item, Key, Part, Setup};

use ksd_olcum::tape::{self, Card, Disk, Event, Head, Sample, Tape, Waits};

use super::Input;

pub const CASE: &str = include_str!("../../../ksd-olcum/src/faults/case.txt");

fn device(bdf: &str, vendor: u16, device: u16, role: Role, parent: Option<&str>) -> Device {
    Device {
        bdf: bdf.into(),
        id: pci::Id {
            vendor,
            device,
            class: if role == Role::Bridge { 0x0604 } else { 0x0300 },
        },
        name: format!("device {device:04x}"),
        role,
        driver: if vendor == 0x1002 { "amdgpu" } else { "" }.into(),
        parent: parent.map(Into::into),
        power: Power::default(),
        connectors: if role == Role::BuiltIn {
            vec![Connector {
                name: "HDMI-A-2".into(),
                connected: true,
                enabled: true,
            }]
        } else {
            vec![]
        },
        firmware: vec![],
        vbios: None,
    }
}

fn item(key: Key, part: Option<Part>, value: &str) -> Item {
    Item {
        key,
        part,
        value: Ok(value.into()),
        source: "test",
    }
}

fn logged(bios: &str) -> Vec<Item> {
    vec![
        item(Key::Kernel, None, "7.0.0-56-generic"),
        item(Key::Bios, None, bios),
    ]
}

/// A computer with a switch, two graphics and a disk.
pub fn setup(bios: &str, memory: &str, power: &str, at: f64) -> Setup {
    let part = |bdf: &str, vendor, device, class, name: &str| {
        Some(Part {
            bdf: bdf.into(),
            id: pci::Id {
                vendor,
                device,
                class,
            },
            name: name.into(),
        })
    };
    let switch = part("0000:0f:00.0", 0x1b21, 0x2421, 0x0604, "device 2421");
    let disk = part("0000:04:00.0", 0x1234, 0x0001, 0x0108, "Example Disk");
    let mut items = logged(bios);
    items.extend([
        item(Key::MemorySpeed, None, memory),
        item(Key::RuntimeControl, switch, power),
        item(
            Key::UnsafeStops,
            disk,
            if at < 100_000.0 { "86" } else { "88" },
        ),
        Item {
            value: Err(Why::PermissionDenied),
            ..item(Key::Agesa, None, "")
        },
    ]);
    Setup {
        at,
        boot: String::new(),
        items,
    }
}

/// The case `text` as [`super::analyse`] takes it, seen from its last start.
/// What the black box could have kept of the start "one": half an hour until
/// three seconds before the last record. The switch wakes up and never gets
/// there, the graphics card behind nothing sleeps all the time.
pub fn tape() -> Tape {
    let part = |bdf: &str, vendor, device, class| Part {
        bdf: bdf.into(),
        id: pci::Id {
            vendor,
            device,
            class,
        },
        name: format!("device {device:04x}"),
    };
    let (card, inside) = (
        part("0000:03:00.0", 0x1002, 0x73bf, 0x0300),
        part("0000:73:00.0", 0x1002, 0x13c0, 0x0300),
    );
    let switch = part("0000:0f:00.0", 0x1b21, 0x2421, 0x0604);
    let last = 98_481.7;
    let sample = |i: u64| {
        let up = last - (tape::SLOTS as u64 - 1 - i) as f64 * 5.0;
        // The switch began to wake 1023 ms before the kernel's first message.
        let woke = up >= 98_287.8;
        let wave = (i % 12) as f32;
        let asleep = Err(Why::Asleep);
        Sample {
            n: i + 1000,
            at: up + 1000.0,
            up,
            slept: false,
            cpu: Ok(18.0 + wave + if woke { 30.0 } else { 0.0 }),
            celsius: Ok(61.0 + wave / 2.0),
            free: Ok(41_000.0 - i as f32 * 10.0),
            swap: Ok(24.0),
            waits: Waits {
                cpu: Ok(0.4),
                memory: Ok(0.0),
                memory_all: Ok(0.0),
                io: Ok(if woke { 12.0 } else { 0.3 }),
                io_all: Ok(if woke { 9.0 } else { 0.1 }),
            },
            disks: vec![Disk {
                busy: Ok(wave / 4.0),
                wait: if i.is_multiple_of(3) {
                    Err(Why::NoTarget)
                } else {
                    Ok(0.8)
                },
                read: Ok(0.0),
                written: Ok(1.2),
            }],
            cards: vec![
                Card {
                    load: asleep,
                    memory: asleep,
                    celsius: asleep,
                    watts: asleep,
                },
                Card {
                    load: Ok(wave),
                    memory: Ok(610.0),
                    celsius: Ok(44.0),
                    watts: Err(Why::NotReported),
                },
            ],
            power: if woke { "SrA" } else { "SSA" }.into(),
        }
    };
    let samples: Vec<Sample> = (0..tape::SLOTS as u64).map(sample).collect();
    let text = "amdgpu 0000:73:00.0: [drm] *ERROR* flip_done timed out";
    Tape {
        head: Head {
            boot: "one".into(),
            at: 5000.0,
            up: 4000.0,
            interval: tape::INTERVAL,
            memory: 60_659,
            disks: vec!["nvme0n1".into()],
            cards: vec![card.clone(), inside.clone()],
            sleepers: vec![card, switch, inside],
            log: None,
        },
        samples,
        events: vec![
            Event::new(
                0,
                99_288.8,
                98_288.8,
                "pcieport 0000:0f:00.0: not ready 1023ms after resume; waiting",
            ),
            Event::new(1, 99_485.0, 98_485.0, text),
        ],
        ended: None,
        damaged: 0,
    }
}

/// The recorded crash with what the black box kept of it.
pub fn recorded() -> Input {
    let mut log = faults::from_case(CASE);
    log.order = vec!["one".into(), "two".into(), "three".into()];
    records::complete(&mut log, &[tape()]);
    Input {
        tapes: vec![tape()],
        boxed: log.boxed.clone(),
        ..of(&log)
    }
}

pub fn input(text: &str) -> Input {
    of(&faults::from_case(text))
}

fn of(log: &Log) -> Input {
    let host = Host {
        names: |ids| {
            let name = |i: &pci::Id| (*i, format!("device {:04x}", i.device));
            ids.iter().map(name).collect()
        },
        ..Host::none()
    };
    let mut faults = faults::find_on(log, &host);
    let last = faults.boots.last().unwrap().id.clone();
    // Its end is open because it is running.
    for b in &mut faults.boots {
        if b.id == last {
            b.ended = End::Open;
        }
    }
    let boots: Vec<String> = faults.boots.iter().map(|b| b.id.clone()).collect();
    let ends = boots.len();
    let sessions = (faults.boots.iter())
        .map(|b| Session {
            boot: b.id.clone(),
            span: Some((b.first, b.last)),
        })
        .collect();
    let tail = Record {
        at: 99_484.0,
        program: "game".into(),
        text: "last words".into(),
        ..Record::default()
    };
    Input {
        now: 120_000.0,
        sessions,
        older: 0,
        current: last,
        faults,
        devices: vec![
            device("0000:03:00.0", 0x1002, 0x73bf, Role::Card, None),
            device("0000:0f:00.0", 0x1b21, 0x2421, Role::Bridge, None),
            device(
                "0000:72:00.0",
                0x1b21,
                0x2425,
                Role::Usb4,
                Some("0000:0f:00.0"),
            ),
            device("0000:73:00.0", 0x1002, 0x13c0, Role::BuiltIn, None),
        ],
        tails: HashMap::from([
            ("one".to_string(), Ok(vec![tail])),
            ("three".to_string(), Err(Why::TimedOut)),
        ]),
        dumps: Dumps {
            kept: Ok(vec![]),
            waiting: Err(Why::PermissionDenied),
        },
        setup: setup("1.A94", "4800", "on", 120_000.0),
        tapes: vec![],
        tapes_lost: 0,
        boxed: HashMap::new(),
        setups: (boots.iter().enumerate())
            .map(|(i, b)| {
                (
                    b.clone(),
                    logged(if i + 1 < ends { "1.A82" } else { "1.A94" }),
                )
            })
            .collect(),
        log: None,
        kernel: None,
    }
}
