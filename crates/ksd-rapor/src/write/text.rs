//! Plain text for any editor, and for the preview in the window.

use super::{left_out, marks, none, view, widths, wrap};
use crate::doc::{Block, Cell, Doc, Table};

const WIDTH: usize = 100;

fn len(s: &str) -> f64 {
    s.chars().count() as f64
}

/// Nothing a terminal or an editor could take for a command.
fn plain(s: &str) -> String {
    (s.trim().chars())
        .map(|c| if c == '\n' || c == '\t' { ' ' } else { c })
        .filter(|c| !c.is_control())
        .collect()
}

fn value(c: &Cell) -> String {
    match c {
        Cell::Empty => "-".into(),
        c => plain(&c.text()),
    }
}

/// Lines that begin with `first`, the following ones below its end.
fn hang(o: &mut String, first: &str, s: &str) {
    let indent = first.chars().count();
    let lines = wrap(&plain(s), (WIDTH - indent) as f64, len);
    for (i, line) in lines.iter().enumerate() {
        if i == 0 {
            *o += first;
        } else {
            *o += &" ".repeat(indent);
        }
        *o += line;
        o.push('\n');
    }
}

pub(super) fn write(doc: &Doc) -> String {
    let mut o = String::new();
    let title = plain(&doc.title);
    o += &format!("{title}\n{}\n\n", "=".repeat(title.chars().count()));
    facts(&mut o, doc.head.iter().map(|f| (&f.label, &f.value)));
    for s in &doc.sections {
        let title = plain(&s.title);
        o += &format!("\n\n{title}\n{}\n", "-".repeat(title.chars().count()));
        for line in &s.intro {
            hang(&mut o, "", line);
        }
        for b in &s.blocks {
            o.push('\n');
            block(&mut o, b, doc);
        }
    }
    o
}

fn facts<'a>(o: &mut String, all: impl Iterator<Item = (&'a String, &'a Cell)> + Clone) {
    let wide = all.clone().map(|(l, _)| l.chars().count()).max();
    let wide = wide.unwrap_or_default().min(44);
    for (label, v) in all {
        let label = plain(label);
        hang(o, &format!("{label:<wide$} : "), &value(v));
    }
}

fn heading(o: &mut String, title: &str) {
    if !title.is_empty() {
        hang(o, "", &format!("[{}]", title));
    }
}

fn block(o: &mut String, b: &Block, doc: &Doc) {
    match b {
        Block::Facts {
            title, facts: all, ..
        } => {
            heading(o, title);
            facts(o, all.iter().map(|f| (&f.label, &f.value)));
        }
        Block::Lines { title, lines, .. } => {
            heading(o, title);
            for line in lines {
                hang(o, "- ", line);
            }
        }
        Block::Items { title, items, .. } => {
            heading(o, title);
            for (n, i) in items.iter().enumerate() {
                o.push('\n');
                hang(o, &format!("{}. ", n + 1), &i.title);
                let marks = marks(i, doc.lang);
                let line: Vec<String> = marks.iter().map(|(a, b)| format!("{a}: {b}")).collect();
                hang(o, "   ", &line.join(" | "));
                for p in &i.parts {
                    match &p.lines[..] {
                        [one] => hang(o, "   ", &format!("{}: {one}", p.label)),
                        many => {
                            hang(o, "   ", &format!("{}:", p.label));
                            for line in many {
                                hang(o, "     - ", line);
                            }
                        }
                    }
                }
            }
        }
        Block::Table(t) => {
            heading(o, &t.title);
            table(o, t, doc);
        }
        Block::Tree { title, nodes, .. } => {
            heading(o, title);
            for n in nodes {
                let mut line = format!("{} (PID {})", n.name, n.pid);
                for extra in [&n.unit, &n.note] {
                    if !extra.is_empty() {
                        line += &format!(" · {extra}");
                    }
                }
                hang(o, &format!("{}- ", "  ".repeat(n.depth.min(20))), &line);
            }
            if nodes.is_empty() {
                *o += &format!("{}\n", none(doc.lang));
            }
        }
    }
}

fn table(o: &mut String, t: &Table, doc: &Doc) {
    let v = view(t, false);
    if t.rows.is_empty() {
        *o += &format!("{}\n", none(doc.lang));
        return;
    }
    if !t.note.is_empty() {
        hang(o, "", &t.note);
    }
    if !v.rows.is_empty() {
        let need: Vec<f64> = (v.columns.iter().enumerate())
            .map(|(i, c)| {
                let cells = v.rows.iter().map(|r| len(&value(r.cells[i])));
                cells.fold(len(&c.title), f64::max)
            })
            .collect();
        let gaps = 2 * (need.len() - 1);
        let wide: Vec<usize> = widths(&need, (WIDTH - gaps) as f64)
            .into_iter()
            .map(|w| (w as usize).max(1))
            .collect();
        let numbers: Vec<bool> = v.columns.iter().map(|c| c.number).collect();
        let titles: Vec<String> = v.columns.iter().map(|c| plain(&c.title)).collect();
        row(o, &titles, &wide, &numbers);
        let rule: Vec<String> = wide.iter().map(|w| "-".repeat(*w)).collect();
        row(o, &rule, &wide, &numbers);
        for r in &v.rows {
            let cells: Vec<String> = r.cells.iter().map(|c| value(c)).collect();
            row(o, &cells, &wide, &numbers);
            for (label, text) in &r.below {
                hang(o, "    ", &format!("{label}: {text}"));
            }
        }
    }
    if let Some(more) = left_out(doc.lang, v.left_out, v.rows.len()) {
        hang(o, "", &more);
    }
}

fn row(o: &mut String, cells: &[String], wide: &[usize], numbers: &[bool]) {
    let cells: Vec<Vec<String>> = (cells.iter().zip(wide))
        .map(|(c, w)| wrap(c, *w as f64, len))
        .collect();
    let high = cells.iter().map(Vec::len).max().unwrap_or_default();
    for i in 0..high {
        let mut line = String::new();
        for ((c, w), number) in cells.iter().zip(wide).zip(numbers) {
            let text = c.get(i).map_or("", String::as_str);
            if *number {
                line += &format!("{text:>w$}  ");
            } else {
                line += &format!("{text:<w$}  ");
            }
        }
        *o += line.trim_end();
        o.push('\n');
    }
}
