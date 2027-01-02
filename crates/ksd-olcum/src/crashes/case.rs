//! A log written down as text, for the tests of every crate. What the journal
//! has in fields stands in braces behind the program; the rest goes through the
//! same steps as a log that was read.

use std::collections::HashMap;

use super::desktop::{self, Line, Lines, STOPPED};
use super::{Process, Source, join, words};
use crate::faults::from_case;
use crate::records::{Log, Note, Record, SYSTEM};

/// Records up to this priority are read without being asked for.
const READ: u8 = 4;

/// Reads `BOOT PRIORITY SECONDS PROGRAM{pid=N …}: MESSAGE`. `crash=SIGNAL` is the
/// end of a program, `failed=RESULT unit=NAME` that of a service.
pub fn read(text: &str) -> Log {
    let mut log = from_case(text);
    let mut said: words::Lines = HashMap::new();
    let (mut crashes, mut lines) = (Vec::new(), Vec::new());
    let mut kept = Vec::new();
    for mut r in std::mem::take(&mut log.records) {
        // The journal is asked by the identifier of a start, which has this form.
        let id: String = r.boot.bytes().map(|b| format!("{b:02x}")).collect();
        r.boot = format!("{id:0>32}");
        let Some((program, fields)) = r.program.split_once('{') else {
            if r.kernel || r.priority <= READ || SYSTEM.contains(&r.program.as_str()) {
                kept.push(r);
            }
            continue;
        };
        let fields: Vec<(&str, &str)> = (fields.trim_end_matches('}').split(' '))
            .filter_map(|w| w.split_once('='))
            .collect();
        let get = |k: &str| fields.iter().find(|(n, _)| *n == k).map(|(_, v)| *v);
        let text = |k: &str| get(k).unwrap_or("").to_string();
        let pid = get("pid").and_then(|p| p.parse().ok()).unwrap_or(0);
        let uid = get("uid").and_then(|u| u.parse().ok());
        let mut own = Record {
            uid,
            user: uid.is_some_and(|u| u != 0),
            unit: get("unit").map(str::to_string),
            program: program.to_string(),
            ..r.clone()
        };
        if let Some(signal) = get("crash") {
            own.note = Some(Note::Crashed(signal.to_string()));
            own.process = Some(Process {
                pid,
                sources: vec![Source::ApportLog],
                ..Process::default()
            });
            crashes.push(own);
            continue;
        }
        if let Some(result) = get("failed") {
            own.note = Some(Note::Failed(result.to_string()));
            kept.push(own);
            continue;
        }
        said.entry((r.boot.clone(), pid))
            .or_default()
            .push(words::Line {
                at: r.at,
                priority: r.priority,
                text: r.text.clone(),
            });
        let stopped = r
            .text
            .starts_with("Stopped target graphical-session.target");
        let gone = r.text.starts_with("Removed session ");
        lines.push(Line {
            boot: r.boot.clone(),
            at: r.at,
            pid,
            uid,
            unit: text("scope"),
            user_unit: text("unit"),
            about: String::new(),
            id: match () {
                () if stopped => STOPPED.into(),
                () if gone => desktop::SESSION_GONE.into(),
                () => String::new(),
            },
            text: r.text.clone(),
        });
        if r.priority <= READ {
            own.unit = None;
            kept.push(own);
        }
    }
    log.records = kept;
    join(&mut log.records, crashes);
    words::put(&mut log.records, &said);
    let lines = Lines {
        own: lines.clone(),
        ends: lines.clone(),
        words: lines,
    };
    desktop::put(&mut log.records, &lines);
    log
}
