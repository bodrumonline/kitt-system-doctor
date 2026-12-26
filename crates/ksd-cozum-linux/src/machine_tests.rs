use ksd_cozum::json::Value;
use ksd_cozum::plan::Plan;
use ksd_rapor::targets::secrets;

use super::*;
use crate::fixture::{here, now, plan, sleeper, user_service};

fn looked(plan: &Plan) -> Vec<Preview> {
    let mut m = Linux::new(&plan.origin, &secrets(), Lang::En, false);
    plan.steps.iter().map(|s| m.preview(s)).collect()
}

fn none() -> Value {
    Value::Map(vec![])
}

fn level(v: &str) -> Value {
    map([("level", v.into())])
}

fn why(p: &Preview) -> &str {
    p.blocked.as_ref().map_or("", |w| &w.en)
}

#[test]
fn a_reused_pid_is_not_the_process_of_the_report() {
    let (_own, id) = sleeper();
    let earlier = Real::Process(ProcId {
        start_ticks: id.start_ticks - 1,
        ..id
    });
    let same = Real::Process(id);
    let o = here(now());
    let p = plan(
        &o,
        &[
            ("process.inspect", Some((&earlier, "sleep")), none()),
            ("process.inspect", Some((&same, "sleep")), none()),
        ],
    );
    let all = looked(&p);
    assert!(why(&all[0]).contains("no longer runs"), "{}", why(&all[0]));
    assert_eq!((all[1].target.as_str(), why(&all[1])), ("sleep", ""));
}

#[test]
fn a_process_that_ended_after_the_check_is_not_touched() {
    let (own, id) = sleeper();
    let o = here(now());
    let real = Real::Process(id);
    let p = plan(
        &o,
        &[(
            "process.io_priority",
            Some((&real, "sleep")),
            level("lowest"),
        )],
    );
    let mut m = Linux::new(&p.origin, &secrets(), Lang::En, false);
    drop(own);
    let seen = m.preview(&p.steps[0]);
    assert!(seen.blocked.is_some());
    let never = AtomicBool::new(false);
    assert!(m.apply(&p.steps[0], &seen, &never).is_err());
}

#[test]
fn a_name_that_does_not_belong_to_the_target_is_refused() {
    let (_own, id) = sleeper();
    let real = Real::Process(id);
    let p = plan(
        &here(now()),
        &[("process.inspect", Some((&real, "firefox")), none())],
    );
    assert!(why(&looked(&p)[0]).contains("firefox"));
}

#[test]
fn services_the_session_or_the_protection_needs_are_refused() {
    for (name, scope, word) in [
        ("dbus.service", ServiceScope::System, "depends on this"),
        (
            "systemd-logind.service",
            ServiceScope::System,
            "depends on this",
        ),
        ("ufw.service", ServiceScope::System, "protects"),
        ("apparmor.service", ServiceScope::System, "protects"),
    ] {
        let real = Real::Service {
            name: name.into(),
            scope: scope.clone(),
        };
        let o = here(now());
        for action in ["service.stop", "service.restart", "startup.disable"] {
            let p = plan(&o, &[(action, Some((&real, name)), none())]);
            let mut m = Linux::new(&p.origin, &secrets(), Lang::En, false);
            // Known here even on a computer that does not have it.
            m.known.insert(real.id(&o, &secrets()), real.clone());
            let seen = m.preview(&p.steps[0]);
            assert!(why(&seen).contains(word), "{action} {name}: {}", why(&seen));
            assert!(seen.restore.is_none() && seen.command.is_empty());
        }
    }
}

#[test]
fn a_target_the_report_never_named_is_unknown() {
    let o = here(now());
    let invented = user_service("ksd-test-no-such.service");
    let p = plan(
        &o,
        &[(
            "service.stop",
            Some((&invented, "ksd-test-no-such.service")),
            none(),
        )],
    );
    assert!(why(&looked(&p)[0]).contains("no longer found"));
}

#[test]
fn a_disk_priority_without_effect_is_not_offered() {
    let (_own, id) = sleeper();
    let real = Real::Process(id);
    let p = plan(
        &here(now()),
        &[(
            "process.io_priority",
            Some((&real, "sleep")),
            level("lowest"),
        )],
    );
    let seen = &looked(&p)[0];
    let disks = disks::priorities();
    if disks == Default::default() {
        assert!(why(seen).contains("no effect"));
        return;
    }
    assert_eq!(why(seen), "");
    let mut m = Linux::new(&p.origin, &secrets(), Lang::En, false);
    let never = AtomicBool::new(false);
    let before = priority::read(id).unwrap();
    m.apply(&p.steps[0], seen, &never).unwrap();
    assert_ne!(priority::read(id).unwrap(), before);
    let note = Undo {
        step: "s0".into(),
        action: "process.io_priority".into(),
        target: "sleep".into(),
        restore: seen.restore.clone().unwrap(),
        done: false,
    };
    m.undo(&note, &never).unwrap();
    assert_eq!(priority::read(id).unwrap(), before);
}

