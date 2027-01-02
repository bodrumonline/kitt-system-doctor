//! Ubuntu's Apport. Its log names every crash it was called for, with process,
//! signal and program; the reports hold the memory of the program as well.
//!
//! The log is asked first. A report is opened only for a crash the log does
//! not have, only up to the fields needed, and never past the memory dump.
//!
//! Apport takes a report whose time of access is later than its time of change
//! for one the user has seen, and then lets the next crash replace it. So it is
//! opened with `O_NOATIME`, or not at all.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use flate2::read::GzDecoder;

use super::sign::{self, Sign};
use super::{Gap, Report, SAME_CRASH, Source, kind, signal};
use crate::schedule::from_local;

/// More of a log, or of a report before its dump, is not read.
const MOST: u64 = 4 * 1024 * 1024;
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Told {
    pub at: f64,
    pub pid: u32,
    pub signal: String,
    /// Name of the file alone; its path can hold that of the user.
    pub program: String,
    pub report: Report,
    pub source: Source,
    pub sign: Option<Sign>,
    pub kind: Option<&'static str>,
}

/// One run of Apport, as far as its log tells.
struct Run {
    at: f64,
    pid: u32,
    signal: u32,
    program: String,
    report: Report,
    file: Option<String>,
    kind: Option<&'static str>,
}

#[derive(Default)]
struct Heard {
    runs: Vec<Run>,
    /// Times of crashes without a program.
    unnamed: Vec<f64>,
    /// Time of the first line.
    begins: Option<f64>,
}

/// Crashes since `since` from Apport's log in `logs` and its reports in
/// `reports`, oldest first.
pub(super) fn read(logs: &Path, reports: &Path, since: f64) -> (Vec<Told>, Vec<Gap>) {
    let mut gaps = Vec::new();
    let mut heard = Heard::default();
    let (mut any, mut closed, mut covered) = (false, false, false);
    // Oldest first; a run can go on from one file into the next.
    for path in log_files(logs) {
        any = true;
        if changed(&path).is_some_and(|t| t < since) {
            covered = true;
            continue;
        }
        match open_log(&path) {
            Ok(r) => listen(r, &mut heard),
            Err(_) => closed = true,
        }
    }
    // Without Apport there is no such folder, and nothing is missing.
    let files = names(reports).unwrap_or_else(|e| {
        if e.kind() != io::ErrorKind::NotFound {
            gaps.push(Gap::FolderClosed);
        }
        Vec::new()
    });
    if closed {
        gaps.push(Gap::LogClosed);
    } else if let Some(t) = heard.begins.filter(|t| any && !covered && *t > since) {
        gaps.push(Gap::LogBegins(t));
    }
    let unnamed = heard.unnamed.iter().filter(|t| **t >= since).count()
        + (heard.runs.iter())
            .filter(|r| r.program.is_empty() && r.at >= since)
            .count();
    if unnamed > 0 {
        gaps.push(Gap::Unnamed(unnamed));
    }

    let mut written: HashMap<&str, usize> = HashMap::new();
    for (i, r) in heard.runs.iter().enumerate() {
        if let Some(f) = &r.file {
            written.insert(f, i);
        }
    }
    let mut out: Vec<Told> = Vec::new();
    for (i, r) in heard.runs.iter().enumerate() {
        if r.program.is_empty() || r.at < since {
            continue;
        }
        let report = match &r.file {
            Some(f) if written[f.as_str()] == i && files.contains(f) => Report::Kept,
            Some(_) => Report::Gone,
            None => r.report,
        };
        out.push(Told {
            at: r.at,
            pid: r.pid,
            signal: signal(r.signal),
            program: r.program.clone(),
            report,
            source: Source::ApportLog,
            sign: None,
            kind: r.kind,
        });
    }

    let mut shut = 0;
    for f in files.iter().filter(|f| !written.contains_key(f.as_str())) {
        let path = reports.join(f);
        // Written last after the crash, so an older one holds none of interest.
        if changed(&path).is_none_or(|t| t < since) {
            continue;
        }
        let known = |at: f64, program: &str| {
            (out.iter()).any(|t| t.program == program && (t.at - at).abs() <= SAME_CRASH)
        };
        match open_report(&path) {
            Ok(r) => {
                let new = head(BufReader::with_capacity(4096, r.take(MOST)), known);
                out.extend(new.filter(|t| t.at >= since));
            }
            Err(_) => shut += 1,
        }
    }
    if shut > 0 {
        gaps.push(Gap::ReportsClosed(shut));
    }
    out.sort_by(|a, b| a.at.total_cmp(&b.at));
    (out, gaps)
}

