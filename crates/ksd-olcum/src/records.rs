//! Journal records with the fields systemd and the kernel give them, for the
//! analysis of errors. Read once when the user asks, never in the background.

use std::collections::{HashMap, HashSet};
use std::fs;

use crate::crashes::{self, Gap, Process, Source, sign};
use crate::faults;
use crate::journal;
use crate::reading::Why;
use crate::tape::{self, Event, Tape};

const FIELDS: &str = "--output-fields=MESSAGE,PRIORITY,SYSLOG_IDENTIFIER,_COMM,_TRANSPORT,MESSAGE_ID,UNIT,USER_UNIT,_SYSTEMD_UNIT,_SYSTEMD_USER_UNIT,UNIT_RESULT,EXIT_CODE,EXIT_STATUS,JOB_RESULT,COREDUMP_EXE,COREDUMP_SIGNAL_NAME,COREDUMP_UNIT,COREDUMP_USER_UNIT,COREDUMP_PID,_UID";
/// Without the message, which holds the calls of every thread, and without the
/// command line, environment and memory the journal has of the same crash.
const CRASH_FIELDS: &str = "--output-fields=PRIORITY,MESSAGE_ID,COREDUMP_EXE,COREDUMP_SIGNAL_NAME,COREDUMP_UNIT,COREDUMP_USER_UNIT,COREDUMP_PID,COREDUMP_TIMESTAMP";

// Documented in systemd's `sd-messages.h`; they never change.
const STARTED: &str = "39f53479d3a045ac8e11786248231fbf";
const STARTING: &str = "7d4958e842da4a758f6c1cdc7b36dcc5";
const UNIT_FAILED: &str = "d9b373ed55a64feb8242e02dbe79a49c";
const START_FAILED: &str = "be02cf6855d2428ba40df7e9d022f03d";
const EXITED: &str = "98e322203f7a4ed290d09fe03c09fe15";
pub(crate) const CRASHED: &str = "fc2e22bc6ee647b6b90729ab34a250b1";

