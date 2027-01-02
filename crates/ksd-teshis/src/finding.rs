use std::ops::Deref;

use ksd_olcum::schedule::local_time;

use crate::evidence::Source;
use crate::text::{Lang, Text, mbit, num, text};

/// How far the evidence carries the stated cause. The measurements listed as
/// evidence are facts either way.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Certainty {
    /// The evidence does not single out a cause.
    Unknown,
    /// Fits the measurements, but so would other causes.
    Likely,
    /// Independent measurements agree and the usual alternatives are ruled out.
    Strong,
    /// The kernel or device states it directly.
    Proven,
}

impl Certainty {
    pub fn text(self, l: Lang) -> &'static str {
        match (self, l) {
            (Certainty::Unknown, Lang::Tr) => "Kanıt yetersiz",
            (Certainty::Unknown, Lang::En) => "Not enough evidence",
            (Certainty::Likely, Lang::Tr) => "Olası neden",
            (Certainty::Likely, Lang::En) => "Possible cause",
            (Certainty::Strong, Lang::Tr) => "Güçlü kanıt",
            (Certainty::Strong, Lang::En) => "Strong evidence",
            (Certainty::Proven, Lang::Tr) => "Kesin kanıt",
            (Certainty::Proven, Lang::En) => "Proven",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// Worth knowing; not a problem by itself.
    Note,
    Warning,
    Serious,
}

impl Severity {
    pub fn text(self, l: Lang) -> &'static str {
        match (self, l) {
            (Severity::Note, Lang::Tr) => "Bilgi",
            (Severity::Note, Lang::En) => "Note",
            (Severity::Warning, Lang::Tr) => "Uyarı",
            (Severity::Warning, Lang::En) => "Warning",
            (Severity::Serious, Lang::Tr) => "Ciddi",
            (Severity::Serious, Lang::En) => "Serious",
        }
    }
}

/// A responsible party: how to call it, and where it can be found when it is
/// a process or unit of this machine.
#[derive(Clone, Debug, PartialEq)]
pub struct Who {
    pub text: Text,
    pub source: Option<Source>,
    /// Filled when the real originator could not be measured: everybody it
    /// could be, most likely first. None of them is proven.
    pub candidates: Vec<Who>,
}

impl Deref for Who {
    type Target = Text;
    fn deref(&self) -> &Text {
        &self.text
    }
}

impl From<Text> for Who {
    fn from(text: Text) -> Self {
        Self {
            text,
            source: None,
            candidates: Vec::new(),
        }
    }
}

/// What a finding is about, so that its page can be opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    Process(u32),
    /// A systemd service or application scope.
    Unit {
        name: String,
        user: bool,
    },
    Cpu,
    Memory,
    /// Device as in [`ksd_olcum::disks::DiskInfo::name`].
    Disk(String),
    /// PCI address.
    Gpu(String),
    /// Interface name.
    Network(String),
    Usb,
    /// Warnings of the kernel, for what has no page of its own.
    KernelLog,
}

/// What a finding says about the state of the machine. Severity alone cannot:
/// a serious record of yesterday is no problem of this moment, and a resource
/// at its limit is no fault.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Standing {
    /// Harms something now.
    Problem,
    /// A resource gives all it can, and nothing was seen to suffer from it.
    AtLimit,
    /// Worth knowing.
    Info,
    /// Only a log remembers it.
    Past,
}

/// A device whose last recovery failed in the start that still runs. No
/// measurement shows that it goes on, so it stands with the past, but it must
/// not look like something that is over.
pub const UNRECOVERED: &str = "kernel-unrecovered";
/// Findings that come from the system log.
const RECORDED: [&str; 9] = [
    "usb",
    "mouse",
    "freeze",
    "unclean-end",
    "kernel-record",
    UNRECOVERED,
    "oom",
    "oom-limit",
    "wifi-drops",
];
const LIMITS: [&str; 5] = ["link-full", "gpu-full", "cpu-full", "single-core", "vram"];

/// When and over how long the values were taken.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Taken {
    /// Seconds since 1970.
    pub at: f64,
    /// Rates and loads are averages over this time.
    pub secs: f64,
}

