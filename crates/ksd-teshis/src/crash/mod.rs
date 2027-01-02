//! What the log still tells about earlier starts: how each one ended, what
//! happened before an end nobody asked for, and what crashes have in common.
//!
//! The order of events is a fact, their connection is not. Nothing here names a
//! cause as proven unless the kernel or the processor wrote it itself.

#[doc(hidden)]
pub mod example;
pub mod recording;
mod words;

use std::collections::{BTreeMap, HashMap};

use ksd_olcum::devices::{self, Device, Role};
use ksd_olcum::faults::{
    self, Boot, Class, End, Fault, Faults, Hardware, Level, Match, Moment, Outcome, Pattern, pci,
};
use ksd_olcum::journal::Kind as Other;
use ksd_olcum::reading::Why;
use ksd_olcum::records::{self, Record};
use ksd_olcum::sessions::{self, Dumps, Session};
use ksd_olcum::setup::{self, Item, Setup};
use ksd_olcum::tape::{self, Event, Tape};
use ksd_olcum::{journal, schedule};

use crate::finding::Certainty;
use crate::incidents::{self, moment};
use crate::text::{Text, text};

pub use recording::Recording;
pub use words::{role, span};

/// Starts that are looked at; reading more takes long and tells little.
const SESSIONS: usize = 25;
/// What happened within the last hour is shown in its order.
const WINDOW: f64 = 3600.0;
/// Faults this close to the end come first.
const NEAR: f64 = 900.0;
/// What the next start writes first belongs to that start.
const AFTER: f64 = 600.0;
/// Errors of one kind at one device this close together are one step.
const SAME_ERROR: f64 = 10.0;
const STEPS: usize = 60;
const TAIL: usize = 60;
const SUSPECTS: usize = 6;

/// Everything the analysis works on, so that it can be tested without a crash.
pub struct Input {
    pub now: f64,
    /// Oldest first.
    pub sessions: Vec<Session>,
    /// More starts than these are in the log.
    pub older: usize,
    pub current: String,
    pub faults: Faults,
    pub devices: Vec<Device>,
    /// The last records of all programs, for starts that ended unexpectedly.
    pub tails: HashMap<String, Result<Vec<Record>, Why>>,
    pub dumps: Dumps,
    /// How the computer is set up now.
    pub setup: Setup,
    /// What the log tells of it for earlier starts.
    pub setups: HashMap<String, Vec<Item>>,
    /// What the black box kept, oldest first.
    pub tapes: Vec<Tape>,
    /// Its files that could not be read.
    pub tapes_lost: usize,
    /// Messages of the kernel that only it kept, by start.
    pub boxed: HashMap<String, Vec<Event>>,
    pub log: Option<Why>,
    pub kernel: Option<Why>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    /// The present one.
    Running,
    Orderly,
    /// Without a shutdown: a crash, a power cut or the button.
    Unexpected,
    /// The kernel or the processor itself recorded that it went down.
    Crashed,
    /// The records that would tell could not be read.
    Unknown,
}

impl Ended {
    pub fn is_crash(self) -> bool {
        matches!(self, Ended::Unexpected | Ended::Crashed)
    }
}

/// One start and what is known of its end.
#[derive(Clone, Debug)]
pub struct Past {
    pub boot: String,
    pub first: f64,
    pub last: f64,
    /// Seconds from start to end, without the time asleep.
    pub ran: f64,
    pub ended: Ended,
    /// Faults that make a difference, small notes, and errors without a rule.
    pub counts: (usize, usize, usize),
    /// Errors of disks, file systems, memory, heat and USB.
    pub others: usize,
    /// What speaks for how it ended.
    pub proof: Vec<Text>,
    /// What stays open, or could mislead.
    pub open: Vec<Text>,
    /// The last hour, oldest first.
    pub steps: Vec<Step>,
    /// Steps left out of it.
    pub more: usize,
    pub suspects: Vec<Suspect>,
    /// First minutes of the next start. They belong to that one.
    pub after: Vec<Step>,
    pub gear: Vec<Gear>,
    pub tail: Vec<(f64, String)>,
    /// Boxed: most sessions have none.
    pub recording: Option<Box<Recording>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub at: f64,
    /// Seconds before the end; for the next start, after its beginning.
    pub apart: f64,
    pub title: Text,
    /// Empty when the record names no device.
    pub subject: String,
    pub bdf: String,
    pub level: Level,
    pub outcome: Outcome,
    pub records: usize,
    pub text: String,
    /// Id of the fault; empty for an error without a rule.
    pub fault: String,
}

