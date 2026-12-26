use std::collections::HashMap;

use super::*;
use crate::plan::from_bytes;
use crate::schema::EXAMPLE;

/// A computer with one value per service.
#[derive(Default)]
struct Fake {
    values: HashMap<String, String>,
    /// Troubles by action, and whether the value changes all the same.
    trouble: HashMap<&'static str, (Trouble, bool)>,
    /// The value changes on its own right after this many previews.
    drifts: Option<usize>,
    looks: usize,
    applied: Vec<&'static str>,
    /// The change was over at once, so there is nothing to put back.
    fleeting: bool,
}

impl Machine for Fake {
    fn preview(&mut self, step: &Step) -> Preview {
        self.looks += 1;
        if self.drifts == Some(self.looks) {
            self.values.insert(step.action.id().into(), "other".into());
        }
        let id = step.action.id();
        let now = self.values.get(id).cloned().unwrap_or("old".into());
        Preview {
            target: "demo".into(),
            before: Say::same(&now),
            after: Say::same("new"),
            command: format!("set {id} new"),
            risk: step.action.risk(),
            effects: vec![],
            admin: false,
            reversal: Reversal::Possible(Say::default()),
            blocked: (now == "gone").then(|| Say::same("gone")),
            restore: step.action.changes().then(|| now.as_str().into()),
            state: now,
        }
    }

    fn apply(&mut self, step: &Step, _: &Preview, stop: &AtomicBool) -> Did {
        let id = step.action.id();
        self.applied.push(id);
        let trouble = self.trouble.get(id).copied();
        if step.action.changes() && trouble.is_none_or(|t| t.1) {
            self.values.insert(id.into(), "new".into());
        }
        match trouble {
            Some((t, _)) => {
                if t == Trouble::Cancelled {
                    stop.store(true, Ordering::Relaxed);
                }
                Err((t, Say::same("no")))
            }
            None => Ok(vec![Say::same("ok")]),
        }
    }

    fn settled(&mut self, _: &Step, seen: &Preview, note: &mut Option<Undo>) -> Say {
        if self.fleeting {
            *note = None;
            return Say::same("over");
        }
        seen.after.clone()
    }

    fn undo(&mut self, note: &Undo, _: &AtomicBool) -> Did {
        let old = note.restore.text().to_string();
        self.values.insert(note.action.clone(), old);
        Ok(vec![])
    }
}

const GOOD: Bond = Bond {
    here: true,
    same_boot: true,
    age: 60,
    ahead: false,
};

fn example() -> Plan {
    from_bytes(EXAMPLE.as_bytes()).unwrap()
}

/// Looks, takes `choices` and runs; gives back the notes too.
fn go(m: &mut Fake, choices: &[Choice], bond: Bond) -> (Vec<Outcome>, Vec<Undo>) {
    let plan = example();
    let previews: Vec<_> = plan.steps.iter().map(|s| m.preview(s)).collect();
    let approved = Approved {
        plan: &plan,
        choices,
        previews: &previews,
    };
    let mut notes = Vec::new();
    let all = run(
        m,
        &approved,
        &bond,
        &AtomicBool::new(false),
        &mut |u| {
            notes.push(u.clone());
            Ok(())
        },
        &mut |_, _| {},
    );
    (all, notes)
}

fn states(all: &[Outcome]) -> Vec<&'static str> {
    all.iter()
        .map(|o| crate::result::state_id(&o.state))
        .collect()
}

const ALL: [Choice; 4] = [Choice::Take; 4];

#[test]
fn steps_run_in_order_and_leave_a_way_back() {
    let mut m = Fake::default();
    let (all, notes) = go(&mut m, &ALL, GOOD);
    assert_eq!(states(&all), ["succeeded"; 4]);
    let order = [
        "service.inspect",
        "application.cpu_priority",
        "service.limits",
        "system.compare",
    ];
    assert_eq!(m.applied, order);
    assert_eq!(notes.len(), 2, "looking needs no way back");
    assert_eq!(all[1].undo.as_ref(), Some(&notes[0]));
    assert_eq!(
        (all[1].now.en.as_str(), all[0].undo.is_none()),
        ("new", true)
    );
    m.undo(&notes[0], &AtomicBool::new(false)).unwrap();
    assert_eq!(m.values["application.cpu_priority"], "old");
}

#[test]
fn nothing_runs_without_a_yes() {
    let mut m = Fake::default();
    let (all, notes) = go(&mut m, &[], GOOD);
    assert_eq!(states(&all), ["skipped"; 4]);
    let choices = [Choice::Refuse, Choice::Open, Choice::Open, Choice::Take];
    let (all, _) = go(&mut m, &choices, GOOD);
    assert_eq!(
        states(&all),
        ["rejected", "skipped", "skipped", "succeeded"]
    );
    assert_eq!(m.applied, ["system.compare"]);
    assert!(notes.is_empty() && m.values.is_empty());
}

