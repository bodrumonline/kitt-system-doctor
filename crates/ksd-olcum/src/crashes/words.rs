//! What programs wrote before they crashed. An assertion is no error to the
//! journal: it comes from the standard output with the priority of a remark,
//! so it is asked for by the process that crashed and nothing else.

use std::collections::HashMap;

use super::sign::{self, Sign};
use crate::faults::limits::LAST_WORDS;
use crate::records::{Note, Record};

/// Crashes asked about at once, the newest ones.
const MOST: usize = 60;
const FIELDS: &str = "--output-fields=MESSAGE,PRIORITY,_PID";

/// One line of a process.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Line {
    pub at: f64,
    pub priority: u8,
    pub text: String,
}

/// Lines by start and process number, oldest first.
pub(super) type Lines = HashMap<(String, u32), Vec<Line>>;

/// The process of a crash that can have said something.
fn speaks(r: &Record) -> Option<(String, u32)> {
    let p = r.process.as_ref()?;
    let Some(Note::Crashed(signal)) = &r.note else {
        return None;
    };
    let said = p.sign.as_ref().is_some_and(|s| !s.expression.is_empty());
    let can = ["SIGABRT", "SIGTRAP", "SIGILL"].contains(&signal.as_str());
    (can && !said && !r.boot.is_empty()).then(|| (r.boot.clone(), p.pid))
}

/// Arguments that ask for the lines of these processes alone.
fn asked(records: &[Record]) -> Vec<String> {
    let mut all: Vec<(String, u32)> = Vec::new();
    for key in records.iter().rev().filter_map(speaks) {
        if all.len() < MOST && !all.contains(&key) {
            all.push(key);
        }
    }
    let mut out = Vec::new();
    for (boot, pid) in all {
        // The identifiers go into a command line; only the journal's own fit.
        if !crate::faults::is_boot(&boot) {
            continue;
        }
        if !out.is_empty() {
            out.push("+".to_string());
        }
        out.extend([format!("_BOOT_ID={boot}"), format!("_PID={pid}")]);
    }
    out
}

pub(super) fn add(records: &mut [Record], since: f64) {
    let asked = asked(records);
    if asked.is_empty() {
        return;
    }
    let since = format!("--since=@{:.0}", since - LAST_WORDS);
    let mut args = vec!["-o", "export", FIELDS, &since];
    args.extend(asked.iter().map(String::as_str));
    // Without the words the crash itself still stands.
    if let Ok(text) = crate::journal::query(&args) {
        put(records, &parse(&text));
    }
}

fn parse(text: &str) -> Lines {
    let mut out = Lines::new();
    for e in crate::records::entries(text) {
        let get = |k: &str| e.get(k).copied();
        let number = |k: &str| get(k).and_then(|v| v.parse::<f64>().ok());
        let (Some(boot), Some(pid), Some(at), Some(text)) = (
            get("_BOOT_ID"),
            get("_PID").and_then(|p| p.parse().ok()),
            number("__REALTIME_TIMESTAMP"),
            get("MESSAGE"),
        ) else {
            continue;
        };
        out.entry((boot.to_string(), pid)).or_default().push(Line {
            at: at / 1e6,
            priority: get("PRIORITY").and_then(|p| p.parse().ok()).unwrap_or(6),
            text: text.to_string(),
        });
    }
    out
}

/// Gives each crash the last words of its own process. A number given out
/// again is kept apart by the time.
pub(super) fn put(records: &mut [Record], lines: &Lines) {
    for r in records {
        let Some(own) = speaks(r).and_then(|k| lines.get(&k)) else {
            continue;
        };
        let near: Vec<&Line> = (own.iter())
            .filter(|l| (r.at - l.at).abs() <= LAST_WORDS)
            .collect();
        let texts: Vec<&str> = near.iter().map(|l| l.text.as_str()).collect();
        let fatal = || {
            let last = near.iter().rev().find(|l| l.priority <= 2)?;
            sign::fatal(&last.text)
        };
        let Some(s) = sign::said(&texts).or_else(fatal) else {
            continue;
        };
        add_sign(r, &s);
    }
}

pub(super) fn add_sign(r: &mut Record, s: &Sign) {
    let Some(p) = &mut r.process else { return };
    match &mut p.sign {
        Some(own) => own.complete(s),
        None => p.sign = Some(s.clone()),
    }
}

/// Stacks by start and process number, from the messages of systemd-coredump.
/// Of each only the functions on top are kept. The message holds line breaks,
/// so its lines are told by their form.
pub(super) fn stacks(text: &str) -> HashMap<(String, u32), Vec<String>> {
    let mut out = HashMap::new();
    for entry in text.split("__CURSOR=") {
        let field = |k: &str| (entry.lines()).find_map(|l| l.strip_prefix(k)?.strip_prefix('='));
        let (Some(boot), Some(pid)) = (
            field("_BOOT_ID"),
            field("COREDUMP_PID").and_then(|p| p.parse().ok()),
        ) else {
            continue;
        };
        let first = (entry.lines())
            .skip_while(|l| !l.contains("Stack trace of thread "))
            .skip(1)
            .take_while(|l| l.trim_start().starts_with('#'));
        let calls = sign::calls(first);
        if !calls.is_empty() {
            out.insert((boot.to_string(), pid), calls);
        }
    }
    out
}

pub(super) fn put_stacks(records: &mut [Record], stacks: &HashMap<(String, u32), Vec<String>>) {
    for r in records {
        let (Some(p), Some(Note::Crashed(signal))) = (&r.process, &r.note) else {
            continue;
        };
        let calls = stacks.get(&(r.boot.clone(), p.pid));
        if let Some(s) = calls.and_then(|c| Sign::of_calls(signal, c.clone())) {
            add_sign(r, &s);
        }
    }
}

#[cfg(test)]
#[path = "words_tests.rs"]
mod tests;