/// A fault that fits the crash. Not a verdict.
#[derive(Clone, Debug)]
pub struct Suspect {
    pub fault: String,
    pub title: Text,
    pub subject: String,
    pub certainty: Certainty,
    pub reasons: Vec<Text>,
    /// What speaks against it.
    pub doubts: Vec<Text>,
    pub causes: Vec<Text>,
    pub remedies: Vec<Text>,
}

/// A device named in the records of a start.
#[derive(Clone, Debug, PartialEq)]
pub struct Gear {
    pub hardware: Hardware,
    pub role: Role,
    /// Where the same model sits today; empty when it is not there.
    pub today: Vec<String>,
    /// Names of what hangs on it today, if it is at the same address.
    pub below: Vec<String>,
}

/// The same kind of fault at the same device in several starts.
#[derive(Clone, Debug, PartialEq)]
pub struct Common {
    pub title: Text,
    pub subject: String,
    /// Crashes with it in their last hour, and at any time.
    pub near: usize,
    pub crashes: usize,
    /// Starts with it that ended in order.
    pub orderly: usize,
}

pub struct Analysis {
    /// Newest first.
    pub sessions: Vec<Past>,
    pub crashes: usize,
    pub orderly: usize,
    /// Most telling first; only faults that preceded a crash.
    pub common: Vec<Common>,
    /// What could not be read, and what that means.
    pub limits: Vec<Text>,
    pub devices: Vec<Device>,
    pub faults: Faults,
    pub setup: Setup,
    pub setups: HashMap<String, Vec<Item>>,
}

impl Analysis {
    pub fn last_crash(&self) -> Option<usize> {
        self.sessions.iter().position(|s| s.ended.is_crash())
    }
}

/// Reads the log and the devices; takes some seconds and changes nothing.
pub fn read() -> Input {
    let now = journal::now();
    let (all, log) = match sessions::list() {
        Ok(all) => (all, None),
        Err(why) => (vec![], Some(why)),
    };
    let older = all.len().saturating_sub(SESSIONS);
    let (tapes, tapes_lost) = tape::all(&tape::folder()).unwrap_or((vec![], 1));
    let mut sessions = all[older..].to_vec();
    if older == 0 {
        add_recorded(&mut sessions, &tapes);
    }
    let since = sessions.first().and_then(|s| s.span).map(|s| s.0);
    // The oldest table of starts has no times.
    let since = since.unwrap_or(now - 14.0 * 86_400.0);
    let mut boxed = HashMap::new();
    let (log, kernel, faults) = match (log, records::read_kernel(since)) {
        (None, Ok(mut l)) => {
            boxed = std::mem::take(&mut l.boxed);
            (None, l.kernel, faults::find(&l))
        }
        (why, Err(e)) => (why.or(Some(e)), None, Faults::default()),
        (why, Ok(_)) => (why, None, Faults::default()),
    };
    let unclean = faults.boots.iter().filter(|b| b.ended == End::Unclean);
    let tails = unclean
        .map(|b| (b.id.clone(), records::tail(&b.id, TAIL)))
        .collect();
    let devices = devices::list();
    Input {
        now,
        setup: setup::read_with(&devices),
        setups: past_setups(&sessions),
        sessions,
        older,
        current: faults::current_boot(),
        faults,
        devices,
        tails,
        dumps: sessions::dumps(),
        tapes,
        tapes_lost,
        boxed,
        log,
        kernel,
    }
}

/// Starts the log no longer has, or never had where it is not kept on the disk.
fn add_recorded(sessions: &mut Vec<Session>, tapes: &[Tape]) {
    for t in tapes {
        if t.samples.is_empty() || sessions.iter().any(|s| s.boot == t.head.boot) {
            continue;
        }
        let last = t.samples.last().map_or(t.head.at, |s| s.at);
        let start = t.head.at - t.head.up;
        let later = |s: &Session| s.span.is_none_or(|(first, _)| first > t.head.at);
        let at = sessions.iter().position(later).unwrap_or(sessions.len());
        let new = Session {
            boot: t.head.boot.clone(),
            span: Some((start, last)),
        };
        sessions.insert(at, new);
    }
}

