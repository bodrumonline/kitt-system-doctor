//! The file of the black box: a ring of measurements that a crash cannot
//! spoil. Every line has its fixed place and its own check sum, so a line that
//! was only half written is lost alone and is known to be lost. The file is
//! plain text and never grows.

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::faults::{self, pci::Id};
use crate::reading::Why;
use crate::setup::Part;

/// Seconds from one measurement to the next.
pub const INTERVAL: u64 = 5;
/// Half an hour.
pub const SLOTS: usize = 360;
pub const EVENTS: usize = 128;
const HEAD: usize = 4096;
const END: usize = 4096;
const SLOT: usize = 1024;
const EVENT: usize = 512;
pub const SIZE: usize = HEAD + END + SLOTS * SLOT + EVENTS * EVENT;

const FORMAT: &str = "kitt-system-doctor-black-box 1";
pub const EXTENSION: &str = "ksdbox";
/// Devices that fit into one line.
pub const DISKS: usize = 6;
pub const CARDS: usize = 4;
pub const SLEEPERS: usize = 24;
const NAME: usize = 60;
const TEXT: usize = 400;

pub type Value = Result<f32, Why>;

/// What does not change while the recorder runs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Head {
    pub boot: String,
    /// Seconds since 1970, and since the start of the kernel.
    pub at: f64,
    pub up: f64,
    pub interval: u64,
    /// MiB.
    pub memory: u64,
    pub disks: Vec<String>,
    pub cards: Vec<Part>,
    /// Devices whose sleep is noted.
    pub sleepers: Vec<Part>,
    /// Why the kernel's messages are not noted.
    pub log: Option<Why>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Disk {
    /// Percent of the time with a request on its way.
    pub busy: Value,
    /// Mean milliseconds a request took.
    pub wait: Value,
    /// MiB per second.
    pub read: Value,
    pub written: Value,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Card {
    pub load: Value,
    /// MiB.
    pub memory: Value,
    pub celsius: Value,
    pub watts: Value,
}

/// Percent of the time in which work waited.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Waits {
    pub cpu: Value,
    pub memory: Value,
    /// Nothing at all went on.
    pub memory_all: Value,
    pub io: Value,
    pub io_all: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    /// Counts on without end; tells the order and what is missing.
    pub n: u64,
    pub at: f64,
    pub up: f64,
    /// The computer slept since the one before.
    pub slept: bool,
    pub cpu: Value,
    pub celsius: Value,
    /// MiB still to be had, and MiB in swap.
    pub free: Value,
    pub swap: Value,
    pub waits: Waits,
    pub disks: Vec<Disk>,
    pub cards: Vec<Card>,
    /// One letter for each sleeper, see [`state`].
    pub power: String,
}

/// A message of the kernel, noted because the log itself may come too late to
/// the disk.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub n: u64,
    pub at: f64,
    pub up: f64,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tape {
    pub head: Head,
    /// Oldest first.
    pub samples: Vec<Sample>,
    pub events: Vec<Event>,
    /// When it was stopped in order; nothing after a crash.
    pub ended: Option<(f64, f64)>,
    /// Lines that were not whole.
    pub damaged: usize,
}

const WHYS: [(Why, &str); 9] = [
    (Why::NoBaseline, "first"),
    (Why::PermissionDenied, "denied"),
    (Why::Asleep, "asleep"),
    (Why::Resting, "resting"),
    (Why::NotReported, "none"),
    (Why::ReadFailed, "failed"),
    (Why::TimedOut, "timeout"),
    (Why::NoTarget, "idle"),
    (Why::NotAsked, "skipped"),
];

fn why_word(w: Why) -> &'static str {
    let found = WHYS.iter().find(|(k, _)| *k == w);
    found.map_or("none", |(_, s)| s)
}

/// The word of the kernel for how a device sleeps, as one letter.
pub fn state(word: &str) -> char {
    match word {
        "active" => 'A',
        "suspended" => 'S',
        "suspending" => 's',
        "resuming" => 'r',
        "error" => 'E',
        "unsupported" => '-',
        _ => '?',
    }
}

fn number(v: Value) -> String {
    match v {
        Ok(v) if v.is_finite() => {
            let s = format!("{v:.1}");
            s.strip_suffix(".0").map(String::from).unwrap_or(s)
        }
        Ok(_) => why_word(Why::ReadFailed).into(),
        Err(why) => why_word(why).into(),
    }
}

