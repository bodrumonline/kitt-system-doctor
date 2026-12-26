//! The formats a report can be saved in. All of them are made here, without
//! another program and without the internet.

mod json;
mod markdown;
mod pdf;
mod preview;
mod repair;
mod text;
mod xlsx;
mod zip;

use ksd_teshis::text::Lang;

pub use preview::{Field, Line, Look, lines};
pub use repair::for_repair;

use crate::doc::{Cell, Column, Doc, Item, Table};
use crate::words::{moment, t};
pub(crate) use json::NAME as JSON_NAME;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Markdown,
    Pdf,
    Xlsx,
    Json,
    Text,
    /// The JSON report under the name the Repair Center and assistants know.
    Report,
}

impl Format {
    pub const ALL: [Format; 6] = [
        Format::Markdown,
        Format::Pdf,
        Format::Xlsx,
        Format::Json,
        Format::Text,
        Format::Report,
    ];

    pub fn extension(self) -> &'static str {
        match self {
            Format::Markdown => "md",
            Format::Pdf => "pdf",
            Format::Xlsx => "xlsx",
            Format::Json => "json",
            Format::Text => "txt",
            Format::Report => "ksdreport",
        }
    }

    pub fn from_extension(s: &str) -> Option<Self> {
        let s = s.to_ascii_lowercase();
        Self::ALL.into_iter().find(|f| f.extension() == s)
    }

    pub fn text(self, l: Lang) -> &'static str {
        match self {
            Format::Markdown => "Markdown (.md)",
            Format::Pdf => "PDF (.pdf)",
            Format::Xlsx => "Excel (.xlsx)",
            Format::Json => "JSON (.json)",
            Format::Text => t(l, "Düz metin (.txt)", "Plain text (.txt)"),
            Format::Report => t(
                l,
                "Teşhis dosyası (.ksdreport)",
                "Diagnosis file (.ksdreport)",
            ),
        }
    }
}

pub fn write(doc: &Doc, format: Format) -> Vec<u8> {
    match format {
        Format::Markdown => markdown::write(doc).into_bytes(),
        Format::Pdf => pdf::write(doc),
        Format::Xlsx => xlsx::write(doc),
        Format::Json | Format::Report => json::write(doc).into_bytes(),
        Format::Text => text::write(doc).into_bytes(),
    }
}

/// The request to an AI and the report below it, for the clipboard.
pub fn for_ai(doc: &Doc) -> String {
    format!("{}\n\n{}", crate::request(doc.lang), markdown::write(doc))
}

/// A table as documents to read show it.
struct View<'a> {
    columns: Vec<&'a Column>,
    rows: Vec<Row<'a>>,
    /// Rows that only spreadsheets and data files have.
    left_out: usize,
}

struct Row<'a> {
    cells: Vec<&'a Cell>,
    /// Long values that go on lines of their own.
    below: Vec<(&'a str, String)>,
}

/// With `all`, every row and value; what has no column goes below its row.
fn view(table: &Table, all: bool) -> View<'_> {
    let shown = |c: &Column| !c.data && !c.below;
    let short = if all { usize::MAX } else { table.short };
    let rows = (table.rows.iter())
        .take(short)
        .map(|r| {
            let cells = || r.iter().zip(&table.columns);
            Row {
                cells: cells().filter(|(_, c)| shown(c)).map(|(v, _)| v).collect(),
                below: (cells().filter(|(v, c)| (c.below || all && c.data) && **v != Cell::Empty))
                    .map(|(v, c)| (c.title.as_str(), v.text()))
                    .collect(),
            }
        })
        .collect();
    View {
        columns: table.columns.iter().filter(|c| shown(c)).collect(),
        rows,
        left_out: table.rows.len().saturating_sub(short),
    }
}

fn left_out(l: Lang, n: usize, shown: usize) -> Option<String> {
    let more = shown > 0;
    (n > 0).then(|| match l {
        Lang::Tr => format!(
            "{n} satır {}bu biçimde yazılmadı; hepsi Excel ve JSON biçimlerinde.",
            if more { "daha " } else { "" }
        ),
        Lang::En => format!(
            "{n} {}rows are not written in this format; Excel and JSON have all.",
            if more { "more " } else { "" }
        ),
    })
}

fn none(l: Lang) -> &'static str {
    t(l, "Kayıt yok.", "Nothing to list.")
}

/// State, weight, certainty and times of a finding, for the line below its
/// title.
fn marks(i: &Item, l: Lang) -> Vec<(&'static str, String)> {
    let mut out = vec![
        (t(l, "Durum", "State"), i.when.text(l).to_string()),
        (t(l, "Önem", "Severity"), i.severity.1.clone()),
    ];
    if let Some((_, c)) = &i.certainty {
        out.push((t(l, "Kesinlik", "Certainty"), c.clone()));
    }
    out.extend(i.first.map(|v| (t(l, "İlk", "First"), moment(v))));
    out.extend(i.last.map(|v| (t(l, "Son", "Last"), moment(v))));
    out.extend(i.times.map(|v| (t(l, "Kez", "Times"), v.to_string())));
    out
}

/// Shares `total` among columns: narrow ones get what they need, the others an
/// equal part of the rest.
fn widths(need: &[f64], total: f64) -> Vec<f64> {
    if need.iter().sum::<f64>() <= total {
        return need.to_vec();
    }
    let mut out = need.to_vec();
    let mut order: Vec<usize> = (0..need.len()).collect();
    order.sort_by(|a, b| need[*a].total_cmp(&need[*b]));
    let mut rest = total;
    for (done, i) in order.iter().enumerate() {
        out[*i] = need[*i].min(rest / (need.len() - done) as f64);
        rest -= out[*i];
    }
    out
}

/// Breaks at spaces; what is longer than a line is cut where it has to be.
fn wrap(s: &str, width: f64, measure: impl Fn(&str) -> f64) -> Vec<String> {
    let mut out = Vec::new();
    for part in s.split('\n') {
        let mut line = String::new();
        for word in part.split_whitespace() {
            let longer = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if measure(&longer) <= width {
                line = longer;
                continue;
            }
            if !line.is_empty() {
                out.push(std::mem::take(&mut line));
            }
            for c in word.chars() {
                line.push(c);
                if measure(&line) > width && line.chars().count() > 1 {
                    line.pop();
                    out.push(std::mem::replace(&mut line, c.to_string()));
                }
            }
        }
        out.push(line);
    }
    out
}

#[cfg(test)]
#[path = "write_tests.rs"]
mod tests;
