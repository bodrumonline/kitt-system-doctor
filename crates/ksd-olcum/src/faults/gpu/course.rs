//! What happened to one card, from the signals of its driver in their order.
//! How often it hung, how often work ran out of time, what was reset and how it
//! ended are counted apart; none is concluded from another.

use super::super::limits::{AT_ONCE, RELATED, TOGETHER};
use super::super::{Class, Outcome};
use super::{Sign, Signal, Stage};

/// Acts kept for one fault: the first and the newest ones.
const ACTS: usize = 400;

/// One thing the driver told of the card. How it ended is `None` when the log
/// does not say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deed {
    Timeout,
    /// Work that ended after all.
    Late,
    Lost,
    Engine(Option<bool>),
    Full(Option<bool>),
    /// What the driver says of the card without naming an attempt.
    Stated(bool),
}

impl Deed {
    pub fn hangs(self) -> bool {
        matches!(self, Deed::Timeout | Deed::Late | Deed::Lost)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Act {
    /// Seconds since 1970 and since the start.
    pub at: f64,
    pub up: f64,
    /// Which event of the fault it belongs to, counted from 0.
    pub event: usize,
    pub deed: Deed,
    /// Ring, engine or part of the chip.
    pub unit: String,
    /// Whose work it was.
    pub program: Option<(String, u32)>,
}

/// Attempts to reset, by how they ended. One without an answer in the log is
/// neither a success nor a failure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Resets {
    pub worked: usize,
    pub failed: usize,
    pub open: usize,
}

impl Resets {
    pub fn all(self) -> usize {
        self.worked + self.failed + self.open
    }

    fn add(&mut self, o: Resets) {
        self.worked += o.worked;
        self.failed += o.failed;
        self.open += o.open;
    }

    fn of(&mut self, worked: bool) -> &mut usize {
        if worked {
            &mut self.worked
        } else {
            &mut self.failed
        }
    }
}

/// What decided how the last event ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Means {
    /// The work ended late, nothing was reset.
    Itself,
    Engine,
    Full,
    /// The driver says how the card is, not what was tried.
    Stated,
}

/// The faults of one card within one start.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Course {
    /// Times the card hung or was lost, however many timeouts each had.
    pub events: usize,
    /// Records that work did not end in time.
    pub timeouts: usize,
    /// Resets of one ring or engine.
    pub engine: Resets,
    /// Resets of the whole chip.
    pub full: Resets,
    /// Messages about work a reset threw away.
    pub after: usize,
    /// Of the last event; `None` when the log does not say how it ended.
    pub means: Option<Means>,
    /// In the last event the reset of an engine failed before the chip's.
    pub engine_first: bool,
    /// Programs whose work hung, each once. That does not make them the cause.
    pub programs: Vec<(String, u32)>,
    /// What happened, in order.
    pub acts: Vec<Act>,
}

impl Course {
    /// `at` gives the clock of a record.
    pub fn new<'e>(events: impl Iterator<Item = &'e Event>, at: impl Fn(usize) -> f64) -> Self {
        let mut out = Self::default();
        for (event, e) in events.enumerate() {
            out.acts.extend(e.acts.iter().map(|(record, a)| Act {
                at: at(*record),
                event,
                ..a.clone()
            }));
            out.events += usize::from(e.hang.is_some());
            out.timeouts += e.timeouts;
            out.engine.add(e.engine);
            out.full.add(e.full);
            out.after += e.after;
            if e.tells {
                (out.means, out.engine_first) = (e.means, e.engine_first);
            }
            for p in &e.programs {
                if !out.programs.contains(p) {
                    out.programs.push(p.clone());
                }
            }
        }
        if out.acts.len() > ACTS {
            out.acts.drain(ACTS / 2..out.acts.len() - ACTS / 2);
        }
        out
    }

    /// It took more than one clean attempt.
    pub fn rough(&self) -> bool {
        self.engine.failed + self.full.failed > 0
    }

    /// Names alone, each once.
    pub fn names(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for (n, _) in &self.programs {
            if !out.contains(&n.as_str()) {
                out.push(n);
            }
        }
        out
    }
}

/// A signal with its place in the log.
pub struct Mark<'a> {
    pub record: usize,
    /// Seconds since the start.
    pub up: f64,
    pub sign: Sign<'a>,
}