fn value(s: &str) -> Option<Value> {
    if let Some((why, _)) = WHYS.iter().find(|(_, w)| *w == s) {
        return Some(Err(*why));
    }
    let v: f32 = s.parse().ok()?;
    v.is_finite().then_some(Ok(v))
}

fn numbers(all: &[Value]) -> String {
    let all: Vec<String> = all.iter().map(|v| number(*v)).collect();
    all.join(",")
}

fn values<const N: usize>(s: &str) -> Option<[Value; N]> {
    let all: Vec<Value> = s.split(',').map(value).collect::<Option<_>>()?;
    all.try_into().ok()
}

/// FNV-1a: finds a torn line, keeps out nobody.
fn sum(s: &str) -> u32 {
    let step = |h: u32, b: u8| (h ^ u32::from(b)).wrapping_mul(0x0100_0193);
    s.bytes().fold(0x811c_9dc5, step)
}

/// Brings a line to its length. One that does not fit is left empty: no line
/// may reach into the next.
fn seal(line: &str, size: usize) -> Vec<u8> {
    let whole = format!("{line}\t#{:08x}", sum(line));
    let mut out = if whole.len() < size {
        whole.into_bytes()
    } else {
        Vec::new()
    };
    out.resize(size - 1, b' ');
    out.push(b'\n');
    out
}

enum Line<'a> {
    Empty,
    Broken,
    Whole(Fields<'a>),
}

struct Fields<'a>(&'a str);

impl<'a> Fields<'a> {
    fn get(&self, key: &str) -> Option<&'a str> {
        let of = |f: &'a str| f.strip_prefix(key)?.strip_prefix('=');
        self.0.split('\t').find_map(of)
    }

    fn all(&self, key: &str) -> Vec<&'a str> {
        (0..)
            .map_while(|i| self.get(&format!("{key}{i}")))
            .collect()
    }

    fn time(&self, key: &str) -> Option<f64> {
        let v: f64 = self.get(key)?.parse().ok()?;
        (v.is_finite() && v >= 0.0).then_some(v)
    }

    fn count(&self, key: &str) -> Option<u64> {
        self.get(key)?.parse().ok()
    }
}

fn open(bytes: &[u8]) -> Line<'_> {
    let Ok(s) = std::str::from_utf8(bytes) else {
        return Line::Broken;
    };
    let s = s.trim_end_matches([' ', '\n']);
    if s.is_empty() {
        return Line::Empty;
    }
    match s.rsplit_once("\t#") {
        Some((line, mark)) if u32::from_str_radix(mark, 16) == Ok(sum(line)) => {
            Line::Whole(Fields(line))
        }
        _ => Line::Broken,
    }
}

/// Text from outside must not look like a field or a line.
fn plain(s: &str, most: usize) -> String {
    let mut out = String::new();
    for c in s.chars() {
        let c = if c.is_control() { ' ' } else { c };
        if out.len() + c.len_utf8() > most {
            break;
        }
        out.push(c);
    }
    out
}

fn part_line(p: &Part) -> String {
    let (id, name) = (p.id, plain(&p.name, NAME));
    let ids = format!("{:04x}:{:04x}:{:04x}", id.vendor, id.device, id.class);
    format!("{}|{ids}|{name}", plain(&p.bdf, 16))
}

fn part(s: &str) -> Option<Part> {
    let mut f = s.splitn(3, '|');
    let (bdf, ids, name) = (f.next()?, f.next()?, f.next()?);
    let ids: Vec<u16> = (ids.split(':'))
        .map(|v| u16::from_str_radix(v, 16).ok())
        .collect::<Option<_>>()?;
    let [vendor, device, class] = ids[..] else {
        return None;
    };
    Some(Part {
        bdf: bdf.into(),
        id: Id {
            vendor,
            device,
            class,
        },
        name: name.into(),
    })
}

impl Head {
    fn line(&self) -> String {
        let mut s = format!(
            "{FORMAT}\tboot={}\tat={:.1}\tup={:.1}\tinterval={}\tmemory={}\tlog={}",
            plain(&self.boot, 40),
            self.at,
            self.up,
            self.interval,
            self.memory,
            self.log.map_or("noted", why_word),
        );
        for (i, d) in self.disks.iter().take(DISKS).enumerate() {
            s += &format!("\tdisk{i}={}", plain(d, 32));
        }
        for (i, c) in self.cards.iter().take(CARDS).enumerate() {
            s += &format!("\tcard{i}={}", part_line(c));
        }
        for (i, p) in self.sleepers.iter().take(SLEEPERS).enumerate() {
            s += &format!("\tpci{i}={}", part_line(p));
        }
        s
    }

