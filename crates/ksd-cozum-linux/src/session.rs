//! From a file to a result: the checks before, the run and the measurement
//! after it.

use std::fs::OpenOptions;
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use ksd_cozum::Say;
use ksd_cozum::catalog::Risk;
use ksd_cozum::engine::{self, Approved, Bond, Choice, Machine, OLD, Outcome, Preview, State};
use ksd_cozum::plan::{self, Faults, Plan};
use ksd_cozum::result::{self, Measured, Record};
use ksd_cozum::schema;
use ksd_olcum::journal;
use ksd_olcum::reading::Lang;
use ksd_olcum::route::tailscale;
use ksd_rapor::build::{self, Choice as Contents};
use ksd_rapor::compare::measured;
use ksd_rapor::doc::Kind;
use ksd_rapor::gather::{Progress, Stop, gather};
use ksd_rapor::privacy::{Identity, Scrub};
use ksd_rapor::read::{Old, same_key};
use ksd_rapor::targets;
use ksd_rapor::words::moment;
use ksd_rapor::write;

use crate::diary::{Diary, Entry};
use crate::inspect::{gathered, kept, plan as measurement};
use crate::machine::{Linux, effect};

/// Length of the measurements before and after.
pub const SECONDS: u32 = 10;
/// After this long the measurement before is made again.
const STALE: f64 = 300.0;

#[derive(Clone, Debug, PartialEq)]
pub enum Refused {
    Faults(Faults),
    /// A folder, a pipe or a device.
    NoFile,
    Unreadable(String),
    Cancelled,
    Slept,
}

impl From<Stop> for Refused {
    fn from(s: Stop) -> Self {
        match s {
            Stop::Cancelled => Refused::Cancelled,
            Stop::Slept => Refused::Slept,
        }
    }
}

/// Something about the whole plan. Levels as in [`engine::Effect`].
#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub level: u8,
    pub text: Say,
}

/// How far a run is, for the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Before,
    Step(usize),
    After,
}

pub struct Session {
    pub plan: Plan,
    pub bond: Bond,
    pub notices: Vec<Notice>,
    pub previews: Vec<Preview>,
    linux: Linux,
    diary: Diary,
}

pub struct Run {
    pub outcomes: Vec<Outcome>,
    pub measured: Option<Measured>,
    pub started: u64,
    pub finished: u64,
    pub entry: Entry,
    /// Names of the user's other devices, only to leave them out of the file.
    pub peers: Vec<String>,
}

fn now() -> u64 {
    journal::now() as u64
}

impl Session {
    /// Reads only. Whether the file is a plan is known at once; what it would
    /// do here is known after a measurement.
    pub fn prepare(
        plan: Plan,
        lang: Lang,
        gpu: bool,
        progress: &Progress,
    ) -> Result<Self, Refused> {
        Self::with(plan, lang, gpu, progress, Diary::default())
    }

    pub(crate) fn with(
        plan: Plan,
        lang: Lang,
        gpu: bool,
        progress: &Progress,
        diary: Diary,
    ) -> Result<Self, Refused> {
        let secrets = targets::secrets();
        let bond = Bond::new(&plan.origin, &secrets, now());
        let mut s = Self {
            notices: notices(&plan, &bond, &diary),
            linux: Linux::new(&plan.origin, &secrets, lang, gpu),
            plan,
            bond,
            previews: vec![],
            diary,
        };
        let mut present = None;
        if bond.here {
            let raw = gather(measurement(SECONDS, false, gpu), progress)?;
            s.linux.baseline = kept(&raw, lang, false);
            // The plan may name a problem as either kind of report calls it.
            present = Some([kept(&raw, lang, true), s.linux.baseline.clone()]);
        }
        for step in &s.plan.steps {
            let refused = bond.refuses(step.action);
            let mut p = match refused {
                Some(why) => Preview::blocked(&step.target_name, why),
                None => s.linux.preview(step),
            };
            let missing = present
                .as_ref()
                .is_some_and(|all| !seen(&step.problem, all));
            if p.blocked.is_none() && missing {
                p.effects.insert(
                    0,
                    effect(
                        1,
                        "Bu adımın gidereceği sorun şu anki ölçümde görülmüyor; gerekli olmayabilir.",
                        "The problem this step is about is not seen in the present measurement; it may not be needed.",
                    ),
                );
            }
            s.previews.push(p);
        }
        Ok(s)
    }

    /// Does what was chosen and measures again. Everything the user did not
    /// choose is left out.
    pub fn run(
        &mut self,
        choices: &[Choice],
        stop: &AtomicBool,
        progress: &mut dyn FnMut(Stage),
    ) -> Run {
        let started = now();
        let mut entry = self.diary.begin(&self.plan.sum, &self.plan.title, started);
        let age = |o: &Old| journal::now() - o.created;
        if self.linux.baseline.as_ref().is_none_or(|o| age(o) > STALE) {
            progress(Stage::Before);
            self.linux.baseline = self.look(stop);
        }
        let approved = Approved {
            plan: &self.plan,
            choices,
            previews: &self.previews,
        };
        let outcomes = engine::run(
            &mut self.linux,
            &approved,
            &self.bond,
            stop,
            &mut |note| entry.add(note),
            &mut |n, done| {
                if done.is_none() {
                    progress(Stage::Step(n));
                }
            },
        );
        // Nothing depends on this: the notes of steps that changed nothing
        // are refused when undoing anyway.
        let _ = entry.keep(outcomes.iter().filter_map(|o| o.undo.clone()).collect());
        let touched = |o: &Outcome| matches!(o.state, State::Succeeded | State::Failed { .. });
        let mut both = None;
        if outcomes.iter().any(touched) {
            progress(Stage::After);
            both = (self.linux.baseline.as_ref())
                .zip(self.look(stop))
                .map(|(a, b)| measured(a, &b));
        }
        Run {
            outcomes,
            measured: both,
            started,
            finished: now(),
            entry,
            peers: tailscale().map(|t| t.names).unwrap_or_default(),
        }
    }

