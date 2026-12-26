use super::*;
use crate::catalog::Risk;
use crate::engine::{Effect, Preview, Undo};
use crate::json::parse;
use crate::plan::from_bytes;
use crate::schema::{self, EXAMPLE};
use crate::schema_check::valid;

fn outcome(state: State, undo: bool) -> Outcome {
    Outcome {
        state,
        why: Say::new("neden", "reason of alice"),
        lines: vec![Say::new("satır", "line")],
        seen: Some(Preview {
            target: "demo-indexer.service".into(),
            before: Say::same("100"),
            after: Say::same("50"),
            command: "systemctl --user set-property".into(),
            risk: Risk::Low,
            effects: vec![Effect {
                level: 0,
                text: Say::default(),
            }],
            admin: false,
            reversal: Reversal::Possible(Say::new("geri", "back")),
            blocked: None,
            state: "100".into(),
            restore: Some(Value::Null),
        }),
        now: Say::same("50"),
        undo: undo.then(|| Undo {
            step: "1".into(),
            action: "x".into(),
            target: "y".into(),
            restore: 1.0.into(),
            done: false,
        }),
    }
}

#[test]
fn the_file_tells_what_happened_and_fits_its_schema() {
    let plan = from_bytes(EXAMPLE.as_bytes()).unwrap();
    let outcomes = [
        outcome(State::Succeeded, false),
        outcome(State::Succeeded, true),
        outcome(State::Failed { partly: true }, true),
        outcome(State::Rejected, false),
    ];
    let problem = |key: &str, fate| Problem {
        key: key.into(),
        title: "alice waits".into(),
        fate,
    };
    let measured = Measured {
        seconds: 10,
        metrics: vec![Metric {
            key: "cpu.load".into(),
            label: "Processor".into(),
            unit: "percent".into(),
            before: Some(80.0),
            after: None,
        }],
        problems: vec![problem("a", Fate::Gone), problem("b", Fate::Continuing)],
    };
    let record = Record {
        version: "1",
        plan: &plan,
        started: 10,
        finished: 20,
        outcomes: &outcomes,
        measured: Some(&measured),
        turkish: false,
        anonymous: true,
    };
    let v = write(&record, &mut |s| s.replace("alice", "[user-1]"));
    let root = parse(schema::RESULT).unwrap();
    assert!(valid(&root, &root, &v));
    let bare = Record {
        measured: None,
        ..record
    };
    let without = write(&bare, &mut |s| s.into());
    assert!(valid(&root, &root, &without));

    let counts = v.get("counts");
    let count = |k| counts.get(k).number().unwrap();
    assert_eq!(
        ["succeeded", "failed", "skipped", "rejected"].map(count),
        [2.0, 1.0, 0.0, 1.0]
    );
    let steps = v.get("steps").list();
    let undo: Vec<_> = steps.iter().map(|s| s.get("undo").text()).collect();
    assert_eq!(undo, ["not_needed", "available", "available", "not_needed"]);
    let m = v.get("measurements");
    assert_eq!(*m.get("metrics").list()[0].get("after"), Value::Null);
    assert_eq!(m.get("problems").get("gone").list().len(), 1);
    assert!(!schema::text(&v).contains("alice"));
    assert!(v.get("note").text().contains("does not mean"));
}