    fn read(f: &Fields) -> Option<Self> {
        let parts = |k| f.all(k).into_iter().map(part).collect::<Option<_>>();
        if f.0.split('\t').next() != Some(FORMAT) {
            return None;
        }
        Some(Self {
            boot: f.get("boot")?.into(),
            at: f.time("at")?,
            up: f.time("up")?,
            interval: f.count("interval").filter(|i| (1..=3600).contains(i))?,
            memory: f.count("memory")?,
            disks: f.all("disk").into_iter().map(String::from).collect(),
            cards: parts("card")?,
            sleepers: parts("pci")?,
            log: WHYS
                .iter()
                .find(|(_, w)| Some(*w) == f.get("log"))
                .map(|(w, _)| *w),
        })
    }

    /// A whole new file with no measurement in it.
    pub fn file(&self) -> Vec<u8> {
        let mut out = seal(&self.line(), HEAD);
        out.extend(blank(END));
        out.extend((0..SLOTS).flat_map(|_| blank(SLOT)));
        out.extend((0..EVENTS).flat_map(|_| blank(EVENT)));
        out
    }
}

fn blank(size: usize) -> Vec<u8> {
    let mut out = vec![b' '; size];
    out[size - 1] = b'\n';
    out
}

impl Sample {
    fn line(&self) -> String {
        let w = &self.waits;
        let mut s = format!(
            "n={}\tat={:.1}\tup={:.1}\tcpu={}\tcelsius={}\tfree={}\tswap={}\twaits={}\tpower={}",
            self.n,
            self.at,
            self.up,
            number(self.cpu),
            number(self.celsius),
            number(self.free),
            number(self.swap),
            numbers(&[w.cpu, w.memory, w.memory_all, w.io, w.io_all]),
            plain(&self.power, SLEEPERS),
        );
        if self.slept {
            s += "\tslept=1";
        }
        for (i, d) in self.disks.iter().take(DISKS).enumerate() {
            let all = [d.busy, d.wait, d.read, d.written];
            s += &format!("\tdisk{i}={}", numbers(&all));
        }
        for (i, c) in self.cards.iter().take(CARDS).enumerate() {
            let all = [c.load, c.memory, c.celsius, c.watts];
            s += &format!("\tcard{i}={}", numbers(&all));
        }
        s
    }

    fn read(f: &Fields) -> Option<Self> {
        let one = |k| value(f.get(k)?);
        let [cpu, memory, memory_all, io, io_all] = values(f.get("waits")?)?;
        let disk = |s| {
            let [busy, wait, read, written] = values(s)?;
            Some(Disk {
                busy,
                wait,
                read,
                written,
            })
        };
        let card = |s| {
            let [load, memory, celsius, watts] = values(s)?;
            Some(Card {
                load,
                memory,
                celsius,
                watts,
            })
        };
        Some(Self {
            n: f.count("n")?,
            at: f.time("at")?,
            up: f.time("up")?,
            slept: f.get("slept").is_some(),
            cpu: one("cpu")?,
            celsius: one("celsius")?,
            free: one("free")?,
            swap: one("swap")?,
            waits: Waits {
                cpu,
                memory,
                memory_all,
                io,
                io_all,
            },
            disks: f.all("disk").into_iter().map(disk).collect::<Option<_>>()?,
            cards: f.all("card").into_iter().map(card).collect::<Option<_>>()?,
            power: f.get("power")?.into(),
        })
    }

    /// Its place in the file and what belongs there.
    pub fn slot(&self) -> (u64, Vec<u8>) {
        let i = (self.n % SLOTS as u64) as usize;
        ((HEAD + END + i * SLOT) as u64, seal(&self.line(), SLOT))
    }
}

impl Event {
    pub fn new(n: u64, at: f64, up: f64, text: &str) -> Self {
        let text = plain(text, TEXT);
        Self { n, at, up, text }
    }

    pub fn slot(&self) -> (u64, Vec<u8>) {
        let i = (self.n % EVENTS as u64) as usize;
        let line = format!(
            "n={}\tat={:.3}\tup={:.3}\ttext={}",
            self.n, self.at, self.up, self.text
        );
        let start = HEAD + END + SLOTS * SLOT + i * EVENT;
        (start as u64, seal(&line, EVENT))
    }

    fn read(f: &Fields) -> Option<Self> {
        Some(Self {
            n: f.count("n")?,
            at: f.time("at")?,
            up: f.time("up")?,
            text: f.get("text")?.into(),
        })
    }
}