/// One search of the log for each start; four at a time.
fn past_setups(sessions: &[Session]) -> HashMap<String, Vec<Item>> {
    let share = sessions.len().div_ceil(4).max(1);
    std::thread::scope(|s| {
        let parts: Vec<_> = (sessions.chunks(share))
            .map(|c| {
                s.spawn(move || {
                    let one = |s: &Session| (s.boot.clone(), setup::past(&s.boot));
                    c.iter().map(one).collect::<Vec<_>>()
                })
            })
            .collect();
        let done = parts.into_iter().filter_map(|p| p.join().ok());
        done.flatten().collect()
    })
}

pub fn analyse(input: Input) -> Analysis {
    let past: Vec<Past> = (0..input.sessions.len()).map(|i| one(&input, i)).collect();
    let crashed: Vec<&str> = ids(&past, Ended::is_crash);
    let orderly: Vec<&str> = ids(&past, |e| e == Ended::Orderly);
    let common = common(&input.faults, &past, &crashed, &orderly);
    let (crashes, orderly) = (crashed.len(), orderly.len());
    let mut sessions = past;
    for s in &mut sessions {
        doubt(s, &input.faults, &common, crashes, orderly);
    }
    sessions.reverse();
    Analysis {
        limits: limits(&input, crashes),
        sessions,
        crashes,
        orderly,
        common: common.into_iter().map(|(_, c)| c).collect(),
        devices: input.devices,
        faults: input.faults,
        setup: input.setup,
        setups: input.setups,
    }
}

fn ids(past: &[Past], which: impl Fn(Ended) -> bool) -> Vec<&str> {
    let those = past.iter().filter(|s| which(s.ended));
    those.map(|s| s.boot.as_str()).collect()
}

fn ended(input: &Input, id: &str, boot: Option<&Boot>) -> Ended {
    let states = |f: &&Fault| f.boot == id && f.pattern == Pattern::Crash;
    match boot {
        _ if id == input.current => Ended::Running,
        _ if input.faults.all.iter().any(|f| states(&f)) => Ended::Crashed,
        Some(b) if b.ended == End::Orderly => Ended::Orderly,
        Some(b) if b.ended == End::Unclean => Ended::Unexpected,
        _ => Ended::Unknown,
    }
}

/// About the end itself or the log, not about what led to it.
fn is_end(class: Class) -> bool {
    matches!(class, Class::UncleanEnd | Class::Journal)
}

fn one(input: &Input, i: usize) -> Past {
    let s = &input.sessions[i];
    let id = s.boot.as_str();
    // One without a record of the kernel has no times of its own.
    let known = |b: &&Boot| b.id == id && b.last > 0.0;
    let boot = input.faults.boots.iter().find(known);
    let next = input.sessions.get(i + 1);
    let (first, mut last) = (s.span)
        .or(boot.map(|b| (b.first, b.last)))
        .unwrap_or_default();
    if let Some(b) = boot {
        last = last.max(b.last);
    }
    // Other programs may have written longer than the kernel.
    let mut ran = boot.map_or(last - first, |b| b.up + (last - b.last).max(0.0));
    let ended = ended(input, id, boot);
    let recording = recording(input, id, boot.map(|_| ran), ended);
    if ended == Ended::Unknown
        && let Some(end) = recording.as_ref().and_then(|r| r.tape.samples.last())
    {
        last = last.max(end.at);
        ran = ran.max(end.up);
    }
    let own = |f: &&Fault| f.boot == id && !is_end(f.class);
    let grave = (input.faults.grave()).filter(own).count();
    let small = input.faults.all.iter().filter(own).count() - grave;
    let loose = input.faults.unsorted.iter().filter(|u| u.boot == id);
    let mut steps = steps(input, id, |up| ran - up);
    steps.retain(|s| s.apart <= WINDOW);
    let more = shorten(&mut steps);
    let after = match (next, ended.is_crash()) {
        (Some(n), true) => {
            let mut all = self::steps(input, &n.boot, |up| up);
            all.retain(|s| s.apart <= AFTER);
            shorten(&mut all);
            all
        }
        _ => vec![],
    };
    let mut past = Past {
        boot: id.into(),
        first,
        last,
        ran,
        ended,
        counts: (grave, small, loose.count()),
        others: input.faults.other.iter().filter(|o| o.1.boot == id).count(),
        proof: vec![],
        open: vec![],
        suspects: vec![],
        gear: gear(input, id),
        tail: tail(input, id),
        recording,
        steps,
        more,
        after,
    };
    if ended.is_crash() {
        past.suspects = suspects(&input.faults, &past);
    }
    past.proof = proof(input, &past, boot, next);
    past.open = open(input, &past, boot);
    past
}

