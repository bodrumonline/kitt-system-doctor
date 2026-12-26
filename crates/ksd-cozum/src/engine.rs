//! Carries out what the user approved, one step after the other. What a step
//! does to the computer is behind [`Machine`]; the order, the checks right
//! before each change, the stop after a failure and the note for undoing are
//! the same everywhere.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::Say;
use crate::catalog::{Action, Risk};
use crate::json::{Value, map};
use crate::plan::{Plan, Step};
use crate::seal::{Origin, Secrets};

/// After this the computer is asked again what is going on.
pub const OLD: u64 = 3600;
/// A plan made from an older report may only look, not change.
pub const TOO_OLD: u64 = 24 * 3600;
/// Clocks are set back a little now and then.
const AHEAD: u64 = 300;

/// What ties a plan to this computer, checked before anything else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bond {
    pub here: bool,
    pub same_boot: bool,
    pub age: u64,
    /// The report claims to come from the future.
    pub ahead: bool,
}

impl Bond {
    pub fn new(origin: &Origin, secrets: &Secrets, now: u64) -> Self {
        Self {
            here: origin.is_here(secrets),
            same_boot: origin.is_same_boot(secrets),
            age: now.saturating_sub(origin.created),
            ahead: origin.created > now + AHEAD,
        }
    }

