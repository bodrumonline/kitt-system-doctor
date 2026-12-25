use super::*;

fn request(name: &str, action: Action) -> Request {
    Request {
        name: name.into(),
        scope: ServiceScope::User,
        action,
    }
}

fn detail() -> Detail {
    Detail {
        may_start: true,
        may_stop: true,
        ..Detail::default()
    }
}

fn has(o: &[Effect], part: &str) -> bool {
    o.iter().any(|e| e.text.contains(part))
}

#[test]
fn stopping_names_who_stops_along_and_who_starts_it_again() {
    let d = Detail {
        needed_by: vec!["web.service".into(), "old.service".into()],
        triggered_by: vec!["job.timer".into()],
        ..detail()
    };
    let active = ["web.service".to_string(), "job.timer".to_string()];
    let o = unit_outlook(&request("db.service", Action::Stop), &d, &active);
    assert!(o.allowed && has(&o.effects, "web.service") && has(&o.effects, "job.timer"));
    // One that does not run cannot be stopped along.
    assert!(!has(&o.effects, "old.service"));
    assert!(o.effects.iter().all(|e| e.level < 2));
}

#[test]
fn a_unit_the_session_needs_asks_for_an_extra_tick() {
    let o = unit_outlook(&request("dbus.service", Action::Stop), &detail(), &[]);
    let mut a = Asked {
        job: Job::CountUdp,
        outlook: Some(o),
        reading: None,
        agreed: false,
    };
    assert!(a.dangerous() && !a.ready());
    a.agreed = true;
    assert!(a.ready());
}

#[test]
fn what_systemd_refuses_cannot_be_confirmed() {
    let d = Detail {
        may_stop: false,
        ..detail()
    };
    let o = unit_outlook(&request("x.service", Action::Stop), &d, &[]);
    assert!(
        !Asked {
            job: Job::CountUdp,
            outlook: Some(o),
            reading: None,
            agreed: true
        }
        .ready()
    );
}

#[test]
fn nothing_runs_before_the_effects_are_known() {
    let mut s = State::default();
    s.asked = Some(Asked {
        job: Job::Unit(request("x.service", Action::Stop)),
        outlook: None,
        reading: None,
        agreed: true,
    });
    s.confirm();
    assert!(s.running.is_none() && s.asked.is_some());
}

#[test]
fn limits_say_that_they_end_with_the_boot() {
    let action = Action::Limit {
        cpu_pct: Some(50),
        memory_high: Some(1 << 30),
    };
    let o = unit_outlook(&request("x.service", action), &detail(), &[]);
    assert_eq!(o.effects.len(), 3);
}

#[test]
fn ending_a_process_names_children_and_its_service() {
    let p = |pid, parent, name: &str| ProcInfo {
        pid,
        parent: Some(parent),
        name: name.into(),
        ..ProcInfo::default()
    };
    let procs = [p(5, 1, "main"), p(6, 5, "helper"), p(7, 1, "other")];
    let e = signal_effects(&[procs[0].id()], Signal::Terminate, &procs, |_| {
        Some(("job.service".into(), true))
    });
    assert!(has(&e, "helper (6)") && has(&e, "job.service") && !has(&e, "other"));
    let e = signal_effects(&[procs[2].id()], Signal::Terminate, &procs, |_| None);
    assert_eq!(e.len(), 1);
}

#[test]
fn a_speed_test_names_the_server_and_the_most_it_can_use() {
    let plan = |server: &str| Plan {
        server: server.into(),
        bytes: 25_000_000,
    };
    let mut s = State::default();
    s.ask_speed(plan("https://speed.example"));
    let a = s.asked.as_ref().unwrap();
    let e = &a.outlook.as_ref().unwrap().effects;
    assert!(a.ready() && has(e, "speed.example") && has(e, "25 MB"));
    assert!(command(&a.job).contains("https://speed.example/__down"));
    s.ask_speed(plan("https://bad address"));
    assert!(!s.asked.as_ref().unwrap().ready());
}