/// The one that reaches furthest: it may have been stopped and started again.
fn recording(input: &Input, id: &str, ran: Option<f64>, ended: Ended) -> Option<Box<Recording>> {
    let own = |t: &&Tape| t.head.boot == id && !t.samples.is_empty();
    let tapes = input.tapes.iter().filter(own);
    let tape = tapes.max_by(|a, b| a.last().total_cmp(&b.last()))?;
    let extra = input.boxed.get(id).cloned().unwrap_or_default();
    Some(Box::new(Recording::new(tape.clone(), extra, ran, ended)))
}

fn steps(input: &Input, id: &str, apart: impl Fn(f64) -> f64) -> Vec<Step> {
    let known = input.faults.all.iter().filter(|f| f.boot == id);
    let mut out: Vec<Step> = known
        .filter(|f| !is_end(f.class))
        .flat_map(|f| f.moments.iter().map(move |m| (f, m)))
        .map(|(f, m)| step(f, m, apart(m.up.0)))
        .collect();
    let loose = input.faults.unsorted.iter().filter(|u| u.boot == id);
    out.extend(loose.map(|u| Step {
        at: u.at,
        apart: apart(u.up),
        title: text!(
            "Sınıflandırılamayan çekirdek hatası",
            "Kernel error that could not be classified"
        ),
        subject: String::new(),
        bdf: String::new(),
        level: Level::Warning,
        outcome: Outcome::Unknown,
        records: 1,
        text: u.text.clone(),
        fault: String::new(),
    }));
    let mut others: Vec<Step> = Vec::new();
    for (kind, o) in input.faults.other.iter().filter(|o| o.1.boot == id) {
        let (title, subject) = (other_title(kind), incidents::sort::about(&o.text));
        let same = |s: &&mut Step| {
            s.title == title && s.subject == subject && (o.at - s.at).abs() < SAME_ERROR
        };
        match others.iter_mut().rev().find(same) {
            Some(s) => s.records += 1,
            None => others.push(Step {
                at: o.at,
                apart: apart(o.up),
                title,
                subject,
                bdf: String::new(),
                level: Level::Warning,
                outcome: Outcome::Unknown,
                records: 1,
                text: o.text.clone(),
                fault: String::new(),
            }),
        }
    }
    out.append(&mut others);
    // By the time since the start: the clock may have been set meanwhile.
    let forward = apart(1.0) > apart(0.0);
    out.sort_by(|a, b| {
        let o = a.apart.total_cmp(&b.apart);
        if forward { o } else { o.reverse() }
    });
    out
}

fn step(f: &Fault, m: &Moment, apart: f64) -> Step {
    Step {
        at: m.at,
        apart: apart.max(0.0),
        title: crate::faults::about_found(f.class, std::iter::once(f)).title,
        subject: f.subject(),
        bdf: f
            .hardware
            .as_ref()
            .map_or(String::new(), |h| h.address.clone()),
        level: f.level,
        outcome: m.outcome,
        records: m.records,
        text: m.text.clone(),
        fault: f.id.clone(),
    }
}

/// Drops the least first: notes, then what lies longest back.
fn other_title(kind: &Other) -> Text {
    match kind {
        Other::DiskError => text!("Disk okuma ya da yazma hatası", "Disk read or write error"),
        Other::FilesystemError => text!("Dosya sistemi hatası", "File system error"),
        Other::OutOfMemory => text!(
            "Bellek bitti, bir süreç sonlandırıldı",
            "Out of memory, a process was ended"
        ),
        Other::Overheated => text!(
            "Çekirdek aşırı ısınma bildirdi",
            "The kernel reported overheating"
        ),
        _ => text!("USB hatası", "USB error"),
    }
}

fn shorten(steps: &mut Vec<Step>) -> usize {
    let all = steps.len();
    if all > STEPS {
        steps.retain(|s| s.level > Level::Note);
    }
    if steps.len() > STEPS {
        steps.drain(..steps.len() - STEPS);
    }
    all - steps.len()
}

fn tail(input: &Input, id: &str) -> Vec<(f64, String)> {
    let Some(Ok(all)) = input.tails.get(id) else {
        return vec![];
    };
    all.iter()
        .map(|r| (r.at, format!("{}: {}", r.program, r.text)))
        .collect()
}

