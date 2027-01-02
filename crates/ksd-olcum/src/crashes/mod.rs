//! Programs that ended by a crash, whoever recorded it: systemd-coredump,
//! Apport or the kernel. Each becomes one [`Record`] with a [`Process`].
//!
//! Only what tells which process ended, when, on which signal and at which
//! place of the program is kept; see [`sign`]. Memory dumps, environments,
//! command lines and paths are not: the journal is not asked for them, and the
//! reader of Apport's files drops them unread or unkept. Of the message of a dump
//! only the names of the upper functions are taken. Nothing is written, no
//! right is raised and nothing is sent.

mod apport;
pub mod case;
pub mod desktop;
pub mod sign;
mod words;

use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::faults::limits::{AT_ONCE, SAME_CRASH, SAME_NAME};
use crate::journal;
use crate::records::{CRASHED, Note, Record};
pub use desktop::{Desktop, Role, Tie, Witness};
pub use sign::{How, Sign, Spot};

/// The kernel keeps so much of the name of a program.
const NAME: usize = 15;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Coredump,
    /// Apport's log of its own runs.
    ApportLog,
    /// The head of a report, where the log no longer has the crash.
    ApportReport,
    Kernel,
}

/// What became of the report. Knowing that there is none explains why nothing
/// more can be found out about a crash.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Report {
    #[default]
    Unknown,
    Kept,
    /// Written, but deleted or replaced since.
    Gone,
    /// An older one of the same program had not been looked at.
    Skipped,
    /// Apport keeps none of programs that belong to no package.
    Refused,
}

/// The process that crashed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Process {
    pub pid: u32,
    /// Seconds since 1970. No source of today records it; without it the
    /// number may have been given out again.
    pub started: Option<f64>,
    pub report: Report,
    pub sources: Vec<Source>,
    /// Where in the program it ended.
    pub sign: Option<Sign>,
    /// What a Chromium or Electron program uses this process for, in its own
    /// word, e.g. `gpu-process`.
    pub kind: Option<&'static str>,
    /// Of a program the desktop is made of: what came before and after.
    pub desktop: Option<Box<Desktop>>,
}

/// What is missing among the crashes, so that their absence is not taken for
/// good news.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gap {
    /// Nothing on this computer records crashes at present.
    NoCollector,
    /// Apport's log may not be read, or could not be.
    LogClosed,
    /// Apport's log begins here; earlier crashes are not in it.
    LogBegins(f64),
    /// Reports that may not be read, or not without marking them as seen.
    ReportsClosed(usize),
    /// The folder of the reports may not be opened, so not even their number is
    /// known.
    FolderClosed,
    /// Crashes the log has without a program, for example in containers.
    Unnamed(usize),
}

/// One start of the computer as the journal has it.
#[derive(Clone, Debug)]
pub struct Span {
    pub boot: String,
    /// Clock and seconds since the start, of the first and the last record.
    pub first: (f64, f64),
    pub last: f64,
}

impl Span {
    fn begun(&self) -> f64 {
        self.first.0 - self.first.1
    }
}

/// The starts in `records`, in the order they ran.
pub fn spans(records: &[Record]) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::new();
    for r in records.iter().filter(|r| !r.boot.is_empty()) {
        match out.iter_mut().rev().find(|s| s.boot == r.boot) {
            Some(s) => s.last = s.last.max(r.at),
            None => out.push(Span {
                boot: r.boot.clone(),
                first: (r.at, r.up),
                last: r.at,
            }),
        }
    }
    out
}

/// The start that ran at `at`. `None` when the clock was set back and two fit,
/// or none does: a crash must not be put into a start by guess.
fn running(spans: &[Span], at: f64) -> Option<&Span> {
    let within = |s: &&Span| s.begun() <= at && at <= s.last;
    let mut fit = spans.iter().filter(within);
    match (fit.next(), fit.next()) {
        (Some(s), None) => Some(s),
        (Some(_), Some(_)) => None,
        // After the last record of a start and before the next one began.
        _ => (spans.iter())
            .filter(|s| s.begun() <= at)
            .max_by(|a, b| a.begun().total_cmp(&b.begun())),
    }
}

