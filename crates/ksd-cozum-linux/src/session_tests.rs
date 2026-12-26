use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;

use ksd_cozum::engine::Reversal;
use ksd_cozum::json::{Value, map, parse_strict};
use ksd_cozum::seal::{Origin, Secrets};
use ksd_olcum::services::ServiceScope;
use ksd_olcum::unit_state::{self, UnitState};

use super::*;
use crate::fixture::{here, now as clock, plan, user_service};

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn diary(name: &str) -> (Dir, Diary) {
    let d = std::env::temp_dir().join(format!("ksd-test-{name}-{}", std::process::id()));
    (Dir(d.clone()), Diary::at(d))
}

fn none() -> Value {
    Value::Map(vec![])
}

fn all_of(s: &Session) -> Vec<Choice> {
    vec![Choice::Take; s.plan.steps.len()]
}

#[test]
fn a_plan_of_another_computer_is_refused_without_measuring() {
    let other = Secrets {
        computer: "ffffffffffffffffffffffffffffffff".into(),
        boot: "x".into(),
    };
    let origin = Origin::new(&other, [1; 16], clock());
    let p = plan(&origin, &[("system.compare", None, none())]);
    let (_d, diary) = diary("foreign");
    let started = Instant::now();
    let mut s = Session::with(p, Lang::En, false, &Progress::default(), diary).unwrap();
    assert!(started.elapsed().as_secs() < 5);
    assert_eq!((s.notices.len(), s.notices[0].level), (1, 2));
    assert!(s.previews[0].blocked.is_some());
    // Even if somebody ticks it, nothing runs.
    let choices = all_of(&s);
    s.linux.baseline = Some(Old::default());
    s.linux.baseline.as_mut().unwrap().created = clock() as f64;
    let run = s.run(&choices, &AtomicBool::new(false), &mut |_| {});
    assert_eq!(run.outcomes[0].state, State::Skipped);
    assert!(run.measured.is_none());
}

#[test]
fn an_old_report_and_a_plan_used_before_are_pointed_out() {
    let (_d, diary) = diary("old");
    let p = plan(
        &here(clock() - 2 * 3600),
        &[("system.compare", None, none())],
    );
    let bond = Bond::new(&p.origin, &targets::secrets(), clock());
    let note = ksd_cozum::engine::Undo {
        step: "s0".into(),
        action: "x".into(),
        target: "t".into(),
        restore: "x".into(),
        done: false,
    };
    diary.begin(&p.sum, "Test", 5).add(&note).unwrap();
    let all = notices(&p, &bond, &diary);
    assert_eq!(all.iter().map(|n| n.level).collect::<Vec<_>>(), [1, 1]);
    assert!(all[0].text.en.contains("2 h old") && all[1].text.en.contains("applied before"));

    let p = plan(
        &here(clock() - 30 * 3600),
        &[("system.compare", None, none())],
    );
    let bond = Bond::new(&p.origin, &targets::secrets(), clock());
    assert_eq!(notices(&p, &bond, &diary)[0].level, 2);
}

fn start(name: &str) {
    let args = ["--user", "--quiet", "--collect", "--unit", name];
    let done = Command::new("systemd-run")
        .args(args)
        .args(["-p", "RuntimeMaxSec=120", "sleep", "120"])
        .status()
        .unwrap();
    assert!(done.success());
}

/// The whole way with a service made for this test: check, approve, limit,
/// measure, put back; and what happens when it is replaced meanwhile.
#[test]
#[ignore = "needs a running user service manager; run with --ignored"]
fn a_plan_is_carried_out_and_put_back() {
    let name = "ksd-test-plan.service";
    start(name);
    let real = user_service(name);
    let target = Some((&real, name));
    let limits = map([("cpu_percent", 150.0.into()), ("memory_mib", 256.0.into())]);
    let p = plan(
        &here(clock()),
        &[
            ("service.inspect", target, none()),
            (
                "application.cpu_priority",
                target,
                map([("level", "low".into())]),
            ),
            ("service.limits", target, limits),
        ],
    );
    let (_d, diary) = diary("live");
    let read = || UnitState {
        memory: None,
        ..unit_state::read(name, &ServiceScope::User).unwrap()
    };
    let before = read();
    let never = AtomicBool::new(false);
    let mut s = Session::with(p.clone(), Lang::En, false, &Progress::default(), diary).unwrap();
    let blocked: Vec<_> = s
        .previews
        .iter()
        .filter_map(|p| p.blocked.clone())
        .collect();
    assert!(blocked.is_empty(), "{blocked:?}");
    assert!(matches!(s.previews[2].reversal, Reversal::Possible(_)));
    assert_eq!(read(), before, "a check changes nothing");

    let mut choices = all_of(&s);
    choices[1] = Choice::Refuse;
    let mut run = s.run(&choices, &never, &mut |_| {});
    let states: Vec<_> = run.outcomes.iter().map(|o| o.state.clone()).collect();
    assert_eq!(
        states,
        [State::Succeeded, State::Rejected, State::Succeeded],
        "{:?}",
        run.outcomes
    );
    let now = read();
    assert_eq!(
        (now.cpu_quota, now.memory_high),
        (Some(1_500_000), Some(256 << 20))
    );
    assert_eq!(now.cpu_weight, before.cpu_weight);
    assert!(run.measured.is_some());
    assert_eq!(s.diary.applied(&p.sum), Some(run.started));

    let file = run.result(&p, Lang::En, true);
    let v = parse_strict(std::str::from_utf8(&file).unwrap()).unwrap();
    assert_eq!(v.get("format").text(), ksd_cozum::RESULT);

    let mut entry = run.entry.clone();
    entry.put_back("s2", &never).unwrap();
    run.took(entry.clone());
    assert!(run.outcomes[2].undo.as_ref().unwrap().done);
    let now = read();
    assert_eq!((now.cpu_quota, now.memory_high), (None, None));
    assert!(entry.put_back("s2", &never).is_err(), "only once");
    assert!(s.diary.all()[0].notes[0].done);

    let stop = Command::new("systemctl")
        .args(["--user", "stop", name])
        .status();
    assert!(stop.unwrap().success());
    let run = s.run(&choices, &never, &mut |_| {});
    assert_eq!(run.outcomes[2].state, State::Skipped, "it is gone");
}