fn gear(input: &Input, id: &str) -> Vec<Gear> {
    let mut out: Vec<Gear> = Vec::new();
    for f in input.faults.all.iter().filter(|f| f.boot == id) {
        let Some(h) = f.hardware.as_ref().filter(|h| h.pci()) else {
            continue;
        };
        if out.iter().any(|g| g.hardware.address == h.address) {
            continue;
        }
        let same = |d: &&Device| h.id.is_some_and(|i| i == d.id);
        let today: Vec<&Device> = input.devices.iter().filter(same).collect();
        let here = today.iter().any(|d| d.bdf == h.address);
        let below = devices::below(&input.devices, &h.address).into_iter();
        out.push(Gear {
            role: today.first().map_or_else(|| guess(h.id), |d| d.role),
            today: today.iter().map(|d| d.bdf.clone()).collect(),
            below: below
                .filter(|d| here && d.role != Role::Bridge)
                .map(|d| match d.name.as_str() {
                    "" => d.bdf.clone(),
                    n => format!("{n} ({})", d.bdf),
                })
                .collect(),
            hardware: h.clone(),
        });
    }
    out
}

/// A device that is gone: the log has its class, but not where graphics sit.
fn guess(id: Option<pci::Id>) -> Role {
    match id.map(|i| i.class) {
        Some(c) if c >> 8 == 0x03 => Role::Graphics,
        Some(0x0604) => Role::Bridge,
        Some(0x0108) => Role::Nvme,
        _ => Role::Other,
    }
}

fn suspects(faults: &Faults, past: &Past) -> Vec<Suspect> {
    let mut all: Vec<(i32, Suspect)> = (faults.grave())
        // A reset that answers a hang is no suspect beside it.
        .filter(|f| f.boot == past.boot && !is_end(f.class) && f.part_of.is_none())
        .map(|f| suspect(f, past))
        .collect();
    all.sort_by_key(|(weight, _)| std::cmp::Reverse(*weight));
    all.truncate(SUSPECTS);
    all.into_iter().map(|(_, s)| s).collect()
}

fn suspect(f: &Fault, past: &Past) -> (i32, Suspect) {
    let left = (past.ran - f.up.1).max(0.0);
    let told = f.pattern == Pattern::Crash;
    // A device that was not set up or has an odd description is no reason for a
    // crash as a lost one is.
    let failed = match f.outcome {
        Outcome::Undone => !faults::harm::weighed(f.class),
        o => o == Outcome::Failed,
    };
    let weight = match f.level {
        Level::Critical => 40,
        Level::Serious => 25,
        _ => 10,
    } + if told { 100 } else { 0 }
        + if failed { 20 } else { 0 }
        + if left <= NEAR {
            25
        } else if left <= WINDOW {
            10
        } else {
            0
        };
    let mut reasons = Vec::new();
    if told {
        reasons.push(text!(
            "Çöküşü çekirdek ya da işlemci kendisi kaydetti.",
            "The kernel or the processor itself recorded the crash."
        ));
    } else {
        reasons.push(text!(l =>
            format!("Son kaydı bitişten {} önce.", span(l, left)),
            format!("Its last record is {} before the end.", span(l, left))));
    }
    match f.outcome {
        Outcome::Failed => reasons.push(text!(
            "Çekirdek kurtarmayı denedi ve başaramadığını yazdı.",
            "The kernel tried to recover it and recorded that it failed."
        )),
        Outcome::Undone => reasons.push(text!(
            "Sürücünün ya da çekirdeğin bir adımı başarısız oldu.",
            "A step of the driver or the kernel failed."
        )),
        Outcome::Waiting => reasons.push(text!(
            "Çekirdek son kayıtta hâlâ yanıt bekliyordu.",
            "The kernel still waited for an answer at its last record."
        )),
        _ => {}
    }
    if f.times > 1 {
        let n = f.times;
        reasons.push(text!(l =>
            format!("Bu oturumda {n} ayrı zamanda oldu."),
            format!("It happened at {n} separate times in this session.")));
    }
    let mut doubts = Vec::new();
    if f.outcome == Outcome::Recovered {
        doubts.push(text!(
            "Çekirdek kurtarmanın başarılı olduğunu yazdı.",
            "The kernel recorded that the recovery worked."
        ));
    }
    if left > WINDOW {
        doubts.push(text!(
            "Sistem bundan sonra uzun süre çalıştı.",
            "The system kept running for a long time after it."
        ));
    }
    let about = crate::faults::about_found(f.class, std::iter::once(f));
    let suspect = Suspect {
        fault: f.id.clone(),
        title: about.title,
        subject: f.subject(),
        certainty: match f.level {
            _ if told => Certainty::Proven,
            Level::Serious | Level::Critical if left <= NEAR => Certainty::Likely,
            _ if failed && left <= WINDOW => Certainty::Likely,
            _ => Certainty::Unknown,
        },
        reasons,
        doubts,
        causes: about.causes,
        remedies: crate::remedy::texts(&about.remedies),
    };
    (weight, suspect)
}

