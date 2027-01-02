use super::super::{Area, Incident, find};
use super::*;
use ksd_olcum::crashes::desktop::{End, Fallen};
use ksd_olcum::crashes::{Process, sign};
use ksd_olcum::faults::{Host, find_on, from_case};
use ksd_olcum::records::{Log, Note, Present};
use ksd_olcum::services::{ServiceInfo, ServiceScope};

/// A start with two cards; the clock runs 1000 s ahead of it.
const START: &str = "a 5 1000 kernel: Linux version 7
a 6 1000 kernel: pci 0000:a3:00.0: [1002:73bf] type 00 class 0x030000 PCIe Legacy Endpoint
a 6 1000 kernel: pci 0000:a7:00.0: [8086:56a0] type 00 class 0x030000 PCIe Legacy Endpoint
a 6 1005 kernel: [drm] Initialized amdgpu 3.64.0 for 0000:a3:00.0 on minor 1
a 6 1005 kernel: [drm] Initialized xe 1.1.0 for 0000:a7:00.0 on minor 2
a 6 1006 kernel: amdgpu 0000:a3:00.0: [drm] Cannot find any crtc or sizes
a 6 1007 kernel: xe 0000:a7:00.0: [drm] fb0: xedrmfb frame buffer device
";
const AT: f64 = 5000.0;
const KMS: &str =
    "libmutter:ERROR:../src/meta-kms.c:365:meta_kms_update: assertion failed: (crtc == device)";
const PLAIN: &str = "demo:ERROR:../src/menu.c:12:menu_open: assertion failed: (menu != NULL)";

fn whole() -> Desktop {
    Desktop {
        role: Role::Screen,
        before: vec![Omen {
            at: AT - 900.0,
            text: "Failed to reopen '/dev/dri/card1': busy".into(),
            card: Some(1),
        }],
        omens: 1,
        ended: vec![End {
            at: AT + 8.0,
            by: Witness::Login,
        }],
        closing: false,
        units: vec![
            Fallen {
                unit: "portal.service".into(),
                at: AT + 7.0,
                tie: Tie::Words,
            },
            Fallen {
                unit: "music.service".into(),
                at: AT + 8.0,
                tie: Tie::Session,
            },
        ],
    }
}

fn crash(words: &str, d: Desktop) -> Record {
    Record {
        at: AT,
        up: AT - 1000.0,
        boot: "a".into(),
        priority: 2,
        program: "gnome-shell".into(),
        note: Some(Note::Crashed("SIGABRT".into())),
        process: Some(Process {
            pid: 41001,
            sign: sign::said(&[words]),
            desktop: Some(Box::new(d)),
            ..Process::default()
        }),
        ..Record::default()
    }
}

fn failed(at: f64, unit: &str) -> Record {
    Record {
        at,
        up: at - 1000.0,
        boot: "a".into(),
        priority: 4,
        program: "systemd".into(),
        unit: Some(unit.into()),
        user: true,
        note: Some(Note::Failed("exit-code".into())),
        text: format!("{unit}: Failed"),
        ..Record::default()
    }
}

fn all(records: Vec<Record>, units: &[ServiceInfo]) -> Vec<Incident> {
    let mut log: Log = from_case(START);
    log.records.extend(records);
    log.records.sort_by(|a, b| a.at.total_cmp(&b.at));
    let faults = find_on(&log, &Host::none());
    find(&log, &faults, units, &Present::default(), AT + 100_000.0)
}

fn of<'a>(all: &'a [Incident], subject: &str) -> Option<&'a Incident> {
    all.iter().find(|i| i.subject == subject)
}

fn has(all: &[Text], words: &str) -> bool {
    all.iter().any(|t| t.en.contains(words))
}

fn services() -> Vec<Record> {
    vec![
        failed(AT + 7.0, "portal.service"),
        failed(AT + 8.0, "music.service"),
        failed(AT + 9.0, "other.service"),
    ]
}

#[test]
fn services_that_fell_with_the_desktop_are_told_with_its_crash() {
    let mut records = vec![crash(KMS, whole())];
    records.extend(services());
    // The same service on another occasion is a matter of its own.
    records.push(failed(AT + 900.0, "portal.service"));
    let found = all(records, &[]);
    assert_eq!(of(&found, "portal.service").unwrap().times, 1);
    assert!(of(&found, "music.service").is_none());
    assert!(of(&found, "other.service").is_some());
    let i = of(&found, "gnome-shell").unwrap();
    assert_eq!((i.times, i.area), (1, Area::Program));
    assert!(has(&i.proven, "portal.service") && !has(&i.proven, "music.service"));
    assert!(has(&i.likely, "music.service") && !has(&i.likely, "portal.service"));
    // Nothing is lost: their records are kept with the crash.
    assert!(i.raw.iter().any(|(_, t)| t.contains("music.service")));
}