    /// Why this action cannot be run whatever its target looks like now.
    pub fn refuses(&self, action: Action) -> Option<Say> {
        if !self.here {
            return Some(Say::new(
                "Çözüm planı bu bilgisayarın raporundan oluşturulmamış ya da rapor bilgileri değiştirilmiş.",
                "The plan was not made from a report of this computer, or the details of the report were changed.",
            ));
        }
        if self.ahead {
            return Some(Say::new(
                "Raporun tarihi gelecekte; bilgisayarın saati değişmiş olabilir. Yeni bir rapor oluşturun.",
                "The report is dated in the future; the clock may have been changed. Make a new report.",
            ));
        }
        if self.age > TOO_OLD && action.changes() {
            return Some(Say::new(
                "Rapor 24 saatten eski. Değişiklik yapmak için yeni bir rapordan plan hazırlatın.",
                "The report is more than 24 hours old. Have a plan made from a new report to change anything.",
            ));
        }
        None
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Effect {
    /// 0 information, 1 caution, 2 danger, which the user has to accept.
    pub level: u8,
    pub text: Say,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Reversal {
    NotNeeded,
    /// How, and what does not come back.
    Possible(Say),
    Impossible(Say),
}

/// What a step would do now. Everything in it comes from this computer, not
/// from the plan.
#[derive(Clone, Debug, PartialEq)]
pub struct Preview {
    /// The target as it is called here.
    pub target: String,
    pub before: Say,
    pub after: Say,
    /// The command or the call, as it will be made.
    pub command: String,
    pub risk: Risk,
    pub effects: Vec<Effect>,
    pub admin: bool,
    pub reversal: Reversal,
    pub blocked: Option<Say>,
    /// All the change depends on. If it differs right before the change, the
    /// user has approved something else.
    pub state: String,
    /// What the machine needs to put things back.
    pub restore: Option<Value>,
}

impl Preview {
    pub fn blocked(target: impl Into<String>, why: Say) -> Self {
        Self {
            target: target.into(),
            before: Say::default(),
            after: Say::default(),
            command: String::new(),
            risk: Risk::None,
            effects: vec![],
            admin: false,
            reversal: Reversal::NotNeeded,
            blocked: Some(why),
            state: String::new(),
            restore: None,
        }
    }

    pub fn dangerous(&self) -> bool {
        self.effects.iter().any(|e| e.level > 1)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    Failed,
    /// The user did not give the administrator's permission.
    Declined,
    Cancelled,
}

pub type Did = Result<Vec<Say>, (Trouble, Say)>;

/// One operating system.
pub trait Machine {
    /// Looks the target up again and says what the step would do. Reads only.
    fn preview(&mut self, step: &Step) -> Preview;
    /// Does it and checks that it took effect. Lines for the result.
    fn apply(&mut self, step: &Step, seen: &Preview, stop: &AtomicBool) -> Did;
    /// How things are after a change that went well. May add to the note what
    /// is only known now, or drop it when there is nothing to put back.
    fn settled(&mut self, _step: &Step, seen: &Preview, _note: &mut Option<Undo>) -> Say {
        seen.after.clone()
    }
    /// Puts back what `restore` describes, unless somebody changed it since.
    fn undo(&mut self, note: &Undo, stop: &AtomicBool) -> Did;
}

/// Written down before a change, so that it can be undone even after a crash.
#[derive(Clone, Debug, PartialEq)]
pub struct Undo {
    pub step: String,
    pub action: String,
    pub target: String,
    pub restore: Value,
    pub done: bool,
}

impl Undo {
    pub fn value(&self) -> Value {
        map([
            ("step", self.step.as_str().into()),
            ("action", self.action.as_str().into()),
            ("target", self.target.as_str().into()),
            ("restore", self.restore.clone()),
            ("undone", self.done.into()),
        ])
    }

    pub fn from(v: &Value) -> Option<Self> {
        Some(Self {
            step: v.get("step").text().into(),
            action: v.get("action").text().into(),
            target: v.get("target").text().into(),
            restore: Some(v.get("restore").clone()).filter(|r| *r != Value::Null)?,
            done: v.get("undone").flag()?,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Choice {
    /// Not decided: treated as "not now".
    #[default]
    Open,
    Take,
    Refuse,
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Succeeded,
    /// Whether something was changed all the same.
    Failed {
        partly: bool,
    },
    Skipped,
    /// The user said no.
    Rejected,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub state: State,
    pub why: Say,
    pub lines: Vec<Say>,
    /// As it was right before and right after.
    pub seen: Option<Preview>,
    pub now: Say,
    pub undo: Option<Undo>,
}

impl Outcome {
    fn not_run(state: State, why: Say, seen: Option<Preview>) -> Self {
        Self {
            state,
            why,
            lines: vec![],
            seen,
            now: Say::default(),
            undo: None,
        }
    }
}

pub struct Approved<'a> {
    pub plan: &'a Plan,
    pub choices: &'a [Choice],
    /// What the user saw and agreed to, for every step.
    pub previews: &'a [Preview],
}

/// Runs the chosen steps in the order of the plan. `note` has to have the undo
/// information safely stored when it returns; without it nothing is changed.
pub fn run(
    machine: &mut dyn Machine,
    approved: &Approved,
    bond: &Bond,
    stop: &AtomicBool,
    note: &mut dyn FnMut(&Undo) -> Result<(), Say>,
    progress: &mut dyn FnMut(usize, Option<&Outcome>),
) -> Vec<Outcome> {
    let mut all: Vec<Outcome> = Vec::new();
    let mut cancelled = false;
    for (n, step) in approved.plan.steps.iter().enumerate() {
        progress(n, None);
        cancelled |= stop.load(Ordering::Relaxed);
        let done = one(
            machine, approved, bond, n, step, &all, cancelled, stop, note,
        );
        progress(n, Some(&done));
        all.push(done);
    }
    all
}

#[expect(clippy::too_many_arguments, reason = "the body of the loop above")]
fn one(
    machine: &mut dyn Machine,
    approved: &Approved,
    bond: &Bond,
    n: usize,
    step: &Step,
    earlier: &[Outcome],
    cancelled: bool,
    stop: &AtomicBool,
    note: &mut dyn FnMut(&Undo) -> Result<(), Say>,
) -> Outcome {
    let agreed = approved.previews.get(n).cloned();
    let skip = |why: Say| Outcome::not_run(State::Skipped, why, agreed.clone());
    match approved.choices.get(n).copied().unwrap_or_default() {
        Choice::Refuse => {
            let why = Say::new("Kullanıcı reddetti.", "Rejected by the user.");
            return Outcome::not_run(State::Rejected, why, agreed);
        }
        Choice::Open => return skip(Say::new("Seçilmedi.", "Not selected.")),
        Choice::Take => {}
    }
    if cancelled {
        return skip(Say::new(
            "Kullanıcı uygulamayı durdurdu.",
            "The user stopped the run.",
        ));
    }
    if let Some(d) = (step.after.iter()).find(|d| earlier[**d].state != State::Succeeded) {
        let id = &approved.plan.steps[*d].id;
        return skip(Say::new(
            format!("Bağlı olduğu \"{id}\" adımı başarıyla tamamlanmadı."),
            format!("Step \"{id}\", which it depends on, did not succeed."),
        ));
    }
    if let Some(why) = bond.refuses(step.action) {
        return skip(why);
    }
    let Some(agreed) = &agreed else {
        return skip(Say::new("Önizlenmedi.", "It was not previewed."));
    };
    let seen = machine.preview(step);
    if let Some(why) = seen.blocked.clone() {
        return Outcome::not_run(State::Skipped, why, Some(seen));
    }
    if seen.state != agreed.state || seen.command != agreed.command || seen.risk > agreed.risk {
        let why = Say::new(
            "Durum onaydan sonra değişti; onaylanan işlem artık bu değil. Planı yeniden denetleyin.",
            "Things changed after the approval; this is no longer what was approved. Check the plan again.",
        );
        return Outcome::not_run(State::Skipped, why, Some(seen));
    }
    let mut undo = seen.restore.clone().map(|restore| Undo {
        step: step.id.clone(),
        action: step.action.id().into(),
        target: seen.target.clone(),
        restore,
        done: false,
    });
    if let Some(u) = &undo
        && let Err(why) = note(u)
    {
        let failed = State::Failed { partly: false };
        return Outcome::not_run(failed, why, Some(seen));
    }
    let did = machine.apply(step, &seen, stop);
    let (now, changed) = if !step.action.changes() {
        (Say::default(), false)
    } else if did.is_ok() {
        // The machine has checked that it took effect.
        (machine.settled(step, &seen, &mut undo), true)
    } else {
        let later = machine.preview(step);
        (later.before, later.state != seen.state)
    };
    let (state, why, lines) = match did {
        Ok(lines) => (State::Succeeded, Say::default(), lines),
        Err((Trouble::Failed, why)) => (State::Failed { partly: changed }, why, vec![]),
        Err((_, why)) if changed => (State::Failed { partly: true }, why, vec![]),
        Err((_, why)) => (State::Skipped, why, vec![]),
    };
    let undo = undo.filter(|_| changed);
    Outcome {
        state,
        why,
        lines,
        seen: Some(seen),
        now,
        undo,
    }
}

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;
