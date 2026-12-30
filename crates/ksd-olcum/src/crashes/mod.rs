//! Programs that ended by a crash, whoever recorded it: systemd-coredump,
//! Apport or the kernel. Each becomes one [`Record`] with a [`Process`].
//!
//! Only what tells which process ended, when and on which signal is kept.
//! Memory dumps, environments, command lines and paths are not: the journal is
//! not asked for them, and the reader of Apport's files drops them unread or
//! unkept. Nothing is written, no right is raised and nothing is sent.

mod apport;

use std::collections::HashSet;
use std::path::Path;

use crate::faults::limits::{SAME_CRASH, SAME_NAME};
use crate::records::{Note, Record};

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
    let all: Vec<Record> = dumped.into_iter().chain(told).collect();
    join(records, all);
    gaps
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
    k.unit = k.unit.take().or(c.unit.clone());
}

/// The kernel writes a line of its own about most crashes. It names the thread,
/// whose number is that of the process only for the first one.
fn fold(records: &mut Vec<Record>, crashes: &mut [Record]) {
    let lines: Vec<(usize, String, u32)> = (records.iter().enumerate())
        .filter(|(_, r)| r.kernel)
        .filter_map(|(i, r)| fallen(&r.text).map(|(n, t)| (i, n.to_string(), t)))
        .collect();
    let mut gone: HashSet<usize> = HashSet::new();
    let mut taken: HashSet<usize> = HashSet::new();
    for by_number in [true, false] {
        for (i, name, thread) in &lines {
            if gone.contains(i) {
                continue;
            }
            let line = &records[*i];
            let fits = |c: &Record| {
                let near = (c.at - line.at).abs();
                c.boot == line.boot
                    && if by_number {
                        pid(c) == Some(*thread) && near <= SAME_CRASH
                    } else {
                        same_name(name, &c.program) && near <= SAME_NAME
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
            taken.insert(k);
            gone.insert(*i);
        }
    }
    for (i, _, thread) in &lines {
        records[*i].process = Some(Process {
            pid: *thread,
            sources: vec![Source::Kernel],
            ..Process::default()
        });
    }
    let mut i = 0;
    records.retain(|_| {
        i += 1;
        !gone.contains(&(i - 1))
    });
}

/// `NAME[NUMBER]: segfault at …` and `traps: NAME[NUMBER] …`.
fn fallen(m: &str) -> Option<(&str, u32)> {
    let m = match m.strip_prefix("traps: ") {
        Some(rest) => rest,
        None => m.contains("]: segfault at ").then_some(m)?,
    };
    let (name, rest) = m.split_once('[')?;
    Some((name, rest.split_once(']')?.0.parse().ok()?))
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
