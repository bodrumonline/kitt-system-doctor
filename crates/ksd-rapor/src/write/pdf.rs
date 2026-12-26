//! A PDF with its own fonts, so that it looks the same everywhere.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write as _;

use flate2::Compression;
use flate2::write::ZlibEncoder;

use super::{left_out, marks, none, view, widths, wrap};
use crate::doc::{Block, Cell, Doc, Fact, Item, Node, Table, When};
use crate::words::{moment, t};

/// Noto Sans, cut to the letters of European languages by
/// `scripts/pdf_font.py`.
const FONTS: [&[u8]; 2] = [
    include_bytes!("../../font/regular.ttf"),
    include_bytes!("../../font/bold.ttf"),
];

/// A4 in points.
const PAPER: (f64, f64) = (595.28, 841.89);
const LEFT: f64 = 48.0;
const WIDTH: f64 = PAPER.0 - 2.0 * LEFT;
const TOP: f64 = PAPER.1 - 62.0;
const BOTTOM: f64 = 54.0;

type Color = (f64, f64, f64);
const INK: Color = (0.13, 0.15, 0.18);
const SOFT: Color = (0.42, 0.45, 0.50);
const BLUE: Color = (0.12, 0.31, 0.47);
const LINE: Color = (0.82, 0.85, 0.88);
const SHADE: Color = (0.955, 0.965, 0.975);
const WHITE: Color = (1.0, 1.0, 1.0);

struct Font {
    data: &'static [u8],
    glyphs: BTreeMap<char, u16>,
    /// Per thousand of the font size.
    wide: Vec<f64>,
    ascent: f64,
    descent: f64,
    bounds: [f64; 4],
}

impl Font {
    fn read(data: &'static [u8]) -> Self {
        let table = |name: &[u8]| -> &'static [u8] {
            let count = usize::from(u16_at(data, 4));
            (0..count)
                .map(|i| 12 + 16 * i)
                .find(|r| data.get(*r..r + 4) == Some(name))
                .and_then(|r| {
                    let (at, size) = (u32_at(data, r + 8), u32_at(data, r + 12));
                    data.get(at as usize..(at + size) as usize)
                })
                .unwrap_or_default()
        };
        let (head, cmap, hmtx, hhea) = (
            table(b"head"),
            table(b"cmap"),
            table(b"hmtx"),
            table(b"hhea"),
        );
        let scale = 1000.0 / f64::from(u16_at(head, 18).max(1));
        let signed = |t: &[u8], at| f64::from(u16_at(t, at) as i16) * scale;
        let mut glyphs = BTreeMap::new();
        // The script writes a single table of format 12.
        for i in 0..u32_at(cmap, 24) as usize {
            let g = 28 + 12 * i;
            let (from, to, first) = (u32_at(cmap, g), u32_at(cmap, g + 4), u32_at(cmap, g + 8));
            for c in from..=to {
                if let Some(ch) = char::from_u32(c) {
                    glyphs.insert(ch, (first + c - from) as u16);
                }
            }
        }
        Self {
            data,
            glyphs,
            wide: (0..hmtx.len() / 4)
                .map(|i| f64::from(u16_at(hmtx, 4 * i)) * scale)
                .collect(),
            ascent: signed(hhea, 4),
            descent: signed(hhea, 6),
            bounds: [36, 38, 40, 42].map(|at| signed(head, at)),
        }
    }

    fn glyph(&self, c: char) -> u16 {
        let missing = || self.glyphs.get(&'?').copied().unwrap_or_default();
        self.glyphs.get(&c).copied().unwrap_or_else(missing)
    }

    fn width(&self, s: &str, size: f64) -> f64 {
        let of = |c| self.wide.get(usize::from(self.glyph(c))).unwrap_or(&600.0);
        s.chars().map(of).sum::<f64>() * size / 1000.0
    }
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    b.get(at..at + 2)
        .map_or(0, |b| u16::from_be_bytes([b[0], b[1]]))
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from(u16_at(b, at)) << 16 | u32::from(u16_at(b, at + 2))
}

/// Signs the fonts do not have, in signs they have.
fn plain(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.trim_end().chars() {
        match c {
            '→' => o.push('›'),
            '←' => o.push('‹'),
            '≥' => o += ">=",
            '≤' => o += "<=",
            '≈' => o.push('~'),
            '−' => o.push('-'),
            '\t' | '\u{a0}' | '\u{202f}' => o.push(' '),
            '\n' => o.push('\n'),
            c if c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{feff}') => {}
            c => o.push(c),
        }
    }
    o
}

