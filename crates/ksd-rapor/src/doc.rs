//! A report as all formats see it: sections of facts, tables and findings in
//! one language. Every text that comes from the computer passes
//! [`crate::privacy`] before it is written.

use ksd_cozum::seal::{Origin, Target};
use ksd_teshis::text::Lang;

/// Raised when a reader of older reports would misunderstand a new one.
pub const FORMAT: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Full,
    Problems,
    Network,
    Hardware,
    Errors,
    Crash,
    Software,
    /// One finding or error, by its place in [`crate::gather::Raw::subjects`].
    Single(usize),
    Custom,
    Comparison,
}

impl Kind {
    pub fn id(self) -> &'static str {
        match self {
            Kind::Full => "full",
            Kind::Problems => "problems",
            Kind::Network => "network",
            Kind::Hardware => "hardware",
            Kind::Errors => "errors",
            Kind::Crash => "crash",
            Kind::Software => "software",
            Kind::Single(_) => "single",
            Kind::Custom => "custom",
            Kind::Comparison => "comparison",
        }
    }
}

/// How the averages came about. Only equal ones can be compared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    /// What the open window had already measured.
    Window,
    /// A measurement made for the report.
    Timed,
}

impl Method {
    pub fn id(self) -> &'static str {
        match self {
            Method::Window => "window-history",
            Method::Timed => "timed",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Meta {
    pub version: String,
    /// Seconds since 1970, like all times.
    pub created: f64,
    pub method: Method,
    /// Period the averages cover.
    pub from: f64,
    pub secs: f64,
    /// Period of the log, when it was read.
    pub log: Option<(f64, f64)>,
    pub anonymous: bool,
    /// What was looked for, so that a missing finding can be told apart from
    /// one nobody looked for.
    pub checked: Vec<&'static str>,
}

#[derive(Clone, Debug)]
pub struct Doc {
    pub lang: Lang,
    pub kind: Kind,
    pub title: String,
    pub meta: Meta,
    /// The lines below the title.
    pub head: Vec<Fact>,
    pub metrics: Vec<Metric>,
    pub sections: Vec<Section>,
    /// Ties the report to this computer; comparisons have none.
    pub origin: Option<Origin>,
    pub targets: Vec<Target>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Percent,
    Celsius,
    Bytes,
    BytesPerSec,
    Ms,
}

impl Unit {
    pub fn id(self) -> &'static str {
        match self {
            Unit::Percent => "percent",
            Unit::Celsius => "celsius",
            Unit::Bytes => "bytes",
            Unit::BytesPerSec => "bytes_per_second",
            Unit::Ms => "milliseconds",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        [
            Unit::Percent,
            Unit::Celsius,
            Unit::Bytes,
            Unit::BytesPerSec,
            Unit::Ms,
        ]
        .into_iter()
        .find(|u| u.id() == id)
    }

    pub fn text(self, l: Lang, v: f64) -> String {
        match self {
            Unit::Percent => crate::words::percent(l, v),
            Unit::Celsius => format!("{} °C", ksd_teshis::text::num(l, v, 0)),
            Unit::Bytes => crate::words::bytes(l, v),
            Unit::BytesPerSec => crate::words::rate(l, v),
            Unit::Ms => ksd_teshis::text::ms(l, v),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stat {
    pub mean: f64,
    pub min: f64,
    pub max: f64,
    /// The newest one.
    pub last: f64,
    pub samples: usize,
}

impl Stat {
    /// `None` without a single measured value; those that are not numbers mark
    /// samples that could not be taken.
    pub fn of(values: impl IntoIterator<Item = f64>) -> Option<Self> {
        let mut s = Stat {
            mean: 0.0,
            min: f64::MAX,
            max: f64::MIN,
            last: 0.0,
            samples: 0,
        };
        let mut sum = 0.0;
        for v in values.into_iter().filter(|v| v.is_finite()) {
            sum += v;
            s.samples += 1;
            s.min = s.min.min(v);
            s.max = s.max.max(v);
            s.last = v;
        }
        s.mean = sum / s.samples as f64;
        (s.samples > 0).then_some(s)
    }
}

/// One measured quantity over the period of the report.
#[derive(Clone, Debug)]
pub struct Metric {
    /// The same in every report: `cpu.load`, `disk.sda.read`.
    pub key: String,
    pub label: String,
    pub unit: Unit,
    /// The reason in words when there is no value.
    pub stat: Result<Stat, String>,
}

#[derive(Clone, Debug)]
pub struct Section {
    pub id: &'static str,
    pub title: String,
    /// What the reader has to know before the values.
    pub intro: Vec<String>,
    pub blocks: Vec<Block>,
}

#[derive(Clone, Debug)]
pub enum Block {
    Facts {
        id: &'static str,
        title: String,
        facts: Vec<Fact>,
    },
    Table(Table),
    Items {
        id: &'static str,
        title: String,
        items: Vec<Item>,
    },
    Lines {
        id: &'static str,
        title: String,
        lines: Vec<String>,
    },
    Tree {
        id: &'static str,
        title: String,
        nodes: Vec<Node>,
    },
}

#[derive(Clone, Debug)]
pub struct Fact {
    pub key: String,
    pub label: String,
    pub value: Cell,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Text(String),
    /// The value and how it reads.
    Number(f64, String),
    Time(f64),
    /// Not measured or not known, with the reason. Never a zero.
    Missing(String),
    Empty,
}

impl Cell {
    pub fn text(&self) -> String {
        match self {
            Cell::Text(s) | Cell::Number(_, s) | Cell::Missing(s) => s.clone(),
            Cell::Time(at) => crate::words::moment(*at),
            Cell::Empty => String::new(),
        }
    }

    pub fn plain(s: &str) -> Self {
        if s.is_empty() {
            Cell::Empty
        } else {
            Cell::Text(s.into())
        }
    }
}

#[derive(Clone, Debug)]
pub struct Table {
    pub id: &'static str,
    pub title: String,
    pub note: String,
    /// Rows a document to read shows; spreadsheets and data files have all.
    pub short: usize,
    pub columns: Vec<Column>,
    pub rows: Vec<Vec<Cell>>,
}

#[derive(Clone, Debug)]
pub struct Column {
    /// Names the unit too: `memory_bytes`.
    pub key: &'static str,
    pub title: String,
    pub number: bool,
    /// Too long for a column: documents put it on a line below the row.
    pub below: bool,
    /// Only in spreadsheets and data files.
    pub data: bool,
}

/// What a finding says about time. The order is the order of the report.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum When {
    /// Measured during the period of the report, or checked just now.
    Now,
    /// A resource gives all it can; no fault by itself.
    AtLimit,
    Info,
    /// Measured before, and not checked again since.
    Earlier,
    /// Happened several times; whether it goes on is not known.
    Repeating,
    Past,
}

impl When {
    pub const ALL: [When; 6] = [
        When::Now,
        When::AtLimit,
        When::Info,
        When::Earlier,
        When::Repeating,
        When::Past,
    ];

    pub fn id(self) -> &'static str {
        match self {
            When::Now => "now",
            When::AtLimit => "at-limit",
            When::Info => "info",
            When::Earlier => "earlier",
            When::Repeating => "repeating",
            When::Past => "past",
        }
    }

    pub fn is_current(self) -> bool {
        matches!(self, When::Now | When::AtLimit | When::Info)
    }

    pub fn text(self, l: Lang) -> &'static str {
        let t = |tr, en| crate::words::t(l, tr, en);
        match self {
            When::Now => t("Şu anda", "Now"),
            When::AtLimit => t("Sınırında", "At its limit"),
            When::Info => t("Bilgi", "Note"),
            When::Earlier => t("Önceki ölçüm", "Earlier measurement"),
            When::Repeating => t("Tekrarlayan", "Repeating"),
            When::Past => t("Geçmiş", "Past"),
        }
    }
}

/// A finding of the diagnosis or an error of the log.
#[derive(Clone, Debug)]
pub struct Item {
    /// Names the same problem in another report of this computer.
    pub key: String,
    pub title: String,
    pub when: When,
    /// `note`, `warning` or `serious`, and how it reads.
    pub severity: (&'static str, String),
    /// How far the evidence carries the cause; the log states no certainty.
    pub certainty: Option<(&'static str, String)>,
    pub parts: Vec<Part>,
    pub first: Option<f64>,
    pub last: Option<f64>,
    pub times: Option<usize>,
    pub minor: bool,
}

#[derive(Clone, Debug)]
pub struct Part {
    pub key: &'static str,
    pub label: String,
    pub lines: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub depth: usize,
    pub pid: u32,
    pub parent: Option<u32>,
    pub name: String,
    pub unit: String,
    pub note: String,
}
