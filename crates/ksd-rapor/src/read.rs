//! Reads a report back from its JSON form, to compare it with another one. The
//! file may have been changed or come from somewhere else, so nothing in it is
//! taken for granted.

use ksd_cozum::json::{Value, parse};
use ksd_teshis::text::Lang;

use crate::doc::{FORMAT, Unit};
use crate::words::t;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrong {
    /// No file, no access or too large.
    Unreadable,
    NotReport,
    /// Written by a newer program than this one.
    Newer,
    /// A comparison itself, or a report without anything to compare.
    Nothing,
}

pub fn explain(l: Lang, why: Wrong) -> &'static str {
    match why {
        Wrong::Unreadable => t(l, "Dosya okunamadı.", "The file could not be read."),
        Wrong::NotReport => t(
            l,
            "Bu, KITT System Doctor'ın JSON raporu değil.",
            "This is not a JSON report of KITT System Doctor.",
        ),
        Wrong::Newer => t(
            l,
            "Rapor programın daha yeni bir sürümüyle oluşturulmuş.",
            "The report was made by a newer version of the program.",
        ),
        Wrong::Nothing => t(
            l,
            "Raporda karşılaştırılacak ölçüm veya teşhis yok.",
            "The report has no measurement or diagnosis to compare.",
        ),
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Old {
    pub version: String,
    pub kind: String,
    pub title: String,
    pub language: String,
    pub created: f64,
    pub method: String,
    pub secs: f64,
    /// Start of the log that was read.
    pub log_from: Option<f64>,
    pub anonymous: bool,
    pub checked: Vec<String>,
    /// What tells one computer from another: `(key, value)`.
    pub computer: Vec<(String, String)>,
    pub metrics: Vec<OldMetric>,
    pub items: Vec<OldItem>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OldMetric {
    pub key: String,
    pub label: String,
    pub unit: Unit,
    /// `(mean, samples)`
    pub mean: Result<(f64, usize), String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OldItem {
    pub key: String,
    pub title: String,
    pub state: String,
    pub severity: String,
    pub last: Option<f64>,
    pub times: Option<f64>,
}

pub fn report(json: &str) -> Result<Old, Wrong> {
    let v = parse(json).ok_or(Wrong::NotReport)?;
    if v.get("format").text() != crate::write::JSON_NAME {
        return Err(Wrong::NotReport);
    }
    let format = v.get("format_version").number().ok_or(Wrong::NotReport)?;
    if format > f64::from(FORMAT) {
        return Err(Wrong::Newer);
    }
    let text = |v: &Value| v.text().to_string();
    let (report, measured) = (v.get("report"), v.get("measurement"));
    let mut old = Old {
        version: text(v.get("program").get("version")),
        kind: text(report.get("kind")),
        title: text(report.get("title")),
        language: text(v.get("language")),
        created: (report.get("created_unix").number()).ok_or(Wrong::NotReport)?,
        method: text(measured.get("method")),
        secs: measured.get("seconds").number().unwrap_or_default(),
        log_from: v.get("log_period").get("from_unix").number(),
        anonymous: *v.get("privacy").get("anonymized") == Value::Bool(true),
        checked: v.get("checked").list().iter().map(text).collect(),
        ..Old::default()
    };
    let mut known = |facts: &[Value]| {
        for f in facts {
            let key = f.get("key").text();
            if ["computer", "processor", "memory"].contains(&key) {
                let value = match f.get("value") {
                    Value::Number(n) => n.to_string(),
                    v => text(v),
                };
                old.computer.push((key.into(), value));
            }
        }
    };
    known(v.get("overview").list());
    for s in v.get("sections").list() {
        for b in s.get("blocks").list() {
            if b.get("id").text() == "processor" {
                known(b.get("facts").list());
            }
            for i in b.get("findings").list() {
                old.items.push(OldItem {
                    key: same_key(i.get("key").text()),
                    title: text(i.get("title")),
                    state: text(i.get("state")),
                    severity: text(i.get("severity")),
                    last: i.get("last_unix").number(),
                    times: i.get("times").number(),
                });
            }
        }
    }
    for m in v.get("metrics").list() {
        let Some(unit) = Unit::from_id(m.get("unit").text()) else {
            continue;
        };
        old.metrics.push(OldMetric {
            key: same_key(m.get("key").text()),
            label: text(m.get("label")),
            unit,
            mean: match m.get("mean").number() {
                Some(v) => Ok((v, m.get("samples").number().unwrap_or(1.0) as usize)),
                None => Err(text(m.get("unmeasured"))),
            },
        });
    }
    if old.kind == "comparison" || old.metrics.is_empty() && old.checked.is_empty() {
        return Err(Wrong::Nothing);
    }
    Ok(old)
}

/// Placeholders are numbered anew in every report, so their number says
/// nothing in another one.
pub fn same_key(key: &str) -> String {
    let mut out = String::new();
    let mut rest = key;
    while let Some(i) = rest.find('[') {
        let (before, from) = rest.split_at(i);
        out += before;
        let inner = from[1..].split_once(']');
        let numbered = inner.and_then(|(name, after)| {
            let (class, n) = name.rsplit_once('-')?;
            n.parse::<u32>().ok()?;
            Some((class, after))
        });
        match numbered {
            Some((class, after)) => {
                out += &format!("[{class}]");
                rest = after;
            }
            None => {
                out.push('[');
                rest = &from[1..];
            }
        }
    }
    out + rest
}

#[cfg(test)]
#[path = "read_tests.rs"]
mod tests;