/// What systemd itself says with a record.
#[derive(Clone, Debug, PartialEq)]
pub enum Note {
    /// The unit ended with this result, e.g. `exit-code` or `timeout`.
    Failed(String),
    /// Starting it did not work, e.g. `failed` or `dependency`.
    NotStarted(String),
    /// Its main process ended: `exited`, `killed` or `dumped`, and the status.
    Exited(String, String),
    /// A program crashed on this signal.
    Crashed(String),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Record {
    /// Seconds since 1970.
    pub at: f64,
    /// Seconds since the start of the kernel.
    pub up: f64,
    pub boot: String,
    /// 0 emergency … 3 error, 4 warning … 7 debug.
    pub priority: u8,
    pub kernel: bool,
    pub program: String,
    /// The unit the record is about or comes from.
    pub unit: Option<String>,
    pub user: bool,
    /// Who wrote it; of a unit of a user that user's own systemd.
    pub uid: Option<u32>,
    pub note: Option<Note>,
    /// Of a crash: the process it was.
    pub process: Option<Process>,
    pub text: String,
}

#[derive(Clone, Debug, Default)]
pub struct Log {
    /// Oldest first.
    pub records: Vec<Record>,
    /// Command of each unit that `systemd-run` made, by unit name.
    pub commands: HashMap<String, String>,
    /// Without membership in `adm` the kernel's records stay hidden.
    pub kernel: Option<Why>,
    /// Starts in the order they ran.
    pub order: Vec<String>,
    /// Messages of the kernel in `records` that only the black box kept, by
    /// start.
    pub boxed: HashMap<String, Vec<Event>>,
    /// What is missing among the crashes of programs.
    pub gaps: Vec<Gap>,
}

/// Programs that tell about the system as a whole.
pub(crate) const SYSTEM: [&str; 3] = ["systemd-shutdown", "systemd-journald", "systemd-oomd"];

const KERNEL: [&str; 7] = [
    "_TRANSPORT=kernel",
    "+",
    "SYSLOG_IDENTIFIER=systemd-shutdown",
    "+",
    "SYSLOG_IDENTIFIER=systemd-journald",
    "+",
    "SYSLOG_IDENTIFIER=systemd-oomd",
];

/// Records of the kernel, failures systemd reports and errors of programs from
/// `since` until now.
pub fn read(since: f64) -> Result<Log, Why> {
    let mut out = read_kernel(since)?;
    let notes = [UNIT_FAILED, START_FAILED, EXITED].map(|id| format!("MESSAGE_ID={id}"));
    let notes: Vec<&str> = notes.iter().map(String::as_str).collect();
    let units = export(&notes, since)?;
    let programs = export(&["--priority=err"], since)?;

    out.records.extend(parse(&units));
    let others = parse(&programs).into_iter();
    out.records.extend(
        others.filter(|r| !r.kernel && r.note.is_none() && !SYSTEM.contains(&r.program.as_str())),
    );
    out.records.sort_by(|a, b| a.at.total_cmp(&b.at));

    let made = |r: &Record| matches!(r.note, Some(Note::Failed(_) | Note::NotStarted(_)));
    if out.records.iter().any(made) {
        // The start may lie before the period, its failure inside.
        let ids = [STARTED, STARTING].map(|id| format!("MESSAGE_ID={id}"));
        let started = export(&[&ids[0], &ids[1]], since - 86_400.0)?;
        out.commands = commands(&started);
    }
    crashes::desktop::add(&mut out.records, since);
    Ok(out)
}

/// The kernel and system records and the crashes of programs: enough for the
/// faults of devices and what they struck.
pub fn read_kernel(since: f64) -> Result<Log, Why> {
    let text = export(&KERNEL, since)?;
    let mut records = parse(&text);
    // Even a quiet kernel writes some during start, but not every hour.
    let hidden = !records.iter().any(|r| r.kernel) && journal::kernel_hidden();
    let order = order(&records);
    let spans = crashes::spans(&records);
    records.retain(|r| match r.kernel {
        true => r.priority <= 4 || known(&r.text) || faults::needed(&r.text),
        false => SYSTEM.contains(&r.program.as_str()),
    });
    let mut log = Log {
        records,
        kernel: hidden.then_some(Why::PermissionDenied),
        order,
        ..Log::default()
    };
    if let Ok(cut) = tape::cut_short(&tape::folder(), since) {
        complete(&mut log, &cut);
    }
    let dumped = parse(&export_with(
        CRASH_FIELDS,
        &[&format!("MESSAGE_ID={CRASHED}")],
        since,
    )?);
    log.gaps = crashes::add(&mut log.records, dumped, &spans, since);
    Ok(log)
}

/// Adds what the kernel wrote after the last record that reached the disk.
pub fn complete(log: &mut Log, tapes: &[Tape]) {
    for t in tapes {
        let boot = &t.head.boot;
        if !log.order.contains(boot) {
            continue;
        }
        let own = |r: &&Record| r.boot == *boot;
        let end = (log.records.iter().filter(own)).fold(0.0, |m: f64, r| m.max(r.up));
        let new: Vec<Event> = (t.events.iter())
            .filter(|e| e.up > end + 0.001)
            .cloned()
            .collect();
        let last = log.records.iter().rposition(|r| r.boot == *boot);
        let mut at = last.map_or_else(
            || log.records.partition_point(|r| r.at < t.head.at),
            |i| i + 1,
        );
        for e in &new {
            let record = Record {
                at: e.at,
                up: e.up,
                boot: boot.clone(),
                priority: 3,
                kernel: true,
                program: "kernel".into(),
                text: e.text.clone(),
                ..Record::default()
            };
            log.records.insert(at, record);
            at += 1;
        }
        if !new.is_empty() {
            log.boxed.entry(boot.clone()).or_default().extend(new);
        }
    }
}

/// What the kernel wrote of errors and faults in this start since `since`,
/// oldest first. Cheap enough to ask for again and again.
pub fn kernel_errors(since: f64) -> Result<Vec<Record>, Why> {
    let since = format!("--since=@{since:.0}");
    let fields = "--output-fields=MESSAGE,PRIORITY,_TRANSPORT";
    let args = [
        "-b",
        "-n500",
        "-o",
        "export",
        fields,
        &since,
        "_TRANSPORT=kernel",
    ];
    let mut all = parse(&journal::query(&args)?);
    all.retain(|r| r.priority <= 3 || faults::line::line(&r.text).is_some());
    Ok(all)
}

/// The last records of one start, of all programs, oldest first.
pub fn tail(boot: &str, count: usize) -> Result<Vec<Record>, Why> {
    if !faults::is_boot(boot) {
        return Err(Why::NoTarget);
    }
    let (boot, count) = (format!("_BOOT_ID={boot}"), format!("-n{count}"));
    let text = journal::query(&["-o", "export", FIELDS, &count, &boot])?;
    Ok(parse(&text))
}

/// The journal keeps the order things happened in, whatever the clock said.
fn order(records: &[Record]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for r in records {
        if !r.boot.is_empty() && out.last() != Some(&r.boot) && !out.contains(&r.boot) {
            out.push(r.boot.clone());
        }
    }
    out
}

fn known(text: &str) -> bool {
    journal::kernel(text).is_some()
        || faults::read(text).is_some()
        || text.contains("reset succeeded")
        || text.starts_with("oom-kill:")
        // Only a remark to the kernel; a program that catches its signals leaves
        // no other record.
        || sign::fallen(text).is_some()
        || sign::is_torn(text)
        || text.contains("apparmor=\"DENIED\"")
}

fn export(matches: &[&str], since: f64) -> Result<String, Why> {
    export_with(FIELDS, matches, since)
}

fn export_with(fields: &str, matches: &[&str], since: f64) -> Result<String, Why> {
    let since = format!("--since=@{since:.0}");
    let mut args = vec!["-o", "export", fields, &since];
    args.extend(matches);
    journal::query(&args)
}

/// `KEY=value` lines, an empty line after each record. A value that holds a
/// line break comes as `KEY`, its length in eight bytes and the value; such a
/// record is read as far as its lines allow.
pub(crate) fn entries(text: &str) -> impl Iterator<Item = HashMap<&str, &str>> {
    text.split("\n\n").map(|entry| {
        entry
            .lines()
            .filter_map(|l| l.split_once('='))
            .filter(|(k, _)| k.bytes().all(|b| b.is_ascii_uppercase() || b == b'_'))
            .collect()
    })
}

fn parse(text: &str) -> Vec<Record> {
    entries(text)
        .filter_map(|e| {
            let get = |k: &str| e.get(k).copied().filter(|v| !v.is_empty());
            let own = |k: &str| get(k).unwrap_or("").to_string();
            let note = match get("MESSAGE_ID") {
                Some(UNIT_FAILED) => Some(Note::Failed(own("UNIT_RESULT"))),
                Some(START_FAILED) => Some(Note::NotStarted(own("JOB_RESULT"))),
                Some(EXITED) => Some(Note::Exited(own("EXIT_CODE"), own("EXIT_STATUS"))),
                Some(CRASHED) => Some(Note::Crashed(own("COREDUMP_SIGNAL_NAME"))),
                _ => None,
            };
            let crashed = matches!(note, Some(Note::Crashed(_)));
            let user = if crashed {
                get("COREDUMP_USER_UNIT")
            } else {
                get("USER_UNIT").or(get("_SYSTEMD_USER_UNIT").filter(|_| get("UNIT").is_none()))
            };
            let unit = if crashed {
                user.or(get("COREDUMP_UNIT"))
            } else {
                user.or(get("UNIT")).or(get("_SYSTEMD_UNIT"))
            };
            let text = get("MESSAGE").unwrap_or("");
            let program = match get("COREDUMP_EXE").filter(|_| crashed) {
                Some(path) => path.rsplit('/').next().unwrap_or(path),
                None => get("SYSLOG_IDENTIFIER").or(get("_COMM")).unwrap_or(""),
            };
            let written = get("__REALTIME_TIMESTAMP")?.parse::<f64>().ok()? / 1e6;
            // A dump takes time; the crash lies before the record of it.
            let ended = get("COREDUMP_TIMESTAMP").filter(|_| crashed);
            let ended = ended.and_then(|t| t.parse::<f64>().ok()).map(|t| t / 1e6);
            let late = ended.map_or(0.0, |t| (written - t).max(0.0));
            let process = get("COREDUMP_PID").filter(|_| crashed);
            let process = process.and_then(|p| p.parse().ok()).map(|pid| Process {
                pid,
                sources: vec![Source::Coredump],
                ..Process::default()
            });
            let text = match (&process, &note) {
                (Some(p), Some(Note::Crashed(s))) if text.is_empty() => {
                    format!("{program} (PID {}): {s}", p.pid)
                }
                _ => text.trim().to_string(),
            };
            Some(Record {
                at: written - late,
                up: (get("__MONOTONIC_TIMESTAMP"))
                    .and_then(|t| t.parse::<f64>().ok())
                    .map_or(0.0, |t| t / 1e6 - late),
                boot: own("_BOOT_ID"),
                priority: get("PRIORITY").and_then(|p| p.parse().ok()).unwrap_or(6),
                // Programs write into the kernel's buffer as well while the
                // journal is closed, above all during shutdown.
                kernel: get("_TRANSPORT") == Some("kernel") && program == "kernel",
                program: program.to_string(),
                unit: unit.map(str::to_string),
                user: user.is_some(),
                uid: get("_UID").and_then(|u| u.parse().ok()),
                note: note.map(|n| result_from(n, &text)),
                process,
                text,
            })
        })
        .collect()
}

/// Older versions of systemd name the result only in the sentence.
fn result_from(note: Note, text: &str) -> Note {
    match note {
        Note::Failed(r) if r.is_empty() => {
            let quoted = text.split('\'').nth(1).unwrap_or("");
            Note::Failed(quoted.to_string())
        }
        n => n,
    }
}

/// From `Started NAME - [systemd-run] COMMAND.`
fn commands(text: &str) -> HashMap<String, String> {
    entries(text)
        .filter_map(|e| {
            let command = e.get("MESSAGE")?.split_once("[systemd-run] ")?.1;
            let unit = e.get("USER_UNIT").or(e.get("UNIT"))?;
            Some((
                unit.to_string(),
                command.trim_end_matches('.').trim().to_string(),
            ))
        })
        .collect()
}

/// What can be checked at this moment, to tell a present error from an old one.
#[derive(Clone, Debug, Default)]
pub struct Present {
    /// File systems for data that are mounted read-only, e.g. `sda1`.
    pub read_only: HashSet<String>,
    /// Ports where a USB device is set up, e.g. `1-2.4`.
    pub usb: HashSet<String>,
}

pub fn present() -> Present {
    let usb = fs::read_dir("/sys/bus/usb/devices")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    let mounts = fs::read_to_string("/proc/mounts").unwrap_or_default();
    Present {
        read_only: read_only(&mounts),
        usb,
    }
}

fn read_only(mounts: &str) -> HashSet<String> {
    mounts
        .lines()
        .filter_map(|l| {
            let mut words = l.split(' ');
            let device = words.next()?.strip_prefix("/dev/")?;
            let kind = words.nth(1)?;
            let ro = words
                .next()?
                .split(',')
                // Newer kernels keep `rw` after an error and add their own word.
                .any(|o| o == "ro" || o == "emergency_ro");
            (ro && ["ext4", "xfs", "btrfs", "f2fs"].contains(&kind)).then(|| device.to_string())
        })
        .collect()
}

#[cfg(test)]
#[path = "records_tests.rs"]
mod tests;
