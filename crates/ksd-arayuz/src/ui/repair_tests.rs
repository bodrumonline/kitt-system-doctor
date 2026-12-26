use ksd_cozum::catalog::Risk;
use ksd_cozum::engine::{self, Outcome, Undo};
use ksd_cozum::result::{Measured, Metric};
use ksd_cozum::schema::EXAMPLE;

use super::*;

/// The example belongs to an invented computer, so nothing is measured.
fn loaded() -> State {
    let plan = read(EXAMPLE.as_bytes()).unwrap();
    let s = Session::prepare(plan, Lang::En, false, &Progress::default()).unwrap();
    State {
        checked: Some(Box::new(Checked::new(s))),
        ..State::default()
    }
}

fn free(risk: Risk, level: u8) -> Preview {
    Preview {
        target: "demo-indexer.service".into(),
        before: Say::same("a"),
        after: Say::same("b"),
        command: "systemctl --user demo".into(),
        risk,
        effects: vec![engine::Effect {
            level,
            text: Say::same("effect"),
        }],
        admin: true,
        reversal: Reversal::Impossible(Say::same("gone for good")),
        blocked: None,
        state: String::new(),
        restore: None,
    }
}

fn usable() -> State {
    let mut s = loaded();
    let c = s.checked.as_mut().unwrap();
    c.previews = vec![
        free(Risk::Low, 0),
        free(Risk::High, 2),
        free(Risk::Medium, 1),
        free(Risk::None, 0),
    ];
    s
}

#[test]
fn nothing_of_a_foreign_plan_can_be_chosen() {
    let mut s = loaded();
    assert_eq!(phase(&s), 3);
    s.choose(0, Choice::Take);
    s.choose_all();
    let c = s.checked.as_ref().unwrap();
    assert!(c.choices.iter().all(|x| *x == Choice::Open));
    assert!(s.order().is_none());
    assert!(steps(c, false).iter().all(|x| !x.blocked.is_empty()));
}

#[test]
fn loading_chooses_nothing_and_only_chosen_steps_are_asked_for() {
    let mut s = usable();
    assert!(s.order().is_none(), "nothing is chosen from the start");
    s.choose(1, Choice::Take);
    s.choose(2, Choice::Refuse);
    let (order, all) = s.order().unwrap();
    assert_eq!(order.command(), "systemctl --user demo");
    assert!(all.iter().any(|e| e.level == 2), "it has to be ticked");
    assert!(all.iter().all(|e| !e.text.starts_with("3.")));
    assert!(all.iter().any(|e| e.text.contains("gone for good")));
    s.choose(1, Choice::Take);
    assert!(s.order().is_none(), "a second click takes it back");
}

#[test]
fn a_risk_the_plan_plays_down_is_pointed_out() {
    let s = usable();
    let rows = steps(s.checked.as_ref().unwrap(), false);
    use slint::Model;
    // The example calls the second step low, the program high.
    assert_eq!(rows[1].risk_level, Risk::High as i32);
    assert_eq!(rows[1].effects.row_count(), 2);
    assert_eq!(rows[0].effects.row_count(), 2, "none against low");
    assert_eq!(rows[3].effects.row_count(), 1);
}

#[test]
fn nothing_can_be_changed_or_loaded_while_a_plan_runs() {
    let mut s = usable();
    s.choose(0, Choice::Take);
    s.started();
    s.choose(1, Choice::Take);
    s.close();
    s.open("/no/such/file", false);
    assert!(s.checking.is_none() && s.order().is_none());
    assert_eq!(phase(&s), 4);
    assert_eq!(s.checked.as_ref().unwrap().choices[1], Choice::Open);
}

fn finished() -> Run {
    let outcome = |state, undo: bool| Outcome {
        state,
        why: Say::default(),
        lines: vec![],
        seen: None,
        now: Say::default(),
        undo: undo.then(|| Undo {
            step: if undo { "priority" } else { "" }.into(),
            action: "x".into(),
            target: "demo".into(),
            restore: "x".into(),
            done: false,
        }),
    };
    let metric = |id: &str, before| Metric {
        key: id.into(),
        label: id.into(),
        unit: "percent".into(),
        before,
        after: None,
    };
    let sum = read(EXAMPLE.as_bytes()).unwrap().sum;
    let mut entry = Diary::default().begin(&sum, "Demo", 7);
    let outcomes = vec![
        outcome(Fate::Succeeded, false),
        outcome(Fate::Failed { partly: true }, true),
        outcome(Fate::Skipped, false),
        outcome(Fate::Rejected, false),
    ];
    entry.notes = outcomes.iter().filter_map(|o| o.undo.clone()).collect();
    Run {
        outcomes,
        measured: Some(Measured {
            seconds: 10,
            metrics: vec![metric("a", Some(1.0)), metric("b", None)],
            problems: vec![],
        }),
        started: 7,
        finished: 8,
        entry,
        peers: vec![],
    }
}

#[test]
fn what_changed_can_be_put_back_once() {
    let mut s = usable();
    s.started();
    s.ended(Some(finished()));
    assert_eq!(phase(&s), 5);
    assert!(s.undo_here(Some(0)).is_none());
    let (mut entry, steps) = s.undo_here(None).unwrap();
    assert_eq!(steps, ["priority"]);
    entry.notes[0].done = true;
    s.took(entry);
    assert!(s.undo_here(None).is_none());
}

#[test]
fn an_unmeasured_value_is_not_shown_as_a_number() {
    let run = finished();
    let all = values(&run);
    assert_eq!(all.len(), 1);
    assert!(all[0].first.contains('1') && !all[0].second.contains('0'));
    let run = Run {
        measured: None,
        ..run
    };
    assert_eq!(problems(&run)[0].0, 1, "unknown is not solved");
}

#[test]
fn results_are_never_shown_under_another_plan() {
    let mut s = usable();
    s.started();
    let mut run = finished();
    run.entry.sum = "of another file".into();
    s.ended(Some(run));
    assert!(s.checked.as_ref().unwrap().run.is_none());
}