#[test]
fn only_plain_files_of_a_sane_size_are_read() {
    let (d, _) = diary("load");
    fs::create_dir_all(&d.0).unwrap();
    let file = d.0.join("big.ksdrepair");
    fs::write(&file, vec![b' '; plan::LARGEST + 1]).unwrap();
    assert!(matches!(load(&file), Err(Refused::Faults(_))));
    assert!(matches!(load(&d.0), Err(Refused::NoFile)));
    let pipe = d.0.join("pipe.ksdrepair");
    let made = Command::new("mkfifo").arg(&pipe).status().unwrap();
    assert!(made.success());
    assert!(matches!(load(&pipe), Err(Refused::NoFile)));
    assert!(matches!(
        load(&d.0.join("none")),
        Err(Refused::Unreadable(_))
    ));
}

#[test]
fn a_device_of_the_users_network_is_not_named() {
    let p = plan(&here(clock()), &[("system.compare", None, none())]);
    let (_d, diary) = diary("peers");
    let outcome = Outcome {
        state: State::Succeeded,
        why: Say::default(),
        lines: vec![Say::same("no answer from robin-phone, trying again")],
        seen: None,
        now: Say::default(),
        undo: None,
    };
    let run = Run {
        outcomes: vec![outcome],
        measured: None,
        started: 1,
        finished: 2,
        entry: diary.begin(&p.sum, "Test", 1),
        peers: vec!["robin-phone".into()],
    };
    let file = |anonymous| String::from_utf8(run.result(&p, Lang::En, anonymous)).unwrap();
    assert!(!file(true).contains("robin-phone"));
    assert!(file(false).contains("robin-phone"));
}

fn start_with(name: &str, more: &[&str]) {
    let done = Command::new("systemd-run")
        .args(["--user", "--quiet", "--collect", "--unit", name])
        .args(["-p", "RuntimeMaxSec=60"])
        .args(more.iter().flat_map(|m| ["-p", m]))
        .args(["sleep", "60"])
        .status();
    assert!(done.unwrap().success());
}

/// Three services of the test's own, each needing the one before.
#[test]
#[ignore = "needs a running user service manager; run with --ignored"]
fn everything_that_stops_along_is_shown_before() {
    let [a, b, c] = ["a", "b", "c"].map(|n| format!("ksd-test-chain-{n}.service"));
    start_with(&a, &[]);
    start_with(&b, &[&format!("Requires={a}"), &format!("After={a}")]);
    start_with(&c, &[&format!("Requires={b}"), &format!("After={b}")]);
    let real = user_service(&a);
    let p = plan(
        &here(clock()),
        &[("service.stop", Some((&real, a.as_str())), none())],
    );
    let mut m = Linux::new(&p.origin, &targets::secrets(), Lang::En, false);
    let first = m.preview(&p.steps[0]);
    let text = first.effects.iter().map(|e| e.text.en.as_str());
    let text = text.collect::<Vec<_>>().join("\n");
    let stop = |n: &str| {
        let args = ["--user", "stop", n];
        assert!(
            Command::new("systemctl")
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    };
    stop(&c);
    let second = m.preview(&p.steps[0]);
    stop(&a);
    assert!(text.contains(&b) && text.contains(&c), "{text}");
    assert_eq!(first.risk, Risk::High);
    assert_ne!(first.state, second.state, "one less would stop");
}