#[test]
fn values_read_back_are_the_ones_systemd_takes() {
    let s = UnitState {
        cpu_quota: Some(1_250_000),
        memory_high: Some(300 << 20),
        ..UnitState::default()
    };
    let all: Vec<_> = Property::ALL.map(|p| (p, present(&s, p))).into();
    assert_eq!(all[0].1, "");
    assert_eq!(all[1].1, "125.00%");
    assert_eq!(all[2].1, (300u64 << 20).to_string());
    let text = values_text(&all);
    assert_eq!(
        text.en,
        "priority: normal, processor: 125% of one core, memory: 300 MiB"
    );
    assert_eq!(
        present(&UnitState::default(), Property::MemoryHigh),
        "infinity"
    );
}

#[test]
fn a_refused_password_is_not_a_failure_of_the_command() {
    assert_eq!(trouble(Failure::Declined).0, Trouble::Declined);
    assert_eq!(trouble(Failure::Late).0, Trouble::Declined);
    assert_eq!(trouble(Failure::Cancelled).0, Trouble::Cancelled);
    assert_eq!(trouble(Failure::Other("x".into())).0, Trouble::Failed);
}

fn unit(active: &str, sub: &str, invocation: &str) -> UnitState {
    UnitState {
        active: active.into(),
        sub: sub.into(),
        invocation: invocation.into(),
        ..UnitState::default()
    }
}

#[test]
fn only_what_was_read_afterwards_counts_as_done() {
    let off = unit("inactive", "dead", "1");
    let on = unit("active", "running", "2");
    let looping = unit("activating", "auto-restart", "3");
    let nothing = UnitState::default();
    assert!(reached("active", &off, &on));
    assert!(reached("active", &off, &unit("inactive", "dead", "2")));
    assert!(!reached("active", &off, &off), "it never ran");
    assert!(!reached("active", &off, &looping));
    assert!(!reached("active", &off, &unit("failed", "failed", "2")));
    assert!(!reached("active", &off, &nothing));
    assert!(reached("inactive", &on, &off));
    assert!(reached("inactive", &on, &unit("failed", "failed", "2")));
    for still in [&on, &looping, &nothing, &unit("deactivating", "stop", "2")] {
        assert!(!reached("inactive", &on, still), "{}", still.active);
    }
}

#[test]
fn threads_that_come_and_go_do_not_change_what_was_approved() {
    let values = |v: &[i32]| format!("{:?}", v.iter().collect::<BTreeSet<_>>());
    assert_eq!(values(&[0, 0, 0]), values(&[0]));
    assert_ne!(values(&[0, 7]), values(&[0]));
}

#[test]
fn two_questions_for_the_password_keep_a_distance() {
    let never = AtomicBool::new(false);
    asking(true, &never, || ());
    let started = Instant::now();
    asking(false, &never, || ());
    assert!(started.elapsed() < CLOSING / 2, "nothing is asked here");
    asking(true, &never, || ());
    assert!(started.elapsed() > CLOSING / 2);
    let started = Instant::now();
    asking(true, &AtomicBool::new(true), || ());
    assert!(started.elapsed() < CLOSING / 2, "the user stopped it");
}

#[test]
fn a_wrong_device_is_refused_and_the_right_one_only_previewed() {
    let origin = here(now());
    let control = |on: bool| map([("control", if on { "on" } else { "auto" }.into())]);
    let action = "pci.runtime_pm";
    let wrong = Real::Pci {
        bdf: "0000:00:00.0".into(),
        vendor: 0xffff,
        device: 0xffff,
    };
    let p = plan(
        &origin,
        &[(action, Some((&wrong, "a device")), control(true))],
    );
    assert!(why(&looked(&p)[0]).contains("no longer found"));
    // A computer without such a device has nothing more to show.
    let Some(d) = sleepers().into_iter().next() else {
        return;
    };
    let real = Real::from(&d);
    let name = ksd_rapor::targets::device_name(&d);
    let look = |name: &str, on| {
        let p = plan(&origin, &[(action, Some((&real, name)), control(on))]);
        looked(&p).remove(0)
    };
    let on = d.power.control.as_deref() == Some("on");
    let (same, other) = (look(&name, on), look(&name, !on));
    assert!(why(&same).contains("already as asked"));
    assert!(other.blocked.is_none() && other.admin && other.risk == Risk::Medium);
    assert!(other.command.contains(&d.bdf) && other.target.contains(&d.bdf));
    let note = other.restore.as_ref().unwrap();
    assert_eq!(
        note.get("before").text(),
        d.power.control.as_deref().unwrap()
    );
    let named_wrong = look("RX 6800 XT of a friend", !on);
    assert!(why(&named_wrong).contains("not the one"));
}
