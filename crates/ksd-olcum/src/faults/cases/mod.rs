//! Cases of graphics faults with what a correct reading of them finds. Tests
//! of several crates include this file; see `README.md` beside it.

use super::{Log, Note, Process, from_case};

macro_rules! cases {
    ($($name:literal),* $(,)?) => {
        &[$(($name, include_str!(concat!($name, ".txt")))),*]
    };
}

pub const FILES: &[(&str, &str)] = cases![
    "recorded/amd_engine_and_full_resets",
    "synthetic/amd_full_reset_failed",
    "synthetic/amd_newer_wording",
    "synthetic/amd_parser_without_reset",
    "synthetic/amd_process_identity",
    "synthetic/amd_recovery_not_recorded",
    "synthetic/amd_two_cards",
    "synthetic/amd_two_events",
    "synthetic/intel_i915_without_answer",
    "synthetic/intel_xe_reset_done",
    "synthetic/intel_xe_reset_failed",
    "synthetic/mixed_vendors",
    "synthetic/nvidia_lost",
    "synthetic/nvidia_nouveau_killed",
    "synthetic/nvidia_program_error",
    "synthetic/nvidia_xid_timeout",
];

pub const RECORDED: &str = "recorded/amd_engine_and_full_resets";

/// Worked, failed, without an answer.
pub type Resets = [usize; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Recovered,
    Failed,
    Unknown,
}

/// How a crash belongs to the hangs of the graphics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bond {
    Confirmed,
    Likely,
    Near,
    Apart,
}

#[derive(Clone, Debug)]
pub struct Gpu {
    pub bdf: String,
    pub driver: String,
    pub events: usize,
    pub timeouts: usize,
    pub engine: Resets,
    pub full: Resets,
    pub outcome: End,
}

#[derive(Clone, Debug)]
pub struct Crash {
    pub boot: String,
    pub at: f64,
    pub program: String,
    pub signal: String,
    pub pid: u32,
    pub started: Option<f64>,
    pub report: Option<String>,
    pub touched: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct Case {
    pub name: &'static str,
    pub text: &'static str,
    pub source: String,
    pub real: bool,
    pub gpus: Vec<Gpu>,
    /// Start of the computer and process number.
    pub links: Vec<(String, u32, Bond)>,
    pub crashes: Vec<Crash>,
    pub log: Log,
}

pub fn all() -> Vec<Case> {
    FILES.iter().map(|(name, text)| read(name, text)).collect()
}

pub fn case(name: &str) -> Case {
    let found = all().into_iter().find(|c| c.name == name);
    found.unwrap_or_else(|| panic!("no case {name}"))
}

/// Panics on anything it does not understand: a case that is read only in part
/// would prove nothing.
fn read(name: &'static str, text: &'static str) -> Case {
    let mut log = from_case(text);
    let lines = text.lines().filter(|l| !l.starts_with('#')).count();
    assert_eq!(
        log.records.len(),
        lines,
        "{name}: a record is not understood"
    );
    let mut crashes = Vec::new();
    for r in &mut log.records {
        let Some((program, words)) = r.program.split_once('{') else {
            continue;
        };
        let words = words.strip_suffix('}').expect(name);
        let get = |key: &str| {
            let mut pairs = words.split(' ').filter_map(|w| w.split_once('='));
            pairs.find(|(k, _)| *k == key).map(|(_, v)| v)
        };
        let number = |key: &str| get(key).map(|v| v.parse::<f64>().expect(name));
        let crash = Crash {
            boot: r.boot.clone(),
            at: r.at,
            program: program.to_string(),
            signal: get("crash").expect(name).to_string(),
            pid: get("pid").expect(name).parse().expect(name),
            started: number("started"),
            report: get("report").map(str::to_string),
            touched: number("touched"),
        };
        r.process = Some(Process {
            pid: crash.pid,
            started: crash.started,
            ..Process::default()
        });
        r.note = Some(Note::Crashed(crash.signal.clone()));
        r.program = crash.program.clone();
        crashes.push(crash);
    }
    let mut out = Case {
        name,
        text,
        source: String::new(),
        real: false,
        gpus: vec![],
        links: vec![],
        crashes,
        log,
    };
    for l in text.lines().filter_map(|l| l.strip_prefix("#: ")) {
        let (key, rest) = l.split_once(' ').expect(name);
        match key {
            "source" => out.source = rest.to_string(),
            "real-hardware" => out.real = rest == "yes",
            "gpu" => out.gpus.push(gpu(name, rest)),
            "link" => out.links.push(link(name, rest)),
            _ => panic!("{name}: {key} is no word of the head"),
        }
    }
    out
}

fn gpu(name: &str, text: &str) -> Gpu {
    let words: Vec<&str> = text.split(' ').collect();
    let [bdf, driver, values @ ..] = words.as_slice() else {
        panic!("{name}: {text}");
    };
    let get = |key: &str| -> &str {
        let mut pairs = values.iter().filter_map(|w| w.split_once('='));
        let found = pairs.find(|(k, _)| *k == key).map(|(_, v)| v);
        found.unwrap_or_else(|| panic!("{name}: no {key}"))
    };
    let count = |key: &str| get(key).parse::<usize>().expect(name);
    let resets = |key: &str| -> Resets {
        let all: Vec<usize> = (get(key).split('/'))
            .map(|n| n.parse().expect(name))
            .collect();
        all.try_into().expect(name)
    };
    Gpu {
        bdf: bdf.to_string(),
        driver: driver.to_string(),
        events: count("events"),
        timeouts: count("timeouts"),
        engine: resets("engine"),
        full: resets("full"),
        outcome: match get("outcome") {
            "recovered" => End::Recovered,
            "failed" => End::Failed,
            "unknown" => End::Unknown,
            x => panic!("{name}: outcome {x}"),
        },
    }
}

fn link(name: &str, text: &str) -> (String, u32, Bond) {
    let (process, bond) = text.split_once(' ').expect(name);
    let (boot, pid) = process.split_once('/').expect(name);
    let bond = match bond {
        "confirmed" => Bond::Confirmed,
        "likely" => Bond::Likely,
        "near" => Bond::Near,
        "apart" => Bond::Apart,
        x => panic!("{name}: link {x}"),
    };
    (boot.to_string(), pid.parse().expect(name), bond)
}