type Kind = (Class, String);

fn common(
    faults: &Faults,
    past: &[Past],
    crashed: &[&str],
    orderly: &[&str],
) -> Vec<(Kind, Common)> {
    let mut kinds: BTreeMap<Kind, Common> = BTreeMap::new();
    let mut seen: BTreeMap<Kind, Vec<&str>> = BTreeMap::new();
    for f in faults.all.iter().filter(|f| !is_end(f.class)) {
        let boot = f.boot.as_str();
        let (crash, fine) = (crashed.contains(&boot), orderly.contains(&boot));
        if !crash && !fine {
            continue;
        }
        let kind = (f.class, f.subject());
        let c = kinds.entry(kind.clone()).or_insert_with(|| Common {
            title: crate::faults::about(f.class).title,
            subject: f.subject(),
            near: 0,
            crashes: 0,
            orderly: 0,
        });
        // Two devices of one name are one row; each start counts once.
        let known = seen.entry(kind).or_default();
        if known.contains(&boot) {
            continue;
        }
        known.push(boot);
        let ran = past.iter().find(|p| p.boot == boot).map_or(0.0, |p| p.ran);
        c.near += usize::from(crash && ran - f.up.1 <= WINDOW);
        c.crashes += usize::from(crash);
        c.orderly += usize::from(fine);
    }
    let mut out: Vec<(Kind, Common)> = (kinds.into_iter()).filter(|(_, c)| c.near > 0).collect();
    out.sort_by_key(|(_, c)| (std::cmp::Reverse(c.near), c.orderly));
    out
}

/// What the other starts say for and against a suspect.
fn doubt(s: &mut Past, faults: &Faults, common: &[(Kind, Common)], crashes: usize, orderly: usize) {
    for x in &mut s.suspects {
        let Some(f) = faults.all.iter().find(|f| f.id == x.fault) else {
            continue;
        };
        let kind = (f.class, f.subject());
        let Some((_, c)) = common.iter().find(|(k, _)| *k == kind) else {
            continue;
        };
        let (near, also) = (c.near, c.orderly);
        if near > 1 {
            x.reasons.push(text!(l =>
                format!("İncelenen {crashes} beklenmeyen bitişin {near} tanesinden önceki son saatte var."),
                format!("It is in the last hour before {near} of the {crashes} unexpected ends examined.")));
        }
        if also > 0 {
            x.doubts.push(text!(l =>
                format!("Düzgün kapanan {orderly} oturumun {also} tanesinde de oldu; tek başına çöküşe yol açmıyor."),
                format!("It also happened in {also} of {orderly} sessions that ended in order; by itself it does not lead to a crash.")));
        }
    }
}

