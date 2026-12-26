//! Writes a `.ksdresult` file: what was done, and what the measurements before
//! and after say. That a command worked and that a problem is gone are two
//! different things, so they are two different parts.

use crate::Say;
use crate::engine::{Outcome, Reversal, State};
use crate::json::{Value, map};
use crate::plan::Plan;
use crate::{FORMAT, RESULT};

#[derive(Clone, Debug, PartialEq)]
pub struct Metric {
    pub key: String,
    pub label: String,
    pub unit: String,
    pub before: Option<f64>,
    pub after: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fate {
    /// Not seen in the second measurement.
    Gone,
    Continuing,
    New,
    /// One of the two measurements did not look for it.
    Undecided,
}

impl Fate {
    pub const ALL: [Fate; 4] = [Fate::Gone, Fate::Continuing, Fate::New, Fate::Undecided];

    pub fn id(self) -> &'static str {
        match self {
            Fate::Gone => "gone",
            Fate::Continuing => "continuing",
            Fate::New => "new",
            Fate::Undecided => "undecided",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub key: String,
    pub title: String,
    pub fate: Fate,
}

/// Two measurements of the same kind and length.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Measured {
    pub seconds: u32,
    pub metrics: Vec<Metric>,
    pub problems: Vec<Problem>,
}

pub struct Record<'a> {
    pub version: &'a str,
    pub plan: &'a Plan,
    pub started: u64,
    pub finished: u64,
    pub outcomes: &'a [Outcome],
    /// `None` when the second measurement is missing.
    pub measured: Option<&'a Measured>,
    pub turkish: bool,
    pub anonymous: bool,
}

pub fn state_id(s: &State) -> &'static str {
    match s {
        State::Succeeded => "succeeded",
        State::Failed { .. } => "failed",
        State::Skipped => "skipped",
        State::Rejected => "rejected",
    }
}

pub fn caution() -> Say {
    Say::new(
        "Bir işlemin başarıyla uygulanması, sorunun çözüldüğü anlamına gelmez. Bunu yalnızca önceki ve sonraki ölçümler gösterebilir; ikinci ölçümde görülmeyen bir sorun da yeniden ortaya çıkabilir.",
        "That a step was carried out does not mean that the problem is solved. Only the measurements before and after can show that, and a problem missing in the second one may still come back.",
    )
}

/// Every text goes through `clean` on its way into the file.
pub fn write(r: &Record, clean: &mut dyn FnMut(&str) -> String) -> Value {
    let mut say = |s: &Say| -> Value { clean(s.get(r.turkish)).as_str().into() };
    let mut steps = Vec::new();
    let mut counts = [0u32; 4];
    for (s, o) in r.plan.steps.iter().zip(r.outcomes) {
        counts[match o.state {
            State::Succeeded => 0,
            State::Failed { .. } => 1,
            State::Skipped => 2,
            State::Rejected => 3,
        }] += 1;
        let changes = s.action.changes();
        let undo = match (&o.undo, o.seen.as_ref().map(|p| &p.reversal)) {
            (Some(u), _) if u.done => ("undone", Say::default()),
            (Some(_), Some(Reversal::Possible(how))) => ("available", how.clone()),
            (Some(_), _) => ("available", Say::default()),
            (None, Some(Reversal::Impossible(why))) if o.state == State::Succeeded => {
                ("impossible", why.clone())
            }
            _ => ("not_needed", Say::default()),
        };
        let mut all = vec![
            ("id".to_string(), say(&Say::same(&s.id))),
            ("action".into(), s.action.id().into()),
            ("title".into(), say(&s.action.title())),
            ("parameters".into(), s.action.params()),
        ];
        let mut add = |k: &str, v: Value| all.push((k.to_string(), v));
        if let Some((_, id)) = &s.target {
            add("target", id.as_str().into());
            let real = o.seen.as_ref().map(|p| p.target.as_str());
            let name = real.filter(|t| !t.is_empty()).unwrap_or(&s.target_name);
            add("target_name", say(&Say::same(name)));
        }
        add("state", state_id(&o.state).into());
        if o.why != Say::default() {
            add("reason", say(&o.why));
        }
        if let State::Failed { partly } = o.state {
            add("changed_all_the_same", partly.into());
        }
        if let Some(p) = &o.seen {
            add("risk", p.risk.id().into());
            add("administrator", p.admin.into());
            if changes && o.now != Say::default() {
                add("before", say(&p.before));
                add("after", say(&o.now));
                add("command", say(&Say::same(&p.command)));
            }
        }
        if !o.lines.is_empty() {
            add(
                "findings",
                Value::List(o.lines.iter().map(&mut say).collect()),
            );
        }
        add("undo", undo.0.into());
        if undo.1 != Say::default() {
            add("undo_note", say(&undo.1));
        }
        steps.push(Value::Map(all));
    }
    let [succeeded, failed, skipped, rejected] = counts.map(|c| Value::from(f64::from(c)));
    let measured = r.measured.map(|m| {
        let metrics = m.metrics.iter().map(|x| {
            map([
                ("key", say(&Say::same(&x.key))),
                ("label", say(&Say::same(&x.label))),
                ("unit", x.unit.as_str().into()),
                ("before", x.before.into()),
                ("after", x.after.into()),
            ])
        });
        let metrics = Value::List(metrics.collect());
        let problems = Fate::ALL.map(|f| {
            let of = m.problems.iter().filter(|p| p.fate == f).map(|p| {
                map([
                    ("key", say(&Say::same(&p.key))),
                    ("title", say(&Say::same(&p.title))),
                ])
            });
            (f.id(), Value::List(of.collect()))
        });
        map([
            ("seconds", f64::from(m.seconds).into()),
            ("metrics", metrics),
            ("problems", map(problems)),
        ])
    });
    let time = |t: u64| Value::from(t as f64);
    let title = say(&Say::same(&r.plan.title));
    map([
        ("format", RESULT.into()),
        ("format_version", f64::from(FORMAT).into()),
        ("program_version", r.version.into()),
        ("language", if r.turkish { "tr" } else { "en" }.into()),
        ("anonymous", r.anonymous.into()),
        ("origin", r.plan.origin.value()),
        (
            "plan",
            map([("title", title), ("sha256", r.plan.sum.as_str().into())]),
        ),
        ("started_unix", time(r.started)),
        ("finished_unix", time(r.finished)),
        (
            "counts",
            map([
                ("succeeded", succeeded),
                ("failed", failed),
                ("skipped", skipped),
                ("rejected", rejected),
            ]),
        ),
        ("steps", Value::List(steps)),
        ("measurements", measured.unwrap_or(Value::Null)),
        ("note", caution().get(r.turkish).into()),
    ])
}

#[cfg(test)]
#[path = "result_tests.rs"]
mod tests;