impl Taken {
    pub fn text(&self, l: Lang) -> String {
        let clock = local_time(self.at).map_or(String::new(), |(_, _, _, h, m, s)| {
            format!("{h:02}:{m:02}:{s:02}")
        });
        let secs = num(l, self.secs, 0);
        match l {
            Lang::Tr => format!("{clock} · hız ve yük değerleri {secs} saniyenin ortalaması"),
            Lang::En => format!("{clock} · rates and loads are averages of {secs} seconds"),
        }
    }
}

/// How many findings there are of each standing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub serious: usize,
    pub warnings: usize,
    pub at_limit: usize,
    /// Not among `past`.
    pub unrecovered: usize,
    pub past: usize,
}

#[derive(Clone, Debug)]
pub struct Finding {
    pub id: &'static str,
    pub severity: Severity,
    pub problem: Text,
    /// `None`: no process or service on this machine is responsible, or none
    /// could be identified; `cause` says which.
    pub responsible: Option<Who>,
    pub cause: Text,
    pub certainty: Certainty,
    /// Measured facts only. Conclusions belong in `cause`.
    pub evidence: Vec<Text>,
    pub impact: Text,
    /// What the measurements cannot tell apart or could not see.
    pub open: Vec<Text>,
    pub remedies: Vec<Text>,
    pub places: Vec<Place>,
}

/// Who uses the network, measured over the observation.
#[derive(Clone, Debug)]
pub struct Consumer {
    pub who: Who,
    pub rx_bps: f64,
    pub tx_bps: f64,
    /// Also has UDP traffic, which is not part of the two rates.
    pub partial: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    /// Most serious first.
    pub findings: Vec<Finding>,
    /// Checked without finding a problem, with the measured value.
    pub fine: Vec<Text>,
    /// Could not be checked, and why.
    pub unmeasured: Vec<Text>,
    pub consumers: Vec<Consumer>,
    /// Everything closed applications left running, also when it is too small
    /// to be a problem.
    pub leftovers: Vec<Leftover>,
    pub taken: Taken,
}

#[derive(Clone, Debug)]
pub struct Leftover {
    pub who: Who,
    pub place: Place,
    pub facts: Text,
}

const LABELS: [(&str, &str); 9] = [
    ("Sorumlu", "Responsible"),
    ("Neden", "Cause"),
    ("Kesinlik", "Certainty"),
    ("Ölçülen", "Measured"),
    ("Etkisi", "Impact"),
    ("Bilinmeyen", "Unknown"),
    ("Çözüm", "What to do"),
    ("Adaylar", "Candidates"),
    ("Zaman", "Time"),
];

pub fn label(i: usize, l: Lang) -> &'static str {
    match l {
        Lang::Tr => LABELS[i].0,
        Lang::En => LABELS[i].1,
    }
}

impl Finding {
    pub fn standing(&self) -> Standing {
        if RECORDED.contains(&self.id) {
            Standing::Past
        } else if self.severity > Severity::Note {
            Standing::Problem
        } else if LIMITS.contains(&self.id) {
            Standing::AtLimit
        } else {
            Standing::Info
        }
    }

    pub fn unrecovered(&self) -> bool {
        self.id == UNRECOVERED
    }