fn proof(input: &Input, past: &Past, boot: Option<&Boot>, next: Option<&Session>) -> Vec<Text> {
    let mut out = Vec::new();
    match past.ended {
        Ended::Running => out.push(text!(
            "Şu anda çalışan oturum.",
            "The session that runs now."
        )),
        Ended::Orderly => out.push(text!(
            "Günlükte bu oturumun kapanış kaydı var.",
            "The log has the shutdown record of this session."
        )),
        Ended::Crashed | Ended::Unexpected => {
            let told = |f: &&Fault| f.boot == past.boot && f.pattern == Pattern::Crash;
            for f in input.faults.all.iter().filter(told) {
                let line = crate::faults::line(f);
                out.push(text!(l =>
                    format!("Sistemin kendi kaydı: {}", line.get(l)),
                    format!("Recorded by the system itself: {}", line.get(l))));
            }
            if boot.is_some_and(|b| b.ended == End::Unclean) {
                out.push(text!(
                    "Kapanış kaydı yok: sistem bu oturumda kapatma işlemine başlamadı.",
                    "There is no shutdown record: the system did not begin to shut down in this session."
                ));
            }
            if let Some((start, _)) = next.and_then(|n| n.span) {
                let (last, gap) = (past.last, (start - past.last).max(0.0));
                out.push(text!(l =>
                    format!("Son kayıt {}, sonraki açılış {} ({} sonra).", moment(last), moment(start), span(l, gap)),
                    format!("Last record {}, next start {} ({} later).", moment(last), moment(start), span(l, gap))));
            }
            if boot.is_some_and(|b| b.damaged) {
                out.push(text!(
                    "Sonraki açılış günlük dosyasını kapatılmamış buldu.",
                    "The next start found the log file not closed."
                ));
            }
            let start = next.and_then(|n| n.span).map(|s| s.0);
            let dump = |at: f64| start.is_some_and(|s| (past.last..=s + AFTER).contains(&at));
            if let Ok(kept) = &input.dumps.kept
                && let Some((name, _)) = kept.iter().find(|(_, at)| dump(*at))
            {
                out.push(text!(l =>
                    format!("Çekirdek son iletilerini firmware belleğine yazmış: /var/lib/systemd/pstore/{name}"),
                    format!("The kernel left its last messages in the firmware's memory: /var/lib/systemd/pstore/{name}")));
            }
        }
        Ended::Unknown => {}
    }
    if let Some(r) = &past.recording {
        out.extend(r.notes.iter().cloned());
    }
    let Some(b) = boot.filter(|_| past.ended.is_crash()) else {
        return out;
    };
    // The same reason is written after an ordinary shutdown as well.
    for why in b.reset.iter().take(2) {
        let usual = (input.faults.boots.iter())
            .any(|o| o.ended == End::Orderly && o.reset.iter().any(|w| w == why));
        out.push(if usual {
            text!(l =>
                format!("İşlemcinin bildirdiği sıfırlama nedeni: \"{why}\". Düzgün kapanıştan sonra da aynısı yazıyor; ayırt edici değil."),
                format!("Reason of the reset the processor reports: \"{why}\". It says the same after an orderly shutdown, so it tells nothing apart."))
        } else {
            text!(l =>
                format!("İşlemcinin bildirdiği sıfırlama nedeni: \"{why}\"."),
                format!("Reason of the reset the processor reports: \"{why}\"."))
        });
    }
    out
}

fn open(input: &Input, past: &Past, boot: Option<&Boot>) -> Vec<Text> {
    let mut out = Vec::new();
    if past.ended == Ended::Unknown {
        out.push(text!(
            "Nasıl bittiği bilinmiyor: bu oturumun çekirdek ve kapanış kayıtları okunamadı ya da silinmiş.",
            "How it ended is unknown: the records of the kernel and of the shutdown of this session could not be read or are gone."
        ));
    }
    if past.ended == Ended::Unexpected {
        out.push(text!(
            "Günlük, donmayı elektrik kesintisinden ya da basılı tutulan güç düğmesinden ayıramaz.",
            "The log cannot tell a freeze from a power cut or a power button held down."
        ));
    }
    if past.ended.is_crash() {
        out.push(text!(
            "Son saniyeler eksik olabilir: günlük diske aralıklarla yazılır, donan sistem son iletisini yazamaz.",
            "The last seconds may be missing: the log is written to the disk at intervals, and a frozen system cannot write its last message."
        ));
        if past.suspects.is_empty() && past.others == 0 {
            out.push(text!(
                "Bu oturumda bilinen bir donanım ya da sürücü arızası kaydı yok. Bu, arıza olmadığını göstermez.",
                "This session has no record of a known fault of hardware or drivers. That does not show there was none."
            ));
        }
    }
    match &past.recording {
        Some(r) => out.extend(r.open.iter().cloned()),
        None if past.ended.is_crash() || past.ended == Ended::Unknown => out.push(text!(
            "Kara kutu kaydı yok: o andaki sıcaklık, yük ve güç değerleri bilinmiyor. Kayıt bulunmaması arıza olmadığını göstermez.",
            "There is no recording of the black box: temperature, load and power at that moment are unknown. A missing recording does not show there was no fault."
        )),
        None => {}
    }
    let n = past.others;
    if n > 0 {
        out.push(text!(l =>
            format!("Çekirdek bu oturumda disk, dosya sistemi, bellek, sıcaklık ya da USB için {n} hata yazdı; son saattekiler çizelgede. Bitişle ilgileri kanıtlanmış değil."),
            format!("Errors the kernel wrote in this session about disks, file systems, memory, heat or USB: {n}. Those of the last hour are in the time line. That they have to do with the end is not proven.")));
    }
    let loose = past.counts.2;
    if loose > 0 {
        out.push(text!(l =>
            format!("{loose} çekirdek hatasının anlamı bu programca bilinmiyor."),
            format!("{loose} errors of the kernel are unknown to this program.")));
    }
    if past.gear.iter().any(|g| g.hardware.matched != Match::Exact) {
        out.push(text!(
            "Bazı PCI adresleri o oturumun aygıt listesiyle eşleştirilemedi; aygıt adları kesin değil.",
            "Some PCI addresses could not be matched with the device list of that session; names of devices are not certain."
        ));
    }
    if let Some(b) = boot.filter(|b| b.set_back > 0.0) {
        let back = b.set_back;
        out.push(text!(l =>
            format!("Saat bu oturumda {} geri alınmış; sıralama açılıştan beri geçen süreye göre yapıldı.", span(l, back)),
            format!("The clock was set back by {} in this session; events are ordered by the time since the start.", span(l, back))));
    }
    if let Some(Err(why)) = input.tails.get(&past.boot) {
        let why = *why;
        out.push(text!(l =>
            format!("Son kayıtlar okunamadı: {}", why.text(l)),
            format!("The last records could not be read: {}", why.text(l))));
    }
    out
}