#[test]
fn a_service_that_is_still_failed_stays_on_its_own() {
    let mut records = vec![crash(KMS, whole())];
    records.extend(services());
    let now = ServiceInfo {
        name: "portal.service".into(),
        load: "loaded".into(),
        active: "failed".into(),
        sub: "failed".into(),
        description: String::new(),
        scope: ServiceScope::User,
    };
    let found = all(records, &[now]);
    assert_eq!(
        of(&found, "portal.service").unwrap().state,
        super::super::State::Ongoing
    );
}

#[test]
fn only_a_crash_that_ended_the_session_is_serious() {
    let found = all(vec![crash(KMS, whole())], &[]);
    let i = of(&found, "gnome-shell").unwrap();
    assert_eq!(i.weight, 2);
    assert!(has(&i.gravity, "The session ended (1 time)"));
    assert!(has(&i.chain, "1 service failed"));
    assert!(has(&i.proven, "The graphical session ended"));

    let alive = Desktop {
        ended: vec![],
        ..whole()
    };
    let found = all(vec![crash(KMS, alive)], &[]);
    let i = of(&found, "gnome-shell").unwrap();
    assert_eq!(i.weight, 1);
    assert!(!has(&i.proven, "session ended") && !has(&i.likely, "ended the session"));
    assert!(has(&i.open, "No record shows that the session ended"));
}

#[test]
fn a_computer_that_is_shutting_down_closes_the_session_itself() {
    let down = Record {
        at: AT + 20.0,
        up: AT - 980.0,
        boot: "a".into(),
        priority: 6,
        program: "systemd-shutdown".into(),
        text: "Syncing filesystems and block devices.".into(),
        ..Record::default()
    };
    let found = all(vec![crash(KMS, whole()), down], &[]);
    assert_eq!(of(&found, "gnome-shell").unwrap().weight, 1);
}

#[test]
fn an_earlier_error_is_likely_only_if_the_crash_itself_deals_with_graphics() {
    let found = all(vec![crash(KMS, whole())], &[]);
    let i = of(&found, "gnome-shell").unwrap();
    // That it was written is proven, what it did is not.
    assert!(has(&i.proven, "The same process wrote an error"));
    assert!(has(&i.likely, "probably has to do with this error"));
    assert!(has(&i.likely, "0000:a3:00.0"));
    let found = all(vec![crash(PLAIN, whole())], &[]);
    let i = of(&found, "gnome-shell").unwrap();
    assert!(!has(&i.likely, "this error"));
    assert!(has(&i.causes, "A connection of the crash with this error"));
}

#[test]
fn no_inference_reads_like_a_proof() {
    let found = all(vec![crash(KMS, whole())], &[]);
    let i = of(&found, "gnome-shell").unwrap();
    assert!(i.likely.len() >= 3);
    for t in &i.likely {
        assert!(t.tr.to_lowercase().contains("muhtemelen"), "{}", t.tr);
        assert!(t.en.contains("probably"), "{}", t.en);
        assert!(!i.proven.contains(t));
    }
}

#[test]
fn the_card_with_the_picture_and_the_one_in_trouble_are_shown_apart() {
    let found = all(vec![crash(KMS, whole())], &[]);
    let c = &of(&found, "gnome-shell").unwrap().cards;
    assert!(c[0].en.contains("gave the picture") && c[0].en.contains("0000:a7:00.0"));
    assert!(c[1].en.contains("error is about") && c[1].en.contains("0000:a3:00.0"));
    assert!(has(c, "no screen connected"));
    // The same for a hang the kernel recorded, whoever made the card.
    let hang = Record {
        at: AT,
        up: AT - 1000.0,
        boot: "a".into(),
        priority: 3,
        kernel: true,
        program: "kernel".into(),
        text: "amdgpu 0000:a3:00.0: ring gfx_0.0.0 timeout, signaled seq=1, emitted seq=3".into(),
        ..Record::default()
    };
    let found = all(vec![hang], &[]);
    let i = found
        .iter()
        .find(|i| i.area == Area::Gpu && i.weight == 2)
        .unwrap();
    assert!(i.cards[0].en.contains("0000:a7:00.0") && i.cards[1].en.contains("0000:a3:00.0"));
}

#[test]
fn every_incident_says_why_it_has_its_level() {
    let mut records = vec![crash(KMS, whole())];
    records.extend(services());
    for i in all(records, &[]) {
        assert!(!i.gravity.is_empty(), "{}", i.problem.en);
    }
}