    fn look(&self, stop: &AtomicBool) -> Option<Old> {
        let plan = measurement(SECONDS, false, self.linux.gpu);
        let raw = gathered(plan, stop, &Progress::default()).ok()?;
        kept(&raw, self.linux.lang, false)
    }
}

impl Run {
    /// Takes over what was put back meanwhile.
    pub fn took(&mut self, entry: Entry) {
        for u in self.outcomes.iter_mut().filter_map(|o| o.undo.as_mut()) {
            u.done |= entry.notes.iter().any(|n| n.step == u.step && n.done);
        }
        self.entry = entry;
    }

    /// The `.ksdresult` file.
    pub fn result(&self, plan: &Plan, lang: Lang, anonymous: bool) -> Vec<u8> {
        let mut scrub = Scrub::new(anonymous, &Identity::read(self.peers.clone()));
        for line in self.outcomes.iter().flat_map(|o| &o.lines) {
            scrub.learn(&line.en);
        }
        let record = Record {
            version: env!("CARGO_PKG_VERSION"),
            plan,
            started: self.started,
            finished: self.finished,
            outcomes: &self.outcomes,
            measured: self.measured.as_ref(),
            turkish: lang == Lang::Tr,
            anonymous,
        };
        schema::text(&result::write(&record, &mut |s| scrub.clean(s))).into_bytes()
    }
}

impl Entry {
    /// Puts back what a step of this or an earlier run changed.
    pub fn put_back(&mut self, step: &str, stop: &AtomicBool) -> Result<(), Say> {
        let note = self.notes.iter().find(|n| n.step == step && !n.done);
        let note = note.cloned().ok_or_else(crate::machine::already)?;
        crate::undo::run(&note, stop).map_err(|(_, why)| why)?;
        // That it is noted as undone only spares a second try.
        let _ = self.undone(step);
        Ok(())
    }
}

/// An empty key says nothing, so nothing is missing.
fn seen(problem: &str, all: &[Option<Old>; 2]) -> bool {
    let key = same_key(problem);
    let now =
        |i: &ksd_rapor::read::OldItem| i.key == key && (i.state == "now" || i.state == "at-limit");
    key.is_empty() || all.iter().flatten().any(|o| o.items.iter().any(now))
}

fn notices(plan: &Plan, bond: &Bond, diary: &Diary) -> Vec<Notice> {
    let mut out = Vec::new();
    let mut add = |level, tr: String, en: String| {
        out.push(Notice {
            level,
            text: Say::new(tr, en),
        });
    };
    if let Some(why) = bond.refuses(ksd_cozum::catalog::Action::Compare) {
        add(2, why.tr, why.en);
        return out;
    }
    if let Some(why) = bond.refuses(ksd_cozum::catalog::Action::Stop) {
        add(2, why.tr, why.en);
    } else if bond.age > OLD {
        let hours = bond.age / 3600;
        add(
            1,
            format!(
                "Rapor {hours} saatten eski; bilgisayarın durumu o zamandan beri değişmiş olabilir."
            ),
            format!("The report is more than {hours} h old; the computer may have changed since."),
        );
    }
    if !bond.same_boot {
        add(
            1,
            "Bilgisayar rapordan sonra yeniden başlatılmış; süreçlerle ilgili adımlar artık uygulanamaz.".into(),
            "The computer was restarted after the report; steps about processes cannot be used any more.".into(),
        );
    }
    if let Some(at) = diary.applied(&plan.sum) {
        let at = moment(at as f64);
        add(
            1,
            format!("Bu plan daha önce uygulandı: {at}."),
            format!("This plan was applied before: {at}."),
        );
    }
    out
}

/// What an assistant needs to write a plan, from a measurement made now.
pub fn request(lang: Lang, anonymous: bool, progress: &Progress) -> Result<Option<String>, Stop> {
    let raw = gather(measurement(SECONDS, false, true), progress)?;
    let choice = Contents {
        kind: Kind::Problems,
        areas: vec![],
        lang,
        anonymous,
    };
    Ok(write::for_repair(&build::build(&raw, &choice)))
}

/// Reads a plan from the bytes of a file or the clipboard.
pub fn read(data: &[u8]) -> Result<Plan, Refused> {
    plan::from_bytes(data).map_err(Refused::Faults)
}

/// Reads a plan from a file somebody else may have made: only a plain one,
/// and no more of it than a plan can be long.
pub fn load(path: &Path) -> Result<Plan, Refused> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
        .map_err(|e| Refused::Unreadable(e.to_string()))?;
    let plain = file.metadata().is_ok_and(|m| m.is_file());
    if !plain {
        return Err(Refused::NoFile);
    }
    let mut data = Vec::new();
    (file.take(plan::LARGEST as u64 + 1))
        .read_to_end(&mut data)
        .map_err(|e| Refused::Unreadable(e.to_string()))?;
    read(&data)
}

/// The highest risk among the chosen steps.
pub fn risk(previews: &[Preview], choices: &[Choice]) -> Risk {
    let chosen = previews
        .iter()
        .zip(choices)
        .filter(|(_, c)| **c == Choice::Take);
    chosen.map(|(p, _)| p.risk).max().unwrap_or(Risk::None)
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;