fn limits(input: &Input, crashes: usize) -> Vec<Text> {
    let mut out = Vec::new();
    if input.tapes_lost > 0 {
        let n = input.tapes_lost;
        out.push(text!(l =>
            format!("Kara kutunun {n} dosyası okunamadı ya da bozuk."),
            format!("{n} files of the black box could not be read or are damaged.")));
    }
    if let Some(why) = input.log {
        out.push(text!(l =>
            format!("Sistem günlüğü okunamadı: {}. Önceki oturumlar incelenemez.", why.text(l)),
            format!("The system log could not be read: {}. Earlier sessions cannot be examined.", why.text(l))));
        return out;
    }
    if input.sessions.len() < 2 {
        out.push(text!(
            "Günlükte yalnızca şu anki oturum var; önceki oturumlara erişilemiyor. Günlük kalıcı saklanmıyor ya da eski kayıtlar silinmiş olabilir.",
            "The log has only the present session; earlier ones cannot be reached. It may not be kept on the disk, or old records were deleted."
        ));
    } else if crashes == 0 && input.kernel.is_none() {
        out.push(text!(
            "İncelenen oturumlarda beklenmeyen bitiş bulunmadı. Bu, bilgisayarın sorunsuz olduğunu göstermez.",
            "No unexpected end was found in the sessions examined. That does not show the computer has no fault."
        ));
    }
    if let Some(why) = input.kernel {
        out.push(text!(l =>
            format!("Çekirdeğin kayıtları okunamadı ({}); çöküş öncesi donanım olayları görünmez.", why.text(l)),
            format!("The kernel's records could not be read ({}); events of the hardware before a crash are not visible.", why.text(l))));
    }
    if input.older > 0 {
        let (n, of) = (input.sessions.len(), input.sessions.len() + input.older);
        out.push(text!(l =>
            format!("Günlükteki {of} oturumun en yeni {n} tanesi incelendi."),
            format!("The newest {n} of the {of} sessions in the log were examined.")));
    }
    if input.dumps.waiting == Err(Why::PermissionDenied) {
        out.push(text!(
            "Firmware belleğindeki çökme kaydına (/sys/fs/pstore) bakma izni yok; systemd'nin oradan taşıdıklarına bakıldı.",
            "The crash record in the firmware's memory (/sys/fs/pstore) may not be read; only what systemd moved out of it was looked at."
        ));
    }
    if matches!(&input.dumps.kept, Ok(k) if k.is_empty()) {
        out.push(text!(
            "Firmware belleğinden taşınmış çökme kaydı yok. Donan bir sistem böyle bir kayıt bırakmaz.",
            "There is no crash record moved out of the firmware's memory. A system that froze leaves none."
        ));
    }
    out
}

/// "26.12. 01:46"
pub fn short(at: f64) -> String {
    schedule::local_time(at).map_or(String::new(), |(_, mo, d, h, m, _)| {
        format!("{d:02}.{mo:02}. {h:02}:{m:02}")
    })
}

#[cfg(test)]
#[path = "crash_tests.rs"]
mod tests;
