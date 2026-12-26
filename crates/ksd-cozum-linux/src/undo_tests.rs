use ksd_cozum::json::map;

use super::*;
use crate::fixture::sleeper;

fn note(restore: Value) -> Undo {
    Undo {
        step: "a".into(),
        action: "x".into(),
        target: "t".into(),
        restore,
        done: false,
    }
}

fn settings_note(unit: &str, name: &str, before: &str) -> Value {
    map([
        ("kind", "settings".into()),
        ("unit", unit.into()),
        ("scope", "user".into()),
        ("boot", boot().as_str().into()),
        (
            "values",
            Value::List(vec![map([
                ("name", name.into()),
                ("before", before.into()),
                ("after", "25".into()),
            ])]),
        ),
    ])
}

fn file_note(path: &str) -> Value {
    map([
        ("kind", "autostart-file".into()),
        ("path", path.into()),
        ("before", Value::Null),
        ("after", "x".into()),
    ])
}

fn sleep_note(address: &str, before: &str, after: &str) -> Value {
    map([
        ("kind", "pci-runtime-pm".into()),
        ("address", address.into()),
        ("vendor", 65535.0.into()),
        ("device", 65535.0.into()),
        ("boot", boot().as_str().into()),
        ("before", before.into()),
        ("after", after.into()),
    ])
}

#[test]
fn a_device_that_is_gone_keeps_its_setting() {
    let n = note(sleep_note("0000:0f:00.0", "auto", "on"));
    let (command, admin) = describe(&n).unwrap();
    assert!(
        admin && command.ends_with("0xffff 0xffff auto"),
        "{command}"
    );
    let (_, why) = run(&n, &AtomicBool::new(false)).unwrap_err();
    assert!(why.en.contains("not at this address"), "{}", why.en);
}

#[test]
fn only_notes_this_program_could_have_written_are_followed() {
    let demo = "ksd-test-demo.service";
    let good = settings_note(demo, "CPUWeight", "");
    assert!(way(&good).is_some());
    let home = std::env::var("HOME").unwrap();
    for bad in [
        settings_note(demo, "ExecStart", ""),
        settings_note(demo, "CPUWeight", "1 ExecStart=/bin/x"),
        settings_note("--force", "CPUWeight", ""),
        settings_note("../demo.service", "CPUWeight", ""),
        settings_note("dbus.service", "CPUWeight", ""),
        settings_note("ufw.service", "CPUWeight", ""),
        file_note("/etc/passwd"),
        file_note(&format!("{home}/.config/autostart/../../.bashrc.desktop")),
        file_note(&format!("{home}/.config/autostart/demo.sh")),
        map([
            ("kind", "wifi-power-save".into()),
            ("card", "-x".into()),
            ("before", true.into()),
        ]),
        sleep_note("../../../etc", "auto", "on"),
        sleep_note("0000:0f:00.0", "off", "on"),
        sleep_note("0000:0f:00.0", "on", "on"),
        map([("kind", "shell".into()), ("command", "reboot".into())]),
        Value::Null,
    ] {
        assert!(way(&bad).is_none(), "{bad:?}");
        let never = AtomicBool::new(false);
        assert!(run(&note(bad), &never).is_err());
    }
}

#[test]
fn a_change_that_ended_with_a_restart_is_not_undone() {
    let mut old = settings_note("ksd-test-demo.service", "CPUWeight", "");
    if let Value::Map(all) = &mut old {
        for (k, v) in all.iter_mut().filter(|(k, _)| k == "boot") {
            *v = format!("other {k}").as_str().into();
        }
    }
    let never = AtomicBool::new(false);
    let (_, why) = run(&note(old), &never).unwrap_err();
    assert!(why.en.contains("restarted"), "{}", why.en);
}

fn disk_note(id: ProcId, from: i32, to: i32) -> Undo {
    note(map([
        ("kind", "disk-priority".into()),
        ("pid", f64::from(id.pid).into()),
        ("start_ticks", (id.start_ticks as f64).into()),
        ("boot", boot().as_str().into()),
        ("after", f64::from(from).into()),
        (
            "threads",
            Value::Map(vec![(id.pid.to_string(), f64::from(to).into())]),
        ),
    ]))
}

#[test]
fn a_disk_priority_comes_back_unless_somebody_changed_it() {
    let (_own, id) = sleeper();
    let never = AtomicBool::new(false);
    let old = priority::read(id).unwrap();
    let first = old[&(id.pid as i32)];
    priority::change(id, |_| priority::IDLE).unwrap();
    let undo = disk_note(id, priority::IDLE, first);
    run(&undo, &never).unwrap();
    assert_eq!(priority::read(id).unwrap(), old);
    run(&undo, &never).expect("the former state is back already");

    priority::change(id, |_| priority::LOW).unwrap();
    let (_, why) = run(&undo, &never).unwrap_err();
    assert!(why.en.contains("somebody else"), "{}", why.en);
    assert!(
        priority::read(id)
            .unwrap()
            .values()
            .all(|v| *v == priority::LOW)
    );
}

#[test]
fn undoing_leaves_a_reused_pid_alone() {
    let (_own, id) = sleeper();
    let before = priority::read(id).unwrap();
    let earlier = ProcId {
        start_ticks: id.start_ticks - 1,
        ..id
    };
    let never = AtomicBool::new(false);
    let (_, why) = run(&disk_note(earlier, 0, priority::IDLE), &never).unwrap_err();
    assert!(why.en.contains("ended"), "{}", why.en);
    assert_eq!(priority::read(id).unwrap(), before);
}

#[test]
fn quotas_are_compared_as_numbers() {
    assert!(equal(Property::CpuQuota, "150%", "150.00%"));
    assert!(!equal(Property::CpuQuota, "", "150.00%"));
    assert!(!equal(Property::CpuWeight, "", "100"));
}

#[test]
fn units_switched_along_are_read_from_the_file() {
    let text = "[Install]\nWantedBy=a.target\nAlso=b.socket c.path\nAlso = d.timer\n# Also=e\n";
    assert_eq!(also_in(text), ["b.socket", "c.path", "d.timer"]);
    assert!(goes_with("enabled", "enabled") && goes_with("static", "enabled"));
    assert!(!goes_with("disabled", "enabled") && !goes_with("", "enabled"));
}

#[test]
fn a_start_is_noted_with_the_run_it_began() {
    let of = |invocation: Value| {
        way(&map([
            ("kind", "running".into()),
            ("unit", "ksd-test-demo.service".into()),
            ("scope", "user".into()),
            ("before", false.into()),
            ("invocation", invocation),
        ]))
    };
    let run = |w| match w {
        Some(Way::Request { invocation, .. }) => invocation,
        _ => panic!("no request"),
    };
    assert_eq!(run(of("abc".into())).as_deref(), Some("abc"));
    // Noted before the start, when the program ended in between.
    assert_eq!(run(of(Value::Null)), None);
}
