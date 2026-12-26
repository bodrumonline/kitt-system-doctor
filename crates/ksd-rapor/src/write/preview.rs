//! The report as lines for the window, so that it can be read before it is
//! saved or copied.

use super::{left_out, marks, none, view};
use crate::doc::{Block, Cell, Doc, Table};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Title,
    Section,
    Heading,
    Text,
    Dim,
    /// A label and its value.
    Fact,
    Header,
    Row,
    Item,
    Tree,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub look: Look,
    pub label: String,
    pub text: String,
    pub depth: usize,
    /// Only for the lines of a table.
    pub cells: Vec<Field>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub text: String,
    /// Part of the width, all of a table being 1.
    pub share: f32,
    pub right: bool,
}

impl Line {
    fn new(look: Look, text: impl Into<String>) -> Self {
        Self {
            look,
            label: String::new(),
            text: text.into(),
            depth: 0,
            cells: Vec::new(),
        }
    }

    fn fact(label: &str, text: impl Into<String>, depth: usize) -> Self {
        Self {
            label: label.into(),
            depth,
            ..Self::new(Look::Fact, text)
        }
    }
}

fn value(c: &Cell) -> String {
    match c {
        Cell::Empty => "-".into(),
        c => c.text(),
    }
}

/// With `all`, also what only spreadsheets and data files hold.
pub fn lines(doc: &Doc, all: bool) -> Vec<Line> {
    let mut o = vec![Line::new(Look::Title, &doc.title)];
    let facts = |f: &crate::doc::Fact| Line::fact(&f.label, value(&f.value), 0);
    o.extend(doc.head.iter().map(facts));
    for s in &doc.sections {
        o.push(Line::new(Look::Section, &s.title));
        o.extend(s.intro.iter().map(|i| Line::new(Look::Dim, i)));
        for b in &s.blocks {
            let (title, before) = (title(b), o.len());
            match b {
                Block::Facts { facts: f, .. } => o.extend(f.iter().map(facts)),
                Block::Lines { lines, .. } => {
                    o.extend(lines.iter().map(|l| Line::new(Look::Text, l)));
                }
                Block::Items { items, .. } => {
                    for i in items {
                        o.push(Line::new(Look::Item, &i.title));
                        let marks = marks(i, doc.lang);
                        let marks: Vec<String> =
                            marks.iter().map(|(a, b)| format!("{a}: {b}")).collect();
                        o.push(Line {
                            depth: 1,
                            ..Line::new(Look::Dim, marks.join(" · "))
                        });
                        let parts = i.parts.iter();
                        o.extend(parts.map(|p| Line::fact(&p.label, p.lines.join("\n"), 1)));
                    }
                }
                Block::Table(t) => table(&mut o, t, doc, all),
                Block::Tree { nodes, .. } => o.extend(nodes.iter().map(|n| {
                    let extra = [&n.unit, &n.note].into_iter().filter(|e| !e.is_empty());
                    let extra: String = extra.map(|e| format!(" · {e}")).collect();
                    Line {
                        depth: n.depth,
                        ..Line::new(Look::Tree, format!("{} (PID {}){extra}", n.name, n.pid))
                    }
                })),
            }
            if o.len() == before {
                o.push(Line::new(Look::Dim, none(doc.lang)));
            }
            if !title.is_empty() {
                o.insert(before, Line::new(Look::Heading, title));
            }
        }
    }
    o
}

fn title(b: &Block) -> &str {
    match b {
        Block::Table(t) => &t.title,
        Block::Facts { title, .. }
        | Block::Items { title, .. }
        | Block::Lines { title, .. }
        | Block::Tree { title, .. } => title,
    }
}

fn table(o: &mut Vec<Line>, t: &Table, doc: &Doc, all: bool) {
    if t.rows.is_empty() {
        return;
    }
    if !t.note.is_empty() {
        o.push(Line::new(Look::Dim, &t.note));
    }
    let v = view(t, all);
    if !v.rows.is_empty() {
        // A long cell wraps; it must not take the width of the others.
        let need: Vec<f32> = (v.columns.iter().enumerate())
            .map(|(i, c)| {
                let cells = v.rows.iter().map(|r| value(r.cells[i]).chars().count());
                let most = cells.max().unwrap_or_default().max(c.title.chars().count());
                most.clamp(4, 40) as f32
            })
            .collect();
        let sum: f32 = need.iter().sum();
        let line = |look, cells: Vec<String>| Line {
            cells: (cells.into_iter().enumerate())
                .map(|(i, text)| Field {
                    text,
                    share: need[i] / sum,
                    right: v.columns[i].number,
                })
                .collect(),
            ..Line::new(look, "")
        };
        let titles = v.columns.iter().map(|c| c.title.clone()).collect();
        o.push(line(Look::Header, titles));
        for r in &v.rows {
            o.push(line(Look::Row, r.cells.iter().map(|c| value(c)).collect()));
            o.extend(r.below.iter().map(|(l, text)| Line::fact(l, text, 1)));
        }
    }
    if let Some(more) = left_out(doc.lang, v.left_out, v.rows.len()) {
        o.push(Line::new(Look::Dim, more));
    }
}