struct Pdf<'a> {
    doc: &'a Doc,
    fonts: [Font; 2],
    pages: Vec<String>,
    y: f64,
    /// Title, page and height of every section, for the reader's side bar.
    marks: Vec<(String, usize, f64)>,
}

pub(super) fn write(doc: &Doc) -> Vec<u8> {
    let mut p = Pdf {
        doc,
        fonts: FONTS.map(Font::read),
        pages: vec![String::new()],
        y: TOP + 8.0,
        marks: Vec::new(),
    };
    p.title();
    for s in &doc.sections {
        p.section(&s.title);
        for line in &s.intro {
            p.paragraph(line, 0.0, SOFT);
        }
        for b in &s.blocks {
            p.block(b);
        }
    }
    p.borders();
    p.finish()
}

impl Pdf<'_> {
    fn page(&mut self) -> &mut String {
        if self.pages.is_empty() {
            self.pages.push(String::new());
        }
        let last = self.pages.len() - 1;
        &mut self.pages[last]
    }

    fn next_page(&mut self) {
        self.pages.push(String::new());
        self.y = TOP;
    }

    /// Begins a new page unless `high` still fits.
    fn room(&mut self, high: f64) -> bool {
        let full = self.y - high < BOTTOM;
        if full {
            self.next_page();
        }
        full
    }

    fn text(&mut self, x: f64, y: f64, size: f64, bold: bool, c: Color, s: &str) {
        let font = &self.fonts[usize::from(bold)];
        let mut hex = String::new();
        for ch in s.chars() {
            let _ = write!(hex, "{:04X}", font.glyph(ch));
        }
        let f = if bold { 'B' } else { 'A' };
        let _ = writeln!(
            self.page(),
            "BT {:.3} {:.3} {:.3} rg /{f} {size:.1} Tf {x:.2} {y:.2} Td <{hex}> Tj ET",
            c.0,
            c.1,
            c.2
        );
    }

    fn fill(&mut self, x: f64, y: f64, w: f64, h: f64, c: Color) {
        let _ = writeln!(
            self.page(),
            "{:.3} {:.3} {:.3} rg {x:.2} {y:.2} {w:.2} {h:.2} re f",
            c.0,
            c.1,
            c.2
        );
    }

    fn lines(&self, s: &str, size: f64, bold: bool, width: f64) -> Vec<String> {
        let font = &self.fonts[usize::from(bold)];
        wrap(&plain(s), width, |s| font.width(s, size))
    }

    /// Lines of one size below each other, across pages where needed.
    fn flow(&mut self, s: &str, x: f64, size: f64, bold: bool, c: Color) {
        let high = size * 1.38;
        for line in self.lines(s, size, bold, LEFT + WIDTH - x) {
            self.room(high);
            self.y -= high;
            self.text(x, self.y + size * 0.3, size, bold, c, &line);
        }
    }

    fn paragraph(&mut self, s: &str, indent: f64, c: Color) {
        self.flow(s, LEFT + indent, 9.0, false, c);
        self.y -= 3.0;
    }

    fn bullet(&mut self, s: &str, indent: f64) {
        self.room(13.0);
        let (page, y) = (self.pages.len(), self.y);
        self.flow(s, LEFT + indent + 9.0, 9.0, false, INK);
        // The sign belongs to the first line, which may be on another page.
        if page == self.pages.len() {
            let now = std::mem::replace(&mut self.y, y);
            self.text(LEFT + indent, y - 9.7, 9.0, false, BLUE, "•");
            self.y = now;
        }
        self.y -= 1.5;
    }

    fn title(&mut self) {
        self.flow("KITT System Doctor", LEFT, 10.0, true, SOFT);
        self.y -= 2.0;
        self.flow(&self.doc.title.clone(), LEFT, 21.0, true, BLUE);
        self.y -= 6.0;
        self.fill(LEFT, self.y, WIDTH, 1.6, BLUE);
        self.y -= 8.0;
        self.facts(&self.doc.head.clone());
    }

    fn section(&mut self, title: &str) {
        // A heading needs something below it on the same page.
        self.room(90.0);
        if self.y < TOP {
            self.y -= 16.0;
        }
        self.marks
            .push((title.into(), self.pages.len() - 1, self.y));
        self.flow(title, LEFT, 14.0, true, BLUE);
        self.y -= 3.0;
        self.fill(LEFT, self.y, WIDTH, 0.8, LINE);
        self.y -= 6.0;
    }

    fn heading(&mut self, title: &str) {
        if title.is_empty() {
            self.y -= 3.0;
            return;
        }
        self.room(52.0);
        if self.y < TOP {
            self.y -= 8.0;
        }
        self.flow(title, LEFT, 10.5, true, INK);
        self.y -= 3.0;
    }

    fn block(&mut self, b: &Block) {
        match b {
            Block::Facts { title, facts, .. } => {
                self.heading(title);
                self.facts(facts);
            }
            Block::Lines { title, lines, .. } => {
                self.heading(title);
                for line in lines {
                    self.bullet(line, 0.0);
                }
            }
            Block::Items { title, items, .. } => {
                self.heading(title);
                for i in items {
                    self.item(i);
                }
            }
            Block::Table(t) => {
                // A title alone at the end of a page says nothing.
                self.room(110.0);
                self.heading(&t.title);
                self.table(t);
            }
            Block::Tree { title, nodes, .. } => {
                self.heading(title);
                for n in nodes {
                    self.node(n);
                }
                if nodes.is_empty() {
                    self.paragraph(none(self.doc.lang), 0.0, SOFT);
                }
            }
        }
    }

    fn facts(&mut self, all: &[Fact]) {
        const SIZE: f64 = 9.0;
        const LABEL: f64 = 165.0;
        for f in all {
            let left = self.lines(&f.label, SIZE, true, LABEL - 10.0);
            let right = self.lines(&f.value.text(), SIZE, false, WIDTH - LABEL);
            let ink = if matches!(f.value, Cell::Missing(_)) {
                SOFT
            } else {
                INK
            };
            for i in 0..left.len().max(right.len()) {
                self.room(12.6);
                self.y -= 12.6;
                let y = self.y + 2.8;
                if let Some(s) = left.get(i) {
                    self.text(LEFT, y, SIZE, true, SOFT, s);
                }
                if let Some(s) = right.get(i) {
                    self.text(LEFT + LABEL, y, SIZE, false, ink, s);
                }
            }
            self.y -= 1.0;
        }
    }

    fn item(&mut self, i: &Item) {
        let color = match (i.when, i.severity.0) {
            (When::Past | When::Earlier | When::Repeating | When::Info, _) => (0.55, 0.60, 0.66),
            (_, "serious") => (0.75, 0.16, 0.14),
            (_, "warning") => (0.85, 0.52, 0.05),
            _ => (0.25, 0.50, 0.72),
        };
        self.room(70.0);
        self.y -= 5.0;
        let (first, top) = (self.pages.len() - 1, self.y);
        self.flow(&i.title, LEFT + 10.0, 10.5, true, INK);
        let marks: Vec<String> = (marks(i, self.doc.lang).iter())
            .map(|(a, b)| format!("{a}: {b}"))
            .collect();
        self.flow(&marks.join("   ·   "), LEFT + 10.0, 8.0, false, color);
        self.y -= 3.0;
        for p in &i.parts {
            self.room(26.0);
            self.flow(&p.label, LEFT + 10.0, 8.5, true, BLUE);
            for line in &p.lines {
                if p.lines.len() > 1 {
                    self.bullet(line, 10.0);
                } else {
                    self.paragraph(line, 10.0, INK);
                }
            }
        }
        self.y -= 4.0;
        // A bar in the color of the state, on every page the finding is on.
        let (last, end) = (self.pages.len() - 1, self.y);
        for page in first..=last {
            let from = if page == first { top } else { TOP };
            let to = if page == last { end } else { BOTTOM };
            if from > to {
                let _ = writeln!(
                    self.pages[page],
                    "{:.3} {:.3} {:.3} rg {LEFT:.2} {to:.2} 2.60 {:.2} re f",
                    color.0,
                    color.1,
                    color.2,
                    from - to
                );
            }
        }
        self.y -= 5.0;
    }

    fn node(&mut self, n: &Node) {
        let x = LEFT + 11.0 * n.depth.min(22) as f64;
        let mut line = format!("{} (PID {})", n.name, n.pid);
        for extra in [&n.unit, &n.note] {
            if !extra.is_empty() {
                line += &format!(" · {extra}");
            }
        }
        if n.depth > 0 {
            self.room(12.0);
            let y = self.y - 5.0;
            self.fill(x - 7.0, y, 4.5, 0.7, SOFT);
        }
        self.flow(&line, x, 8.5, false, INK);
    }

    fn table(&mut self, table: &Table) {
        const SIZE: f64 = 7.6;
        const HIGH: f64 = 10.2;
        const PAD: f64 = 4.5;
        let v = view(table, false);
        if table.rows.is_empty() {
            self.paragraph(none(self.doc.lang), 0.0, SOFT);
            return;
        }
        if !table.note.is_empty() {
            self.flow(&table.note, LEFT, 8.0, false, SOFT);
            self.y -= 4.0;
        }
        if !v.rows.is_empty() {
            let need: Vec<f64> = (v.columns.iter().enumerate())
                .map(|(i, c)| {
                    let cells = (v.rows.iter())
                        .map(|r| self.fonts[0].width(&plain(&r.cells[i].text()), SIZE));
                    let title = self.fonts[1].width(&plain(&c.title), SIZE);
                    // Half a point, or rounding breaks what just fits.
                    cells.fold(title, f64::max) + 2.0 * PAD + 0.5
                })
                .collect();
            let mut wide = widths(&need, WIDTH);
            // Tables fill the page, or every one would end elsewhere.
            let rest = (WIDTH - wide.iter().sum::<f64>()) / wide.len() as f64;
            wide.iter_mut().for_each(|w| *w += rest);
            let numbers: Vec<bool> = v.columns.iter().map(|c| c.number).collect();
            let titles: Vec<Vec<String>> = (v.columns.iter().zip(&wide))
                .map(|(c, w)| self.lines(&c.title, SIZE, true, w - 2.0 * PAD))
                .collect();
            let head = |p: &mut Self| {
                let lines = titles.iter().map(Vec::len).max().unwrap_or(1);
                let high = lines as f64 * HIGH + 5.0;
                p.y -= high;
                p.fill(LEFT, p.y, WIDTH, high, BLUE);
                p.cells(&titles, &wide, &numbers, (SIZE, HIGH, PAD), true, &[]);
            };
            self.room(60.0);
            head(self);
            for (n, r) in v.rows.iter().enumerate() {
                let cells: Vec<Vec<String>> = (r.cells.iter().zip(&wide))
                    .map(|(c, w)| {
                        let mut lines = self.lines(&c.text(), SIZE, false, w - 2.0 * PAD);
                        // Longer than this a cell would fill the page alone.
                        if lines.len() > 30 {
                            lines.truncate(30);
                            lines.push("…".into());
                        }
                        lines
                    })
                    .collect();
                let lines = cells.iter().map(Vec::len).max().unwrap_or(1);
                let high = lines as f64 * HIGH + 4.0;
                let first = if r.below.is_empty() { 0.0 } else { HIGH };
                if self.room(high + first) {
                    head(self);
                }
                self.y -= high;
                if n % 2 == 1 {
                    self.fill(LEFT, self.y, WIDTH, high, SHADE);
                }
                let soft: Vec<bool> = (r.cells.iter())
                    .map(|c| matches!(c, Cell::Missing(_)))
                    .collect();
                self.cells(&cells, &wide, &numbers, (SIZE, HIGH, PAD), false, &soft);
                for (_, text) in &r.below {
                    self.flow(text, LEFT + PAD, SIZE, false, SOFT);
                    self.y -= 2.0;
                }
                self.fill(LEFT, self.y, WIDTH, 0.4, LINE);
            }
            self.y -= 4.0;
        }
        if let Some(more) = left_out(self.doc.lang, v.left_out, v.rows.len()) {
            self.flow(&more, LEFT, 8.0, false, SOFT);
            self.y -= 3.0;
        }
    }

    /// One row whose lower edge is at `self.y`.
    fn cells(
        &mut self,
        cells: &[Vec<String>],
        wide: &[f64],
        numbers: &[bool],
        (size, high, pad): (f64, f64, f64),
        head: bool,
        soft: &[bool],
    ) {
        let lines = cells.iter().map(Vec::len).max().unwrap_or(1);
        let top = self.y + lines as f64 * high + if head { 1.0 } else { 0.5 };
        let mut x = LEFT;
        for (i, (cell, w)) in cells.iter().zip(wide).enumerate() {
            let ink = match (head, soft.get(i)) {
                (true, _) => WHITE,
                (_, Some(true)) => SOFT,
                _ => INK,
            };
            for (n, line) in cell.iter().enumerate() {
                let from = if numbers[i] {
                    let long = self.fonts[usize::from(head)].width(line, size);
                    x + w - pad - long
                } else {
                    x + pad
                };
                self.text(from, top - (n as f64 + 0.72) * high, size, head, ink, line);
            }
            x += w;
        }
    }

    /// Header and footer, once the number of pages is known.
    fn borders(&mut self) {
        let l = self.doc.lang;
        let count = self.pages.len();
        let left = format!("KITT System Doctor {}", self.doc.meta.version);
        let made = moment(self.doc.meta.created);
        let privacy = if self.doc.meta.anonymous {
            t(l, "Anonimleştirilmiş", "Anonymised")
        } else {
            t(l, "Kişisel bilgiler içerir", "Contains personal details")
        };
        let texts = std::mem::take(&mut self.pages);
        for (i, body) in texts.into_iter().enumerate() {
            self.pages.push(body);
            self.fill(LEFT, 42.0, WIDTH, 0.6, LINE);
            self.text(
                LEFT,
                30.0,
                7.5,
                false,
                SOFT,
                &format!("{left} · {made} · {privacy}"),
            );
            let number = format!("{} {} / {count}", t(l, "Sayfa", "Page"), i + 1);
            let x = LEFT + WIDTH - self.fonts[0].width(&number, 7.5);
            self.text(x, 30.0, 7.5, false, SOFT, &number);
            if i > 0 {
                let title = plain(&self.doc.title);
                self.text(LEFT, PAPER.1 - 40.0, 7.5, false, SOFT, &title);
                self.fill(LEFT, PAPER.1 - 46.0, WIDTH, 0.6, LINE);
            }
        }
    }

    fn finish(self) -> Vec<u8> {
        let mut o = Objects::default();
        let (catalog, tree, info) = (o.reserve(), o.reserve(), o.reserve());
        let fonts = [("KSDAAA+NotoSans", 80), ("KSDAAB+NotoSans-Bold", 140)];
        let ids: Vec<usize> = (self.fonts.iter().zip(fonts))
            .map(|(f, (name, stem))| o.font(f, name, stem))
            .collect();
        let pages: Vec<usize> = (self.pages.iter())
            .map(|p| {
                let body = o.stream("", p.as_bytes());
                o.add(format!(
                    "<</Type/Page/Parent {tree} 0 R/MediaBox[0 0 {} {}]/Contents {body} 0 R\
                     /Resources<</Font<</A {} 0 R/B {} 0 R>>>>>>",
                    PAPER.0, PAPER.1, ids[0], ids[1]
                ))
            })
            .collect();
        let kids: Vec<String> = pages.iter().map(|p| format!("{p} 0 R")).collect();
        o.set(
            tree,
            format!(
                "<</Type/Pages/Count {}/Kids[{}]>>",
                pages.len(),
                kids.join(" ")
            ),
        );
        let outline = o.reserve();
        let first = o.list.len() + 1;
        let last = first + self.marks.len().saturating_sub(1);
        for (i, (title, page, y)) in self.marks.iter().enumerate() {
            let mut links = String::new();
            if i > 0 {
                let _ = write!(links, "/Prev {} 0 R", first + i - 1);
            }
            if first + i < last {
                let _ = write!(links, "/Next {} 0 R", first + i + 1);
            }
            o.add(format!(
                "<</Title {}/Parent {outline} 0 R{links}/Dest[{} 0 R/XYZ 0 {:.1} 0]>>",
                string(title),
                pages[*page],
                y + 6.0
            ));
        }
        let list = if self.marks.is_empty() {
            String::new()
        } else {
            format!(
                "/Count {}/First {first} 0 R/Last {last} 0 R",
                self.marks.len()
            )
        };
        o.set(outline, format!("<</Type/Outlines{list}>>"));
        o.set(
            info,
            format!(
                "<</Title {}/Creator {}/Producer {}>>",
                string(&self.doc.title),
                string("KITT System Doctor"),
                string(&format!("KITT System Doctor {}", self.doc.meta.version))
            ),
        );
        let lang = t(self.doc.lang, "tr", "en");
        o.set(
            catalog,
            format!(
                "<</Type/Catalog/Pages {tree} 0 R/Outlines {outline} 0 R/Lang({lang})\
                 /PageMode/UseOutlines/ViewerPreferences<</DisplayDocTitle true>>>>"
            ),
        );
        o.finish(catalog, info)
    }
}