/// `apport.log`, `.1` and the packed ones, the oldest first.
fn log_files(folder: &Path) -> Vec<PathBuf> {
    let mut all: Vec<(u32, PathBuf)> = (fs::read_dir(folder).into_iter().flatten().flatten())
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let rest = name.strip_prefix("apport.log")?;
            let number = match rest.trim_end_matches(".gz") {
                "" => 0,
                n => n.strip_prefix('.')?.parse().ok()?,
            };
            Some((number, e.path()))
        })
        .collect();
    all.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
    all.into_iter().map(|(_, p)| p).collect()
}

fn names(folder: &Path) -> io::Result<Vec<String>> {
    let mut all: Vec<String> = (fs::read_dir(folder)?.flatten())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.ends_with(".crash"))
        .collect();
    all.sort();
    Ok(all)
}

fn changed(path: &Path) -> Option<f64> {
    let time = fs::symlink_metadata(path).ok()?.modified().ok()?;
    Some(time.duration_since(UNIX_EPOCH).ok()?.as_secs_f64())
}

fn open_log(path: &Path) -> io::Result<Box<dyn BufRead>> {
    let file = open(path, 0)?;
    Ok(if path.extension().is_some_and(|e| e == "gz") {
        Box::new(BufReader::new(GzDecoder::new(file).take(MOST)))
    } else {
        Box::new(BufReader::new(file.take(MOST)))
    })
}

fn open_report(path: &Path) -> io::Result<File> {
    open(path, libc::O_NOATIME)
}

/// For reading only, never through a link and never waiting for a pipe.
fn open(path: &Path, flags: i32) -> io::Result<File> {
    let flags = flags | libc::O_NOFOLLOW | libc::O_NONBLOCK;
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(flags)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(file)
}

fn listen(mut log: impl BufRead, out: &mut Heard) {
    let mut open: HashMap<u32, usize> = HashMap::new();
    let mut line = Vec::new();
    loop {
        line.clear();
        if !matches!(log.read_until(b'\n', &mut line), Ok(n) if n > 0) {
            return;
        }
        let text = String::from_utf8_lossy(&line);
        // Of what the program was called with only the kind of the process is
        // looked at.
        let (text, command) = text.split_once(" (command line").unwrap_or((&text, ""));
        let text = text.trim_end();
        let Some((run, at, m)) = entry(text) else {
            continue;
        };
        out.begins.get_or_insert(at);
        if let Some((pid, signal)) = called(m) {
            open.insert(run, out.runs.len());
            out.runs.push(Run {
                at,
                pid,
                signal,
                program: String::new(),
                report: Report::Unknown,
                file: None,
                kind: None,
            });
            continue;
        }
        if m.starts_with("host pid ") && m.contains(" crashed in a ") {
            out.unnamed.push(at);
            continue;
        }
        let Some(r) = open.get(&run).map(|i| &mut out.runs[*i]) else {
            continue;
        };
        let last = |path: &str| path.rsplit('/').next().unwrap_or("").to_string();
        if let Some(path) = m.strip_prefix("executable: ") {
            r.program = last(path);
            r.kind = kind(command);
        } else if let Some(path) = m.strip_prefix("wrote report ") {
            r.file = Some(last(path));
        } else if m.contains("already exists and unseen") || m.contains("already crashed") {
            r.report = Report::Skipped;
        } else if m.contains("does not belong to a package")
            || ["denylist", "blacklist", "allowlist", "whitelist"]
                .iter()
                .any(|w| m.contains(w))
        {
            r.report = Report::Refused;
        }
    }
}

/// `LEVEL: apport (pid 123) TIME: MESSAGE`: run, time and message.
fn entry(line: &str) -> Option<(u32, f64, &str)> {
    let (_, rest) = line.split_once(": apport (pid ")?;
    let (run, rest) = rest.split_once(") ")?;
    let (time, message) = rest.split_once(": ")?;
    let at = numbers(time).or_else(|| spelled(time))?;
    Some((run.parse().ok()?, at, message))
}