/// One hang with everything that answers it, or resets without a hang.
#[derive(Debug)]
pub struct Event {
    /// Record of the first hang.
    pub hang: Option<usize>,
    /// Of the first and the last signal, in seconds since the start.
    pub up: (f64, f64),
    pub outcome: Outcome,
    /// The record that decided it.
    pub told: usize,
    pub timeouts: usize,
    pub engine: Resets,
    pub full: Resets,
    pub after: usize,
    pub means: Option<Means>,
    pub engine_first: bool,
    pub programs: Vec<(String, u32)>,
    /// How the last reset of the whole chip ended.
    pub chip: Option<Outcome>,
    /// The log says how the card fared; otherwise there are only errors.
    pub tells: bool,
    /// All records of it.
    pub records: Vec<usize>,
    /// Records that mean something else after what came before them, and the
    /// kind of fault they belong to.
    pub follows: Vec<(usize, Class)>,
    /// With the record each was told by.
    pub acts: Vec<(usize, Act)>,
}

/// `marks` are of one card within one start, in order.
pub fn events(marks: &[Mark]) -> Vec<Event> {
    let mut out = Vec::new();
    let mut now: Option<Open> = None;
    for m in marks {
        let same = now.as_ref().is_some_and(|o| {
            let since = |up: f64| m.up - up;
            if m.sign.signal.hangs() {
                since(o.hung.unwrap_or(o.up.1)) <= TOGETHER
            } else {
                // An answer may take longer than the next hang.
                since(o.up.1) <= RELATED
            }
        });
        if !same {
            out.extend(now.take().map(Open::close));
        }
        now.get_or_insert_with(|| Open::new(m)).take(m);
    }
    out.extend(now.map(Open::close));
    out
}

/// One attempt after another at the same ring or chip.
struct Track<'a> {
    unit: &'a str,
    chip: bool,
    /// Under way; `true` once the driver said that it began.
    open: Option<bool>,
    /// How the last one ended, until the next hang.
    last: Option<bool>,
}

/// Where a ring or the chip stands.
struct Stand<'a> {
    unit: &'a str,
    chip: bool,
    outcome: Outcome,
    means: Means,
    record: usize,
}

struct Open<'a> {
    first: usize,
    hang: Option<usize>,
    hung: Option<f64>,
    up: (f64, f64),
    tracks: Vec<Track<'a>>,
    stands: Vec<Stand<'a>>,
    /// The ring or chip the driver reset last.
    touched: Option<(&'a str, bool)>,
    timeouts: usize,
    engine: Resets,
    full: Resets,
    after: usize,
    engine_first: bool,
    programs: Vec<(String, u32)>,
    /// Of the hang, or of the engine that was reset without one.
    class: Option<Class>,
    records: Vec<usize>,
    follows: Vec<(usize, Class)>,
    acts: Vec<(usize, Act)>,
    /// Seconds since the start of the present message.
    now: f64,
}

impl<'a> Open<'a> {
    fn new(m: &Mark<'a>) -> Self {
        Self {
            first: m.record,
            hang: None,
            hung: None,
            up: (m.up, m.up),
            tracks: vec![],
            stands: vec![],
            touched: None,
            timeouts: 0,
            engine: Resets::default(),
            full: Resets::default(),
            after: 0,
            engine_first: false,
            programs: vec![],
            class: None,
            records: vec![],
            follows: vec![],
            acts: vec![],
            now: m.up,
        }
    }

    fn act(&mut self, deed: Deed, unit: &str, record: usize) {
        let act = Act {
            at: 0.0,
            up: self.now,
            event: 0,
            deed,
            unit: unit.to_string(),
            program: None,
        };
        self.acts.push((record, act));
    }