/// UTF-16 with its mark, the only way for all letters outside of pages.
fn string(s: &str) -> String {
    let mut o = String::from("<FEFF");
    for u in s.encode_utf16() {
        let _ = write!(o, "{u:04X}");
    }
    o.push('>');
    o
}

#[derive(Default)]
struct Objects {
    list: Vec<Vec<u8>>,
}

impl Objects {
    fn reserve(&mut self) -> usize {
        self.list.push(Vec::new());
        self.list.len()
    }

    fn set(&mut self, id: usize, body: String) {
        self.list[id - 1] = body.into_bytes();
    }

    fn add(&mut self, body: String) -> usize {
        self.list.push(body.into_bytes());
        self.list.len()
    }

    fn stream(&mut self, more: &str, data: &[u8]) -> usize {
        let mut packed = ZlibEncoder::new(Vec::new(), Compression::default());
        // Writing to memory cannot fail.
        let _ = packed.write_all(data);
        let packed = packed.finish().unwrap_or_default();
        let mut body = format!(
            "<</Length {}/Filter/FlateDecode{more}>>\nstream\n",
            packed.len()
        )
        .into_bytes();
        body.extend(packed);
        body.extend(b"\nendstream");
        self.list.push(body);
        self.list.len()
    }

    fn font(&mut self, f: &Font, name: &str, stem: u32) -> usize {
        let file = self.stream(&format!("/Length1 {}", f.data.len()), f.data);
        let b = f.bounds;
        let about = self.add(format!(
            "<</Type/FontDescriptor/FontName/{name}/Flags 4/FontBBox[{:.0} {:.0} {:.0} {:.0}]\
             /ItalicAngle 0/Ascent {:.0}/Descent {:.0}/CapHeight 714/StemV {stem}/FontFile2 {file} 0 R>>",
            b[0], b[1], b[2], b[3], f.ascent, f.descent
        ));
        let wide: Vec<String> = f.wide.iter().map(|w| format!("{w:.0}")).collect();
        let glyphs = self.add(format!(
            "<</Type/Font/Subtype/CIDFontType2/BaseFont/{name}/CIDSystemInfo<</Registry(Adobe)\
             /Ordering(Identity)/Supplement 0>>/FontDescriptor {about} 0 R/DW 600/W[0[{}]]\
             /CIDToGIDMap/Identity>>",
            wide.join(" ")
        ));
        // Without this table text could be read but neither searched nor copied.
        let mut map = String::from(
            "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n\
             /CIDSystemInfo<</Registry(Adobe)/Ordering(UCS)/Supplement 0>>def\n\
             /CMapName/Adobe-Identity-UCS def\n/CMapType 2 def\n\
             1 begincodespacerange\n<0000><FFFF>\nendcodespacerange\n",
        );
        let all: Vec<(&char, &u16)> = f.glyphs.iter().collect();
        for part in all.chunks(100) {
            let _ = writeln!(map, "{} beginbfchar", part.len());
            for (c, g) in part {
                let mut units = [0; 2];
                let code: String = (c.encode_utf16(&mut units).iter())
                    .map(|u| format!("{u:04X}"))
                    .collect();
                let _ = writeln!(map, "<{g:04X}><{code}>");
            }
            map.push_str("endbfchar\n");
        }
        map.push_str("endcmap\nCMapName currentdict/CMap defineresource pop\nend\nend\n");
        let map = self.stream("", map.as_bytes());
        self.add(format!(
            "<</Type/Font/Subtype/Type0/BaseFont/{name}/Encoding/Identity-H\
             /DescendantFonts[{glyphs} 0 R]/ToUnicode {map} 0 R>>"
        ))
    }

    fn finish(self, catalog: usize, info: usize) -> Vec<u8> {
        // The second line tells programs that the file is not plain text.
        let mut out = b"%PDF-1.5\n%\xE2\xE3\xCF\xD3\n".to_vec();
        let mut places = Vec::new();
        for (i, body) in self.list.iter().enumerate() {
            places.push(out.len());
            out.extend(format!("{} 0 obj\n", i + 1).bytes());
            out.extend(body);
            out.extend(b"\nendobj\n");
        }
        let at = out.len();
        let count = places.len() + 1;
        out.extend(format!("xref\n0 {count}\n0000000000 65535 f \n").bytes());
        for p in places {
            out.extend(format!("{p:010} 00000 n \n").bytes());
        }
        out.extend(
            format!(
                "trailer\n<</Size {count}/Root {catalog} 0 R/Info {info} 0 R>>\n\
                 startxref\n{at}\n%%EOF\n"
            )
            .bytes(),
        );
        out
    }
}