/// The note that the recorder was stopped in order.
pub fn end(at: f64, up: f64) -> (u64, Vec<u8>) {
    let line = format!("ended\tat={at:.1}\tup={up:.1}");
    (HEAD as u64, seal(&line, END))
}

impl Tape {
    /// `None` when this is no file of the black box or its first line is gone.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let Line::Whole(first) = open(bytes.get(..HEAD)?) else {
            return None;
        };
        let head = Head::read(&first)?;
        let (end, rest) = bytes[HEAD..].split_at_checked(END)?;
        let (samples, events) = rest.split_at_checked(SLOTS * SLOT).unwrap_or((rest, &[]));
        let mut damaged = 0;
        let ended = match open(end) {
            Line::Whole(f) => f.time("at").zip(f.time("up")),
            Line::Empty => None,
            Line::Broken => {
                damaged += 1;
                None
            }
        };
        let mut samples = lines(samples, SLOT, Sample::read, &mut damaged);
        let mut events = lines(events, EVENT, Event::read, &mut damaged);
        samples.sort_by_key(|s| s.n);
        events.sort_by_key(|e| e.n);
        Some(Self {
            head,
            samples,
            events,
            ended,
            damaged,
        })
    }

    pub fn load(path: &Path) -> io::Result<Self> {
        let broken = || io::Error::from(io::ErrorKind::InvalidData);
        if !fs::symlink_metadata(path)?.is_file() {
            return Err(broken());
        }
        let mut bytes = Vec::with_capacity(SIZE);
        let file = fs::File::open(path)?;
        file.take(SIZE as u64 + 1).read_to_end(&mut bytes)?;
        if bytes.len() > SIZE {
            return Err(broken());
        }
        Self::parse(&bytes).ok_or_else(broken)
    }

    /// Seconds since the start of the kernel of its last measurement.
    pub fn last(&self) -> f64 {
        self.samples.last().map_or(self.head.up, |s| s.up)
    }
}

fn lines<T>(
    bytes: &[u8],
    size: usize,
    read: impl Fn(&Fields) -> Option<T>,
    damaged: &mut usize,
) -> Vec<T> {
    let mut out = Vec::new();
    for slot in bytes.chunks(size) {
        let one = match open(slot) {
            Line::Empty => continue,
            Line::Broken => None,
            Line::Whole(f) => read(&f),
        };
        match one {
            Some(v) => out.push(v),
            None => *damaged += 1,
        }
    }
    out
}

/// Where the recorder keeps its files.
pub fn folder() -> PathBuf {
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute());
    let home = || PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    state
        .unwrap_or_else(|| home().join(".local/state"))
        .join("kitt-system-doctor/black-box")
}

/// Files of the recorder and their sizes, oldest first.
pub fn files(folder: &Path) -> io::Result<Vec<(PathBuf, u64)>> {
    let entries = match fs::read_dir(folder) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        entries => entries?,
    };
    let own = |p: &Path| p.extension().is_some_and(|e| e == EXTENSION);
    let mut out: Vec<(PathBuf, u64)> = (entries.flatten())
        .filter(|e| own(&e.path()))
        .filter_map(|e| Some((e.path(), e.metadata().ok().filter(|m| m.is_file())?.len())))
        .collect();
    out.sort();
    Ok(out)
}

/// Recordings without an end of starts before this one, oldest first, unless
/// their last measurement was before `since`.
pub fn cut_short(folder: &Path, since: f64) -> io::Result<Vec<Tape>> {
    let now = faults::current_boot();
    let young = |p: &Path| {
        let written = fs::metadata(p).ok().and_then(|m| m.modified().ok());
        let at = written.and_then(|t| t.duration_since(UNIX_EPOCH).ok());
        at.is_none_or(|t| t.as_secs_f64() >= since)
    };
    Ok((files(folder)?.iter())
        .filter(|(p, _)| young(p))
        .filter_map(|(p, _)| Tape::load(p).ok())
        .filter(|t| t.ended.is_none() && t.head.boot != now)
        .collect())
}

/// All that is kept, oldest first, and how many files could not be read.
pub fn all(folder: &Path) -> io::Result<(Vec<Tape>, usize)> {
    let files = files(folder)?;
    let mut tapes: Vec<Tape> = (files.iter())
        .filter_map(|(p, _)| Tape::load(p).ok())
        .collect();
    let lost = files.len() - tapes.len();
    tapes.sort_by(|a, b| a.head.at.total_cmp(&b.head.at));
    Ok((tapes, lost))
}

#[cfg(test)]
#[path = "tape_tests.rs"]
mod tests;
