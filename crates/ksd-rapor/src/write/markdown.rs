//! Markdown: headings, lists and tables that both people and language models
//! read without help.

use super::{left_out, marks, none, view};
use crate::doc::{Block, Cell, Doc, Item, Table};

pub(super) fn write(doc: &Doc) -> String {
    let mut o = format!("# {}\n\n", plain(&doc.title));
    for f in &doc.head {
        o += &format!("- **{}:** {}\n", plain(&f.label), value(&f.value));
    }
    for s in &doc.sections {
        o += &format!("\n## {}\n", plain(&s.title));
        for line in &s.intro {
            o += &format!("\n{}\n", plain(line));
        }
        for b in &s.blocks {
            block(&mut o, b, doc);
        }
    }
    o
}

fn heading(o: &mut String, title: &str) {
    if !title.is_empty() {
        *o += &format!("\n### {}\n", plain(title));
    }
    o.push('\n');
}

fn block(o: &mut String, b: &Block, doc: &Doc) {
    match b {
        Block::Facts { title, facts, .. } => {
            heading(o, title);
            for f in facts {
                *o += &format!("- **{}:** {}\n", plain(&f.label), value(&f.value));
            }
        }
        Block::Lines { title, lines, .. } => {
            heading(o, title);
            for line in lines {
                *o += &format!("- {}\n", plain(line));
            }
        }
        Block::Items { title, items, .. } => {
            heading(o, title);
            for (n, i) in items.iter().enumerate() {
                item(o, n + 1, i, doc);
            }
        }
        Block::Table(t) => {
            heading(o, &t.title);
            table(o, t, doc);
        }
        Block::Tree { title, nodes, .. } => {
            heading(o, title);
            for n in nodes {
                let indent = "  ".repeat(n.depth);
                *o += &format!("{indent}- {} (PID {})", plain(&n.name), n.pid);
                for extra in [&n.unit, &n.note] {
                    if !extra.is_empty() {
                        *o += &format!(" · {}", plain(extra));
                    }
                }
                o.push('\n');
            }
            if nodes.is_empty() {
                *o += &format!("{}\n", none(doc.lang));
            }
        }
    }
}

fn item(o: &mut String, n: usize, i: &Item, doc: &Doc) {
    *o += &format!("#### {n}. {}\n\n", plain(&i.title));
    for (label, text) in marks(i, doc.lang) {
        *o += &format!("- **{label}:** {}\n", plain(&text));
    }
    for p in &i.parts {
        match &p.lines[..] {
            [one] => *o += &format!("- **{}:** {}\n", plain(&p.label), plain(one)),
            many => {
                *o += &format!("- **{}:**\n", plain(&p.label));
                for line in many {
                    *o += &format!("  - {}\n", plain(line));
                }
            }
        }
    }
    o.push('\n');
}

fn table(o: &mut String, t: &Table, doc: &Doc) {
    let v = view(t, false);
    if t.rows.is_empty() {
        *o += &format!("{}\n", none(doc.lang));
        return;
    }
    if !t.note.is_empty() {
        *o += &format!("{}\n\n", plain(&t.note));
    }
    if !v.rows.is_empty() {
        // A table cannot hold a line of its own, so long values are columns.
        let below: Vec<&str> = (t.columns.iter().filter(|c| c.below))
            .map(|c| c.title.as_str())
            .collect();
        let mut line = String::from("|");
        let mut rule = String::from("|");
        for c in &v.columns {
            line += &format!(" {} |", plain(&c.title));
            rule += if c.number { " ---: |" } else { " --- |" };
        }
        for title in &below {
            line += &format!(" {} |", plain(title));
            rule += " --- |";
        }
        *o += &format!("{line}\n{rule}\n");
        for r in &v.rows {
            o.push('|');
            for c in &r.cells {
                *o += &format!(" {} |", value(c));
            }
            for title in &below {
                let text = r.below.iter().find(|(t, _)| t == title);
                *o += &format!(" {} |", text.map_or(String::new(), |(_, s)| plain(s)));
            }
            o.push('\n');
        }
    }
    if let Some(more) = left_out(doc.lang, v.left_out, v.rows.len()) {
        *o += &format!("\n{more}\n");
    }
}

fn value(c: &Cell) -> String {
    match c {
        Cell::Missing(s) => format!("_{}_", plain(s)),
        c => plain(&c.text()),
    }
}

/// Text that stays text: nothing in a log line may become a heading, a link, a
/// column or HTML.
fn plain(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    let mut before = ' ';
    let mut chars = s.trim().chars().peekable();
    while let Some(c) = chars.next() {
        let next = chars.peek().copied().unwrap_or(' ');
        match c {
            '\n' | '\r' | '\t' => o.push(' '),
            c if c.is_control() => {}
            '\\' | '|' | '*' | '`' => o.extend(['\\', c]),
            // Within a word it is only a letter.
            '_' if !(before.is_alphanumeric() && next.is_alphanumeric()) => o.push_str("\\_"),
            ']' if next == '(' || next == '[' || next == ':' => o.push_str("\\]"),
            '<' => o.push_str("&lt;"),
            '&' if next == '#' || next.is_ascii_alphabetic() => o.push_str("&amp;"),
            '>' if o.is_empty() => o.push_str("\\>"),
            '#' if o.is_empty() => o.push_str("\\#"),
            // Only a list with a space behind it.
            '+' | '-' if o.is_empty() && next == ' ' => o.extend(['\\', c]),
            c => o.push(c),
        }
        before = c;
    }
    o
}