/// `called for global pid 123, signal 6, …`; older versions leave `global` out.
fn called(m: &str) -> Option<(u32, u32)> {
    let rest = m.strip_prefix("called for ")?;
    let rest = rest.strip_prefix("global ").unwrap_or(rest);
    let mut words = rest.strip_prefix("pid ")?.split(", ");
    let pid = words.next()?.parse().ok()?;
    let signal = words.next()?.strip_prefix("signal ")?.parse().ok()?;
    Some((pid, signal))
}

/// Seconds since 1970 of a moment of the local clock.
fn moment(y: i32, m: u32, d: u32, [h, min, s]: [u32; 3]) -> Option<f64> {
    (s < 60).then_some(from_local(y, m, d, h, min)? + f64::from(s))
}

fn clock(t: &str) -> Option<[u32; 3]> {
    let parts: Vec<u32> = t
        .split(':')
        .map(|n| n.parse().ok())
        .collect::<Option<_>>()?;
    parts.try_into().ok()
}

/// `2026-12-30 20:28:03,665` in local time.
fn numbers(t: &str) -> Option<f64> {
    let (day, time) = t.split_once(' ')?;
    let (time, part) = time.split_once(',').unwrap_or((time, "0"));
    let d: Vec<u32> = day
        .split('-')
        .map(|n| n.parse().ok())
        .collect::<Option<_>>()?;
    let [y, m, d] = d.try_into().ok()?;
    let at = moment(i32::try_from(y).ok()?, m, d, clock(time)?)?;
    Some(at + f64::from(part.parse::<u16>().ok()?) / 1000.0)
}

/// `Wed Dec 30 20:28:03 2026` in local time.
fn spelled(t: &str) -> Option<f64> {
    let words: Vec<&str> = t.split_whitespace().collect();
    let [_, month, day, time, year] = words.try_into().ok()?;
    let month = MONTHS.iter().position(|m| *m == month)? as u32 + 1;
    moment(year.parse().ok()?, month, day.parse().ok()?, clock(time)?)
}

/// The fields of a report that tell of the process, from its beginning on.
/// They are in the order of the alphabet: time and program come before
/// everything private, so a crash that is `known` ends the reading there.
fn head(mut report: impl BufRead, known: impl Fn(f64, &str) -> bool) -> Option<Told> {
    let (mut at, mut program, mut pid, mut number) = (None, None, None, None);
    let mut sign = None;
    let mut status = false;
    let mut line = Vec::new();
    loop {
        line.clear();
        if !matches!(report.read_until(b'\n', &mut line), Ok(n) if n > 0) {
            break;
        }
        if line.starts_with(b" ") {
            // Of the many lines of the state of the process one is wanted.
            if let Some(n) = line.strip_prefix(b" Pid:").filter(|_| status) {
                pid = String::from_utf8_lossy(n).trim().parse::<u32>().ok();
            }
            continue;
        }
        status = line.starts_with(b"ProcStatus:");
        let value = |key: &str| {
            let v = line.strip_prefix(key.as_bytes())?.strip_prefix(b": ")?;
            Some(String::from_utf8_lossy(v).trim().to_string())
        };
        if line.starts_with(b"CoreDump:") {
            break;
        } else if let Some(v) = value("ProblemType") {
            if v != "Crash" {
                return None;
            }
        } else if let Some(v) = value("AssertionMessage") {
            sign = sign::said(&[&v]);
        } else if let Some(v) = value("Date") {
            at = spelled(&v);
        } else if let Some(v) = value("ExecutablePath") {
            program = v.rsplit('/').next().map(str::to_string);
            if known(at?, program.as_deref()?) {
                return None;
            }
        } else if let Some(v) = value("Signal") {
            number = v.parse::<u32>().ok();
            break;
        }
    }
    Some(Told {
        at: at?,
        pid: pid?,
        signal: signal(number?),
        program: program.filter(|p| !p.is_empty())?,
        report: Report::Kept,
        source: Source::ApportReport,
        sign,
        kind: None,
    })
}

#[cfg(test)]
#[path = "apport_tests.rs"]
mod tests;
