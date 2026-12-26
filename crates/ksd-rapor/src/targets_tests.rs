use super::*;
use crate::fixture;

fn find<'a>(all: &'a [Target], name: &str) -> &'a Target {
    all.iter().find(|t| t.name == name).unwrap()
}

#[test]
fn targets_are_what_the_computer_can_find_again() {
    let raw = fixture::raw();
    let all = list(&raw, Report::Full, true, true);
    let origin = raw.handles.origin.as_ref().unwrap();
    let p = &raw.processes[1];
    let id = Real::Process(p.id()).id(origin, &raw.handles.secrets);
    let t = find(&all, &p.name);
    assert_eq!((t.id.as_str(), t.pid), (id.as_str(), Some(p.pid)));
    let reused = ProcId {
        start_ticks: p.start_ticks + 1,
        ..p.id()
    };
    let other = Real::Process(reused).id(origin, &raw.handles.secrets);
    assert!(all.iter().all(|t| t.id != other));
    let mut ids: Vec<_> = all.iter().map(|t| &t.id).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), all.len());
    let known = |a: &&str| ksd_cozum::catalog::CATALOG.iter().any(|s| s.id == *a);
    assert!(all.iter().flat_map(|t| &t.actions).all(known));
}

#[test]
fn a_report_on_one_finding_names_only_its_own() {
    let raw = fixture::raw();
    let few = list(&raw, Report::Single(0), false, false);
    assert!(few.iter().all(|t| t.pid == Some(20)), "{few:?}");
    assert!(!few.is_empty());
    let none = Raw {
        handles: Handles::default(),
        ..fixture::raw()
    };
    assert!(list(&none, Report::Full, true, true).is_empty());
}

#[test]
fn what_guards_or_carries_the_session_is_left_alone() {
    for name in [
        "ufw.service",
        "apparmor.service",
        "clamav-daemon.service",
        "gdm.service",
        "user@1000.service",
        "session-2.scope",
        "init.scope",
        "wg-quick@home.service",
    ] {
        assert!(!weighable(name), "{name}");
    }
    assert!(weighable("app-gnome-demo-20.scope"));
    assert!(weighable("demo.service"));
}

#[test]
fn devices_are_named_where_their_faults_are_and_only_for_this_start() {
    let mut raw = fixture::raw();
    let switch = Device {
        bdf: "0000:0f:00.0".into(),
        id: ksd_olcum::faults::pci::Id {
            vendor: 0x1b21,
            device: 0x2421,
            class: 0x0604,
        },
        name: "Example Switch".into(),
        role: devices::Role::Bridge,
        driver: "pcieport".into(),
        parent: None,
        power: devices::Power {
            control: Some("auto".into()),
            ..devices::Power::default()
        },
        connectors: vec![],
        firmware: vec![],
        vbios: None,
    };
    raw.handles.devices = vec![switch.clone()];
    let all = list(&raw, Report::Problems, true, true);
    let t = find(&all, "Example Switch");
    assert_eq!(t.actions, ["pci.runtime_pm"]);
    assert_eq!(t.detail, "PCI 0000:0f:00.0, runtime PM: auto");
    let quiet = list(&raw, Report::Network, false, true);
    assert!(quiet.iter().all(|t| t.kind != Kind::Pci));

    let real = Real::from(&switch);
    let origin = raw.handles.origin.clone().unwrap();
    let later = Secrets {
        boot: "second".into(),
        ..raw.handles.secrets.clone()
    };
    assert_eq!(real.id(&origin, &raw.handles.secrets), t.id);
    assert_ne!(real.id(&origin, &later), t.id, "addresses change");
    let mut other = switch;
    other.id.device = 0x2425;
    assert_ne!(Real::from(&other).id(&origin, &raw.handles.secrets), t.id);
}