    fn take(&mut self, m: &Mark<'a>) {
        let unit = m.sign.unit;
        self.up.1 = m.up;
        self.now = m.up;
        self.records.push(m.record);
        if m.sign.signal.hangs() || matches!(m.sign.signal, Signal::Engine(_)) {
            self.class.get_or_insert(m.sign.class);
        }
        if m.sign.signal.hangs() {
            self.hang.get_or_insert(m.record);
            self.hung = Some(m.up);
            for t in &mut self.tracks {
                t.last = None;
            }
            let deed = match m.sign.signal {
                Signal::Timeout => Deed::Timeout,
                Signal::Late => Deed::Late,
                _ => Deed::Lost,
            };
            self.act(deed, unit, m.record);
        }
        // The program of a mere error of its work did not hang, and a line with
        // nothing but a name is about the message right before it.
        let named = match m.sign.signal {
            Signal::Program => false,
            Signal::Detail | Signal::Note => self.hung.is_some_and(|h| m.up - h <= AT_ONCE),
            _ => true,
        };
        if named && let Some((name, pid)) = m.sign.program {
            let program = (name.to_string(), pid);
            // Named with the hang, or in a line of its own after it.
            let hang = (self.acts.iter_mut().rev()).find(|(_, a)| a.deed.hangs());
            if let Some((_, a)) = hang.filter(|(_, a)| m.up - a.up <= AT_ONCE) {
                a.program.get_or_insert_with(|| program.clone());
            }
            if !self.programs.contains(&program) {
                self.programs.push(program);
            }
        }
        match m.sign.signal {
            Signal::Timeout => {
                self.timeouts += 1;
                self.stand(unit, false, Outcome::Unknown, Means::Itself, m.record);
            }
            Signal::Late => {
                self.timeouts += 1;
                self.stand(unit, false, Outcome::Recovered, Means::Itself, m.record);
            }
            Signal::Lost | Signal::Needs => {
                if m.sign.signal == Signal::Needs {
                    self.act(Deed::Stated(false), "", m.record);
                }
                self.stand("", true, Outcome::Failed, Means::Stated, m.record);
            }
            Signal::Wedged { recovered: false } => {
                self.act(Deed::Stated(false), "", m.record);
                self.follows.push((m.record, self.after()));
                self.stand("", true, Outcome::Failed, Means::Stated, m.record);
            }
            Signal::Engine(s) => self.attempt(unit, false, s, m.record),
            Signal::Full(s) => self.attempt(unit, true, s, m.record),
            Signal::Wedged { recovered: true } => {
                // It speaks of the attempt before it, if the log has one.
                let (unit, chip) = self.touched.unwrap_or(("", true));
                let known = (self.stands.iter())
                    .any(|s| s.is(unit, chip) && s.outcome == Outcome::Recovered);
                if !known {
                    if self.touched.is_none() {
                        self.stands.clear();
                    }
                    let means = match self.touched {
                        Some((_, true)) => Means::Full,
                        Some((_, false)) => Means::Engine,
                        None => Means::Stated,
                    };
                    self.tell(unit, chip, m.record);
                    self.stand(unit, chip, Outcome::Recovered, means, m.record);
                }
                self.follows.push((m.record, self.after()));
            }
            Signal::After => {
                if self.touched.is_some() {
                    self.after += 1;
                    self.follows.push((m.record, self.after()));
                }
            }
            // The line that names the program is part of the hang before it.
            Signal::Detail => {
                if named && self.hang.is_some() {
                    self.follows
                        .push((m.record, self.class.unwrap_or(m.sign.class)));
                }
            }
            Signal::Trouble | Signal::Program | Signal::Note => {}
        }
    }

    /// The kind of fault a message after what happened so far belongs to.
    fn after(&self) -> Class {
        match self.touched {
            Some((_, true)) => Class::GpuReset,
            _ => self.class.unwrap_or(Class::GpuDriver),
        }
    }

    /// "Recovered" without a word of how it went: of the attempt before it, or
    /// of the card as a whole.
    fn tell(&mut self, unit: &str, chip: bool, record: usize) {
        let open = |a: &Act| {
            a.unit == unit
                && a.deed
                    == if chip {
                        Deed::Full(None)
                    } else {
                        Deed::Engine(None)
                    }
        };
        let worked = if chip {
            Deed::Full(Some(true))
        } else {
            Deed::Engine(Some(true))
        };
        match self.acts.iter_mut().rev().find(|(_, a)| open(a)) {
            Some((_, a)) => a.deed = worked,
            None => self.act(Deed::Stated(true), "", record),
        }
    }

    fn stand(&mut self, unit: &'a str, chip: bool, outcome: Outcome, means: Means, record: usize) {
        self.stands.retain(|s| !s.is(unit, chip));
        self.stands.push(Stand {
            unit,
            chip,
            outcome,
            means,
            record,
        });
    }