#[test]
fn a_failure_stops_what_depends_on_it() {
    let mut m = Fake::default();
    (m.trouble).insert("application.cpu_priority", (Trouble::Failed, false));
    let (all, _) = go(&mut m, &ALL, GOOD);
    assert_eq!(
        states(&all),
        ["succeeded", "failed", "skipped", "succeeded"]
    );
    assert_eq!(all[1].state, State::Failed { partly: false });
    assert!(all[1].undo.is_none() && all[2].why.en.contains("\"priority\""));
}

#[test]
fn a_change_that_failed_halfway_can_be_undone() {
    let mut m = Fake::default();
    m.trouble.insert("service.limits", (Trouble::Failed, true));
    let (all, _) = go(&mut m, &ALL, GOOD);
    assert_eq!(all[2].state, State::Failed { partly: true });
    let undo = all[2].undo.as_ref().unwrap();
    m.undo(undo, &AtomicBool::new(false)).unwrap();
    assert_eq!(m.values["service.limits"], "old");
}

#[test]
fn a_password_that_was_not_given_changes_nothing() {
    let mut m = Fake::default();
    m.trouble
        .insert("service.limits", (Trouble::Declined, false));
    let (all, _) = go(&mut m, &ALL, GOOD);
    assert_eq!(states(&all)[2], "skipped");
    assert!(all[2].undo.is_none() && all[2].why.en == "no");
}

#[test]
fn a_cancelled_run_starts_nothing_more() {
    let mut m = Fake::default();
    (m.trouble).insert("application.cpu_priority", (Trouble::Cancelled, false));
    let (all, _) = go(&mut m, &ALL, GOOD);
    assert_eq!(states(&all), ["succeeded", "skipped", "skipped", "skipped"]);
    assert_eq!(m.applied.len(), 2);
}

#[test]
fn what_changed_after_the_approval_is_not_run() {
    // Four looks for the user; the sixth is right before the second step.
    let mut m = Fake {
        drifts: Some(6),
        ..Fake::default()
    };
    (m.values).insert("service.inspect".into(), "old".into());
    let (all, notes) = go(&mut m, &ALL, GOOD);
    assert_eq!(states(&all)[1..3], ["skipped", "skipped"]);
    assert!(all[1].why.en.contains("after the approval"));
    assert!(notes.is_empty() && !m.applied.contains(&"application.cpu_priority"));
}

#[test]
fn a_target_that_is_gone_is_left_alone() {
    let mut m = Fake::default();
    (m.values).insert("application.cpu_priority".into(), "gone".into());
    let (all, _) = go(&mut m, &ALL, GOOD);
    assert_eq!(states(&all)[1], "skipped");
    assert_eq!(all[1].why.en, "gone");
}

#[test]
fn without_a_note_nothing_is_changed() {
    let mut m = Fake::default();
    let plan = example();
    let previews: Vec<_> = plan.steps.iter().map(|s| m.preview(s)).collect();
    let all = run(
        &mut m,
        &Approved {
            plan: &plan,
            choices: &ALL,
            previews: &previews,
        },
        &GOOD,
        &AtomicBool::new(false),
        &mut |_| Err(Say::same("disk full")),
        &mut |_, _| {},
    );
    assert_eq!(states(&all)[1], "failed");
    assert!(m.values.is_empty());
}

#[test]
fn the_report_decides_what_may_run() {
    let refused = |b: Bond| {
        let mut m = Fake::default();
        states(&go(&mut m, &ALL, b).0)
    };
    let foreign = Bond {
        here: false,
        ..GOOD
    };
    assert_eq!(refused(foreign), ["skipped"; 4]);
    let ahead = Bond {
        ahead: true,
        ..GOOD
    };
    assert_eq!(refused(ahead), ["skipped"; 4]);
    let old = Bond {
        age: TOO_OLD + 1,
        ..GOOD
    };
    assert_eq!(
        refused(old),
        ["succeeded", "skipped", "skipped", "succeeded"]
    );
    let secrets = Secrets {
        computer: "a".into(),
        boot: "b".into(),
    };
    let o = Origin::new(&secrets, [0; 16], 1000);
    let at = |now| Bond::new(&o, &secrets, now);
    assert_eq!(
        (at(1060).age, at(1060).here, at(900).ahead),
        (60, true, false)
    );
    assert!(at(600).ahead);
}

#[test]
fn notes_survive_a_file() {
    let u = Undo {
        step: "1".into(),
        action: "service.limits".into(),
        target: "demo".into(),
        restore: map([("cpu", Value::Null)]),
        done: false,
    };
    assert_eq!(Undo::from(&u.value()), Some(u));
    assert_eq!(Undo::from(&Value::Null), None);
}

#[test]
fn a_result_tells_what_was_read_and_not_what_was_wanted() {
    let mut m = Fake {
        fleeting: true,
        ..Fake::default()
    };
    let (all, _) = go(&mut m, &ALL, GOOD);
    assert_eq!(states(&all), ["succeeded"; 4]);
    assert_eq!(all[1].now.en, "over");
    assert!(all[1].undo.is_none());
}