    /// Severity, except where it would sound like a present fault.
    pub fn label(&self, l: Lang) -> &'static str {
        match self.standing() {
            Standing::AtLimit => t(l, "Sınırında", "At its limit"),
            Standing::Past if self.unrecovered() => t(l, "Kurtarılamadı", "Not recovered"),
            Standing::Past => t(l, "Geçmiş olay", "Past event"),
            Standing::Problem | Standing::Info => self.severity.text(l),
        }
    }

    pub fn candidates(&self) -> &[Who] {
        self.responsible.as_ref().map_or(&[], |w| &w.candidates)
    }

    /// `(label, lines)` in reading order; both the window and the command
    /// line show a finding this way.
    pub fn parts(&self, l: Lang, taken: Taken) -> Vec<(&'static str, Vec<String>)> {
        let all = |t: &[Text]| t.iter().map(|t| t.get(l).to_string()).collect::<Vec<_>>();
        let nobody = text!(
            "Bu bilgisayarda belirlenmiş bir sorumlu yok",
            "None identified on this computer"
        );
        let unproven = text!(
            "Ölçülemedi. Aşağıdakiler yalnızca aday; hiçbiri doğrulanmadı.",
            "Could not be measured. Those below are only candidates; none is confirmed."
        );
        let who = match &self.responsible {
            None => &nobody,
            Some(w) if w.candidates.is_empty() => &w.text,
            Some(_) => &unproven,
        };
        let candidates = self.candidates().iter().map(|c| c.get(l).to_string());
        let time = if self.standing() == Standing::Past {
            t(
                l,
                "Geçmiş olay; bilgi sistem günlüğünden",
                "Past event, taken from the system log",
            )
            .to_string()
        } else {
            taken.text(l)
        };
        let parts = [
            vec![who.get(l).to_string()],
            vec![self.cause.get(l).to_string()],
            vec![self.certainty.text(l).to_string()],
            all(&self.evidence),
            vec![self.impact.get(l).to_string()],
            all(&self.open),
            all(&self.remedies),
            candidates.collect(),
            vec![time],
        ]
        .into_iter()
        .enumerate()
        .filter(|(_, lines)| !lines.is_empty())
        .map(|(i, lines)| (label(i, l), lines))
        .collect();
        candidates_second(parts)
    }
}

/// The candidates belong right below the statement that nobody is proven.
fn candidates_second(
    mut parts: Vec<(&'static str, Vec<String>)>,
) -> Vec<(&'static str, Vec<String>)> {
    if let Some(i) = parts
        .iter()
        .position(|(l, _)| [LABELS[7].0, LABELS[7].1].contains(l))
    {
        parts[..=i][1..].rotate_right(1);
    }
    parts
}

fn t(l: Lang, tr: &'static str, en: &'static str) -> &'static str {
    if l == Lang::Tr { tr } else { en }
}

impl Report {
    pub fn summary(&self) -> Summary {
        let mut s = Summary::default();
        for f in &self.findings {
            match (f.standing(), f.severity) {
                (Standing::Problem, Severity::Serious) => s.serious += 1,
                (Standing::Problem, _) => s.warnings += 1,
                (Standing::AtLimit, _) => s.at_limit += 1,
                (Standing::Past, _) if f.unrecovered() => s.unrecovered += 1,
                (Standing::Past, _) => s.past += 1,
                (Standing::Info, _) => {}
            }
        }
        s
    }

    /// The whole report as plain text, for the command line and for copying.
    pub fn to_text(&self, l: Lang) -> String {
        let t = |tr, en| t(l, tr, en);
        let mut out = format!("{}: {}\n", t("Ölçüm", "Measured"), self.taken.text(l));
        if self.findings.is_empty() {
            out += t(
                "Ölçülenler arasında sorun bulunmadı.\n",
                "No problem was found in what was measured.\n",
            );
        }
        for (i, f) in self.findings.iter().enumerate() {
            out += &format!("{}. {} [{}]\n", i + 1, f.problem.get(l), f.label(l));
            for (name, lines) in f.parts(l, self.taken) {
                for (n, line) in lines.iter().enumerate() {
                    let name = if n == 0 { name } else { "" };
                    out += &format!("   {name:<12} {line}\n");
                }
            }
            out.push('\n');
        }
        if !self.consumers.is_empty() {
            out += t("Ağı kullananlar\n", "Network users\n");
            for c in &self.consumers {
                let udp = if c.partial { " + UDP" } else { "" };
                let (rx, tx) = (mbit(l, c.rx_bps), mbit(l, c.tx_bps));
                out += &format!("   ↓ {rx:>14}  ↑ {tx:>14}  {}{udp}\n", c.who.get(l));
            }
        }
        for (title, lines) in [
            (t("Sorun görülmeyenler", "Checked and fine"), &self.fine),
            (t("Ölçülemeyenler", "Not measured"), &self.unmeasured),
        ] {
            if !lines.is_empty() {
                out += &format!("{title}\n");
                out.extend(lines.iter().map(|x| format!("   {}\n", x.get(l))));
            }
        }
        out
    }
}