    fn attempt(&mut self, unit: &'a str, chip: bool, stage: Stage, record: usize) {
        self.touched = Some((unit, chip));
        let known = self
            .tracks
            .iter()
            .position(|t| (t.unit, t.chip) == (unit, chip));
        let i = known.unwrap_or_else(|| {
            self.tracks.push(Track {
                unit,
                chip,
                open: None,
                last: None,
            });
            self.tracks.len() - 1
        });
        let t = &mut self.tracks[i];
        let count = if chip {
            &mut self.full
        } else {
            &mut self.engine
        };
        let mut again = false;
        let mut begun = false;
        let ended = match stage {
            Stage::Begun => {
                if t.open == Some(true) {
                    count.open += 1;
                }
                begun = true;
                (t.open, t.last) = (Some(true), None);
                None
            }
            Stage::Going | Stage::Resuming => {
                if t.last.is_some() {
                    return;
                }
                begun = t.open.is_none();
                t.open.get_or_insert(false);
                None
            }
            Stage::Worked | Stage::Failed => {
                let worked = stage == Stage::Worked;
                match t.last {
                    // A further word about the same attempt; the last counts.
                    Some(before) if t.open.is_none() => {
                        *count.of(before) -= 1;
                        *count.of(worked) += 1;
                    }
                    _ => *count.of(worked) += 1,
                }
                again = t.open.is_none() && t.last.is_some();
                (t.open, t.last) = (None, Some(worked));
                Some(worked)
            }
        };
        let deed = if chip {
            Deed::Full(ended)
        } else {
            Deed::Engine(ended)
        };
        // One attempt is one act: its end replaces its beginning.
        let kind = |a: &Act| {
            a.unit == unit
                && match a.deed {
                    Deed::Full(e) => chip && (again || e.is_none()),
                    Deed::Engine(e) => !chip && (again || e.is_none()),
                    _ => false,
                }
        };
        let last = self.acts.iter_mut().rev().find(|(_, a)| kind(a));
        match last.filter(|_| !begun && ended.is_some()) {
            Some((_, a)) => a.deed = deed,
            None if begun || ended.is_some() => self.act(deed, unit, record),
            None => {}
        }
        if chip {
            // Whatever hung before now depends on the chip.
            let mine =
                |s: &Stand| !s.chip && (unit.is_empty() || s.unit.is_empty() || s.unit == unit);
            self.engine_first |=
                (self.stands.iter()).any(|s| mine(s) && s.outcome == Outcome::Failed);
            self.stands.retain(|s| !mine(s));
        }
        let (outcome, means) = match (ended, chip) {
            (None, true) => (Outcome::Unknown, Means::Full),
            (None, false) => (Outcome::Unknown, Means::Engine),
            (Some(w), chip) => (
                if w {
                    Outcome::Recovered
                } else {
                    Outcome::Failed
                },
                if chip { Means::Full } else { Means::Engine },
            ),
        };
        self.stand(unit, chip, outcome, means, record);
    }

    fn close(mut self) -> Event {
        for t in self.tracks.iter().filter(|t| t.open.is_some()) {
            if t.chip {
                self.full.open += 1;
            } else {
                self.engine.open += 1;
            }
        }
        // One ring that failed or never answered is not made good by another.
        let of = |o| self.stands.iter().rev().find(|s: &&Stand| s.outcome == o);
        let decides = of(Outcome::Failed)
            .or_else(|| of(Outcome::Unknown))
            .or_else(|| of(Outcome::Recovered));
        let outcome = decides.map_or(Outcome::Unknown, |s| s.outcome);
        Event {
            hang: self.hang,
            up: self.up,
            outcome,
            told: decides.map_or(self.first, |s| s.record),
            timeouts: self.timeouts,
            engine: self.engine,
            full: self.full,
            after: self.after,
            means: (decides.filter(|_| outcome != Outcome::Unknown)).map(|s| s.means),
            engine_first: self.engine_first,
            chip: (self.stands.iter().rev())
                .find(|s| s.chip)
                .map(|s| s.outcome),
            tells: !self.stands.is_empty(),
            programs: self.programs,
            records: self.records,
            follows: self.follows,
            acts: self.acts,
        }
    }
}

impl Stand<'_> {
    fn is(&self, unit: &str, chip: bool) -> bool {
        (self.unit, self.chip) == (unit, chip)
    }
}