/// Adds the crashes since `since` to `records` and returns what is missing.
/// `dumped` are those systemd-coredump recorded.
pub fn add(records: &mut Vec<Record>, dumped: Vec<Record>, spans: &[Span], since: f64) -> Vec<Gap> {
    let (told, mut gaps) = apport::read(Path::new("/var/log"), Path::new("/var/crash"), since);
    let pattern = std::fs::read_to_string("/proc/sys/kernel/core_pattern").unwrap_or_default();
    if !collected(&pattern) {
        gaps.push(Gap::NoCollector);
    }
    let told = told.into_iter().map(|t| placed(t, spans));
    let stacks = match dumped.is_empty() {
        true => HashMap::new(),
        false => stacks(since),
    };
    let all: Vec<Record> = dumped.into_iter().chain(told).collect();
    join(records, all);
    words::put_stacks(records, &stacks);
    words::add(records, since);
    gaps
}

/// The newest dumps; their messages are long.
fn stacks(since: f64) -> HashMap<(String, u32), Vec<String>> {
    let since = format!("--since=@{since:.0}");
    let fields = "--output-fields=MESSAGE,COREDUMP_PID";
    let asked = format!("MESSAGE_ID={CRASHED}");
    let args = ["-n60", "-o", "export", fields, &since, &asked];
    journal::query(&args).map_or_else(|_| HashMap::new(), |t| words::stacks(&t))
}

/// What a Chromium or Electron program starts a process for. Nothing else of a
/// command line is looked at.
fn kind(command: &str) -> Option<&'static str> {
    const KINDS: [&str; 6] = [
        "renderer",
        "gpu-process",
        "utility",
        "zygote",
        "ppapi",
        "broker",
    ];
    let (_, rest) = command.split_once("--type=")?;
    let word = rest.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'));
    let word = word.into_iter().next()?;
    KINDS.into_iter().find(|k| *k == word)
}

/// Whether crashes are handed to a program that records them.
fn collected(pattern: &str) -> bool {
    pattern.starts_with('|')
        && ["apport", "systemd-coredump"]
            .iter()
            .any(|p| pattern.contains(p))
}

fn placed(t: apport::Told, spans: &[Span]) -> Record {
    let span = running(spans, t.at);
    Record {
        at: t.at,
        up: span.map_or(0.0, |s| t.at - s.begun()),
        boot: span.map_or(String::new(), |s| s.boot.clone()),
        priority: 2,
        text: format!("{} (PID {}): {}", t.program, t.pid, t.signal),
        program: t.program,
        note: Some(Note::Crashed(t.signal)),
        process: Some(Process {
            pid: t.pid,
            started: None,
            report: t.report,
            sources: vec![t.source],
            sign: t.sign,
            kind: t.kind,
            desktop: None,
        }),
        ..Record::default()
    }
}

/// Puts `crashes` among the records, each process once, however many sources
/// tell of it.
fn join(records: &mut Vec<Record>, mut crashes: Vec<Record>) {
    crashes.sort_by(|a, b| a.at.total_cmp(&b.at));
    let mut all: Vec<Record> = Vec::new();
    for c in crashes {
        let same = |k: &&mut Record| {
            k.boot == c.boot
                && k.program == c.program
                && pid(k) == pid(&c)
                && (c.at - k.at).abs() <= SAME_CRASH
        };
        match all.iter_mut().rev().find(same) {
            Some(k) => merge(k, &c),
            None => all.push(c),
        }
    }
    fold(records, &mut all);
    records.extend(all);
    records.sort_by(|a, b| a.at.total_cmp(&b.at));
}

fn pid(r: &Record) -> Option<u32> {
    r.process.as_ref().map(|p| p.pid)
}

fn merge(k: &mut Record, c: &Record) {
    let (Some(p), Some(q)) = (&mut k.process, &c.process) else {
        return;
    };
    p.started = p.started.or(q.started);
    if p.report == Report::Unknown {
        p.report = q.report;
    }
    for s in &q.sources {
        if !p.sources.contains(s) {
            p.sources.push(*s);
        }
    }
    p.kind = p.kind.or(q.kind);
    k.unit = k.unit.take().or(c.unit.clone());
    if let Some(s) = &q.sign {
        words::add_sign(k, s);
    }
}

/// The kernel writes a line of its own about most crashes. It names the thread,
/// whose number is that of the process only for the first one.
fn fold(records: &mut Vec<Record>, crashes: &mut [Record]) {
    let lines = lines(records);
    let mut gone: HashSet<usize> = lines.iter().filter_map(|l| l.torn).collect();
    let mut taken: HashSet<usize> = HashSet::new();
    for by_number in [true, false] {
        for l in &lines {
            if gone.contains(&l.record) {
                continue;
            }
            let line = &records[l.record];
            let fits = |c: &Record| {
                let near = (c.at - line.at).abs();
                c.boot == line.boot
                    && if by_number {
                        pid(c) == Some(l.thread) && near <= SAME_CRASH
                    } else {
                        l.names().any(|n| same_name(n, &c.program)) && near <= SAME_NAME
                    }
            };
            let found = (0..crashes.len()).find(|k| !taken.contains(k) && fits(&crashes[*k]));
            let Some(k) = found else { continue };
            let c = &mut crashes[k];
            // The kernel is there first, and by its own clock.
            (c.at, c.up) = (line.at, line.up);
            c.text = format!("{} · {}", c.text, line.text);
            if let Some(p) = &mut c.process {
                p.sources.push(Source::Kernel);
            }
            words::add_sign(c, &l.sign);
            taken.insert(k);
            gone.insert(l.record);
        }
    }
    for l in &lines {
        let r = &mut records[l.record];
        r.process = Some(Process {
            pid: l.thread,
            sources: vec![Source::Kernel],
            sign: Some(l.sign.clone()),
            ..Process::default()
        });
    }
    let mut i = 0;
    records.retain(|_| {
        i += 1;
        !gone.contains(&(i - 1))
    });
}

/// A message of the kernel about a thread that fell.
struct Line {
    record: usize,
    name: String,
    thread: u32,
    sign: Sign,
    /// The record with the rest of the line.
    torn: Option<usize>,
}

impl Line {
    fn names(&self) -> impl Iterator<Item = &str> {
        let program = self.sign.spot.as_ref().and_then(Spot::program);
        std::iter::once(self.name.as_str()).chain(program)
    }
}

impl Spot {
    /// The program itself, when the place is not in a library.
    pub fn program(&self) -> Option<&str> {
        (!self.module.contains(".so")).then_some(self.module.as_str())
    }
}

fn lines(records: &[Record]) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    for (i, r) in records.iter().enumerate().filter(|(_, r)| r.kernel) {
        if let Some(f) = sign::fallen(&r.text) {
            out.push(Line {
                record: i,
                name: f.name.to_string(),
                thread: f.thread,
                sign: f.sign(),
                torn: None,
            });
        } else if sign::is_torn(&r.text) {
            // The address tells whose rest it is, not the order.
            let owner = out.iter_mut().rev().find_map(|l| {
                let head = &records[l.record];
                let near = head.boot == r.boot && r.at - head.at <= AT_ONCE;
                let f = sign::fallen(&head.text).filter(|_| near && l.torn.is_none())?;
                Some((sign::torn(&f, &r.text)?, l))
            });
            if let Some((spot, l)) = owner {
                (l.sign.spot, l.torn) = (Some(spot), Some(i));
            }
        }
    }
    out
}

/// A name of the kernel, cut to its length, against that of the file.
pub fn same_name(kernel: &str, file: &str) -> bool {
    let cut = file.as_bytes();
    !kernel.is_empty() && kernel.as_bytes() == &cut[..cut.len().min(NAME)]
}

/// Names of the signals that end a program with a crash.
fn signal(n: u32) -> String {
    let name = match n {
        3 => "SIGQUIT",
        4 => "SIGILL",
        5 => "SIGTRAP",
        6 => "SIGABRT",
        7 => "SIGBUS",
        8 => "SIGFPE",
        11 => "SIGSEGV",
        24 => "SIGXCPU",
        25 => "SIGXFSZ",
        31 => "SIGSYS",
        _ => return n.to_string(),
    };
    name.into()
}

#[cfg(test)]
#[path = "crashes_tests.rs"]
mod tests;
