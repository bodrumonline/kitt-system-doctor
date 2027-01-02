//! A workbook with one sheet per subject. Every text is written as a text
//! cell, so nothing a program put into the log can become a formula.

use ksd_teshis::text::Lang;

use super::zip::Zip;
use crate::doc::{Block, Cell, Doc, Fact, Item, Table};
use crate::words::{local_seconds, t};

/// The most characters a cell can hold.
const LONGEST: usize = 32_000;
const WIDEST: f64 = 60.0;
/// What still reads well across one printed page.
const PAGE: f64 = 220.0;

/// Places in `cellXfs` of [`STYLES`].
#[derive(Clone, Copy, PartialEq)]
enum Style {
    Text = 1,
    Title = 2,
    Heading = 3,
    Column = 4,
    Number = 5,
    Decimal = 6,
    Time = 7,
    Missing = 8,
    /// The same as text, for what looks like a formula: it also stays text
    /// when the cell is edited.
    Quoted = 9,
    Label = 10,
}

const STYLES: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
    r#"<numFmts count="1"><numFmt numFmtId="164" formatCode="yyyy\-mm\-dd\ hh:mm:ss"/></numFmts>"#,
    r#"<fonts count="6"><font><sz val="10"/><name val="Calibri"/></font>"#,
    r#"<font><b/><sz val="15"/><color rgb="FF1F4E79"/><name val="Calibri"/></font>"#,
    r#"<font><b/><sz val="12"/><color rgb="FF1F4E79"/><name val="Calibri"/></font>"#,
    r#"<font><b/><sz val="10"/><color rgb="FFFFFFFF"/><name val="Calibri"/></font>"#,
    r#"<font><i/><sz val="10"/><color rgb="FF7F7F7F"/><name val="Calibri"/></font>"#,
    r#"<font><b/><sz val="10"/><name val="Calibri"/></font></fonts>"#,
    r#"<fills count="3"><fill><patternFill patternType="none"/></fill>"#,
    r#"<fill><patternFill patternType="gray125"/></fill>"#,
    r#"<fill><patternFill patternType="solid"><fgColor rgb="FF1F4E79"/></patternFill></fill></fills>"#,
    r#"<borders count="1"><border/></borders>"#,
    r#"<cellStyleXfs count="1"><xf/></cellStyleXfs>"#,
    r#"<cellXfs count="11"><xf/>"#,
    r#"<xf numFmtId="49" applyNumberFormat="1" applyAlignment="1"><alignment vertical="top" wrapText="1"/></xf>"#,
    r#"<xf fontId="1" applyFont="1"/><xf fontId="2" applyFont="1"/>"#,
    r#"<xf fontId="3" fillId="2" applyFont="1" applyFill="1" applyAlignment="1"><alignment vertical="center" wrapText="1"/></xf>"#,
    r#"<xf numFmtId="3" applyNumberFormat="1" applyAlignment="1"><alignment vertical="top"/></xf>"#,
    r#"<xf numFmtId="4" applyNumberFormat="1" applyAlignment="1"><alignment vertical="top"/></xf>"#,
    r#"<xf numFmtId="164" applyNumberFormat="1" applyAlignment="1"><alignment horizontal="left" vertical="top"/></xf>"#,
    r#"<xf fontId="4" applyFont="1" applyAlignment="1"><alignment vertical="top" wrapText="1"/></xf>"#,
    r#"<xf numFmtId="49" quotePrefix="1" applyNumberFormat="1" applyAlignment="1"><alignment vertical="top" wrapText="1"/></xf>"#,
    r#"<xf fontId="5" applyFont="1" applyAlignment="1"><alignment vertical="top" wrapText="1"/></xf>"#,
    r#"</cellXfs></styleSheet>"#
);

struct Sheet {
    name: &'static str,
    rows: String,
    next: usize,
    /// In characters, by column.
    wide: Vec<f64>,
}

impl Sheet {
    fn row(&mut self, cells: &[(Style, &Cell)]) {
        let r = self.next;
        self.next += 1;
        self.rows += &format!("<row r=\"{r}\">");
        for (i, (style, c)) in cells.iter().enumerate() {
            let at = format!("{}{r}", letters(i));
            if self.wide.len() <= i {
                self.wide.push(8.0);
            }
            let heading = matches!(style, Style::Title | Style::Heading);
            if !heading {
                let long = match c {
                    Cell::Number(v, _) => digits(*v),
                    c => (c.text().split('\n').map(|l| l.chars().count()))
                        .max()
                        .unwrap_or_default(),
                };
                let long = long as f64 + 2.0;
                self.wide[i] = self.wide[i].max(long).min(WIDEST);
            }
            self.rows += &match c {
                Cell::Empty => continue,
                Cell::Number(v, _) if v.is_finite() => {
                    let style = if v.fract() == 0.0 {
                        Style::Number
                    } else {
                        Style::Decimal
                    };
                    format!("<c r=\"{at}\" s=\"{}\"><v>{v}</v></c>", style as u8)
                }
                Cell::Time(t) => match local_seconds(*t) {
                    // Days since 30 December 1899.
                    Some(s) => format!(
                        "<c r=\"{at}\" s=\"{}\"><v>{}</v></c>",
                        Style::Time as u8,
                        s as f64 / 86_400.0 + 25_569.0
                    ),
                    None => continue,
                },
                Cell::Missing(s) => text(&at, Style::Missing, s),
                c => text(&at, *style, &c.text()),
            };
        }
        self.rows += "</row>";
    }

    fn line(&mut self, style: Style, s: &str) {
        self.row(&[(style, &Cell::Text(s.into()))]);
    }

    fn gap(&mut self) {
        if self.next > 1 {
            self.next += 1;
        }
    }
}

/// Characters of a number as the styles show it. A column that is too narrow
/// shows `###` instead.
pub(super) fn digits(v: f64) -> usize {
    let whole = format!("{:.0}", v.abs().trunc()).len();
    let rest = if v.fract() == 0.0 { 0 } else { 3 };
    usize::from(v < 0.0) + whole + (whole - 1) / 3 + rest
}

fn letters(mut i: usize) -> String {
    let mut out = String::new();
    loop {
        out.insert(0, (b'A' + (i % 26) as u8) as char);
        if i < 26 {
            return out;
        }
        i = i / 26 - 1;
    }
}

fn text(at: &str, style: Style, s: &str) -> String {
    let risky = s.trim_start().starts_with(['=', '+', '-', '@', '\t']);
    let style = if risky && style == Style::Text {
        Style::Quoted
    } else {
        style
    };
    format!(
        "<c r=\"{at}\" s=\"{}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
        style as u8,
        escape(s)
    )
}

fn escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars().take(LONGEST) {
        match c {
            '&' => o += "&amp;",
            '<' => o += "&lt;",
            '>' => o += "&gt;",
            '"' => o += "&quot;",
            '\n' => o.push('\n'),
            // XML cannot hold them, whatever way they are written.
            c if c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}') => o.push(' '),
            // `_x0041_` would be read as a letter.
            '_' => o += "_x005F_",
            c => o.push(c),
        }
    }
    o
}

/// Which sheet a part of the report goes to.
fn place(section: &str, block: &str) -> usize {
    match (section, block) {
        ("crash", _) => 11,
        (_, "records") => 9,
        (_, "tree") => 5,
        ("problems" | "finding" | "comparison-problems", _) => 1,
        ("load" | "comparison-load", _) => 2,
        ("hardware", _) => 3,
        ("processes", _) => 4,
        ("services", _) => 6,
        ("network", _) => 7,
        ("errors" | "comparison-events", _) => 8,
        ("unmeasured" | "about", _) => 10,
        _ => 0,
    }
}

fn names(l: Lang) -> [&'static str; 12] {
    [
        t(l, "Özet", "Summary"),
        t(l, "Sorunlar", "Problems"),
        t(l, "Kaynak tüketimi", "Resource use"),
        t(l, "Donanım", "Hardware"),
        t(l, "Süreçler", "Processes"),
        t(l, "Süreç ağacı", "Process tree"),
        t(l, "Hizmetler", "Services"),
        t(l, "Ağ", "Network"),
        t(l, "Hata kayıtları", "Error records"),
        t(l, "Ham günlük", "Raw log"),
        t(l, "Rapor hakkında", "About the report"),
        t(l, "Çöküşler", "Crashes"),
    ]
}

pub(super) fn write(doc: &Doc) -> Vec<u8> {
    let l = doc.lang;
    let mut sheets: Vec<Sheet> = (names(l).into_iter())
        .map(|name| Sheet {
            name,
            rows: String::new(),
            next: 1,
            wide: Vec::new(),
        })
        .collect();
    sheets[0].line(Style::Title, &doc.title);
    facts(&mut sheets[0], &doc.head);
    for s in &doc.sections {
        for (n, b) in s.blocks.iter().enumerate() {
            let id = match b {
                Block::Facts { id, .. }
                | Block::Items { id, .. }
                | Block::Lines { id, .. }
                | Block::Tree { id, .. } => id,
                Block::Table(t) => t.id,
            };
            let sheet = &mut sheets[place(s.id, id)];
            sheet.gap();
            if n == 0 {
                sheet.line(Style::Title, &s.title);
                for line in &s.intro {
                    sheet.line(Style::Text, line);
                }
            }
            block(sheet, b, l);
        }
    }
    sheets.retain(|s| !s.rows.is_empty());
    pack(&sheets, doc)
}

fn facts(s: &mut Sheet, all: &[Fact]) {
    for f in all {
        // The words first; the bare number beside them is there to count with.
        let label = Cell::Text(f.label.clone());
        match &f.value {
            Cell::Number(v, text) => {
                let words = Cell::Text(text.clone());
                let bare = Cell::Number(*v, String::new());
                s.row(&[
                    (Style::Label, &label),
                    (Style::Text, &words),
                    (Style::Number, &bare),
                ]);
            }
            v => s.row(&[(Style::Label, &label), (Style::Text, v)]),
        }
    }
}

fn block(s: &mut Sheet, b: &Block, l: Lang) {
    let mut heading = |title: &str| {
        if !title.is_empty() {
            s.line(Style::Heading, title);
        }
    };
    match b {
        Block::Facts {
            title, facts: all, ..
        } => {
            heading(title);
            facts(s, all);
        }
        Block::Lines { title, lines, .. } => {
            heading(title);
            for line in lines {
                s.line(Style::Text, line);
            }
        }
        Block::Items { title, items, .. } => {
            heading(title);
            findings(s, items, l);
        }
        Block::Table(t) => {
            heading(&t.title);
            table(s, t, l);
        }
        Block::Tree { title, nodes, .. } => {
            heading(title);
            let head = [
                t(l, "Süreç", "Process"),
                "PID",
                t(l, "Üst süreç PID", "Parent PID"),
                t(l, "Birim", "Unit"),
                t(l, "Ölçülen", "Measured"),
            ];
            header(s, &head.map(String::from));
            for n in nodes {
                let number = |v: u32| Cell::Number(f64::from(v), v.to_string());
                s.row(&[
                    (
                        Style::Text,
                        &Cell::Text(format!("{}{}", "    ".repeat(n.depth), n.name)),
                    ),
                    (Style::Number, &number(n.pid)),
                    (Style::Number, &n.parent.map_or(Cell::Empty, number)),
                    (Style::Text, &Cell::plain(&n.unit)),
                    (Style::Text, &Cell::plain(&n.note)),
                ]);
            }
        }
    }
}

fn header(s: &mut Sheet, titles: &[String]) {
    let cells: Vec<Cell> = titles.iter().map(|t| Cell::Text(t.clone())).collect();
    let cells: Vec<_> = cells.iter().map(|c| (Style::Column, c)).collect();
    s.row(&cells);
}

/// Bytes are hard to read by the billion, so sheets have larger units.
fn scale(key: &str) -> (f64, &'static str) {
    if key.ends_with("bytes_per_second") {
        (1000.0, "KB/s")
    } else if key.ends_with("bytes") {
        (1_048_576.0, "MiB")
    } else if key.ends_with("mbit_per_second") {
        (1.0, "Mbit/s")
    } else if key.contains("percent") {
        (1.0, "%")
    } else if key.ends_with("celsius") {
        (1.0, "°C")
    } else if key.ends_with("_ms") {
        (1.0, "ms")
    } else if key.ends_with("watts") {
        (1.0, "W")
    } else {
        (1.0, "")
    }
}

fn table(s: &mut Sheet, t: &Table, l: Lang) {
    if !t.note.is_empty() {
        s.line(Style::Text, &t.note);
    }
    if t.rows.is_empty() {
        s.line(Style::Text, super::none(l));
        return;
    }
    let titles: Vec<String> = (t.columns.iter())
        .map(|c| match scale(c.key).1 {
            "" => c.title.clone(),
            unit => format!("{} ({unit})", c.title),
        })
        .collect();
    header(s, &titles);
    for row in &t.rows {
        let cells: Vec<Cell> = (row.iter().zip(&t.columns))
            .map(|(v, c)| match v {
                Cell::Number(n, text) => {
                    let n = n / scale(c.key).0;
                    Cell::Number((n * 1000.0).round() / 1000.0, text.clone())
                }
                v => v.clone(),
            })
            .collect();
        let cells: Vec<_> = cells.iter().map(|c| (Style::Text, c)).collect();
        s.row(&cells);
    }
}

fn findings(s: &mut Sheet, items: &[Item], l: Lang) {
    let mut parts: Vec<(&str, &str)> = Vec::new();
    for p in items.iter().flat_map(|i| &i.parts) {
        if !parts.iter().any(|(k, _)| *k == p.key) {
            parts.push((p.key, &p.label));
        }
    }
    let mut titles: Vec<String> = [
        ("Sorun", "Problem"),
        ("Durum", "State"),
        ("Önem", "Severity"),
        ("Kesinlik", "Certainty"),
        ("İlk", "First"),
        ("Son", "Last"),
        ("Kez", "Times"),
    ]
    .map(|(tr, en)| t(l, tr, en).to_string())
    .to_vec();
    titles.extend(parts.iter().map(|(_, label)| label.to_string()));
    header(s, &titles);
    for i in items {
        let time = |v: Option<f64>| v.map_or(Cell::Empty, Cell::Time);
        let mut cells = vec![
            Cell::plain(&i.title),
            Cell::plain(i.when.text(l)),
            Cell::plain(&i.severity.1),
            i.certainty
                .as_ref()
                .map_or(Cell::Empty, |(_, c)| Cell::plain(c)),
            time(i.first),
            time(i.last),
            i.times
                .map_or(Cell::Empty, |n| Cell::Number(n as f64, n.to_string())),
        ];
        cells.extend(parts.iter().map(|(key, _)| {
            let p = i.parts.iter().find(|p| p.key == *key);
            p.map_or(Cell::Empty, |p| Cell::plain(&p.lines.join("\n")))
        }));
        let cells: Vec<_> = cells.iter().map(|c| (Style::Text, c)).collect();
        s.row(&cells);
    }
}

fn pack(sheets: &[Sheet], doc: &Doc) -> Vec<u8> {
    const HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
    const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const PKG: &str = "http://schemas.openxmlformats.org/package/2006";
    let mut types = String::new();
    let mut list = String::new();
    let mut links = String::new();
    let mut zip = Zip::default();
    let mut bodies = Vec::new();
    for (i, s) in sheets.iter().enumerate() {
        let n = i + 1;
        types += &format!(
            r#"<Override PartName="/xl/worksheets/sheet{n}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#
        );
        list += &format!(r#"<sheet name="{}" sheetId="{n}" r:id="rId{n}"/>"#, s.name);
        links += &format!(
            r#"<Relationship Id="rId{n}" Type="{REL}/worksheet" Target="worksheets/sheet{n}.xml"/>"#
        );
        let mut columns = String::new();
        for (i, w) in s.wide.iter().enumerate() {
            let c = i + 1;
            columns += &format!(r#"<col min="{c}" max="{c}" width="{w}" customWidth="1"/>"#);
        }
        let pages = (s.wide.iter().sum::<f64>() / PAGE).ceil();
        bodies.push(format!(
            r#"{HEAD}<worksheet xmlns="{MAIN}"><sheetPr><pageSetUpPr fitToPage="1"/></sheetPr><cols>{columns}</cols><sheetData>{}</sheetData><pageSetup paperSize="9" orientation="landscape" fitToWidth="{pages}" fitToHeight="0"/></worksheet>"#,
            s.rows
        ));
    }
    let style = sheets.len() + 1;
    zip.add(
        "[Content_Types].xml",
        &format!(
            r#"{HEAD}<Types xmlns="{PKG}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>{types}</Types>"#
        ),
    );
    zip.add(
        "_rels/.rels",
        &format!(
            r#"{HEAD}<Relationships xmlns="{PKG}/relationships"><Relationship Id="rId1" Type="{REL}/officeDocument" Target="xl/workbook.xml"/><Relationship Id="rId2" Type="{PKG}/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#
        ),
    );
    zip.add(
        "docProps/core.xml",
        &format!(
            r#"{HEAD}<cp:coreProperties xmlns:cp="{PKG}/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{}</dc:title><dc:creator>KITT System Doctor {}</dc:creator></cp:coreProperties>"#,
            escape(&doc.title),
            escape(&doc.meta.version)
        ),
    );
    zip.add(
        "xl/workbook.xml",
        &format!(
            r#"{HEAD}<workbook xmlns="{MAIN}" xmlns:r="{REL}"><sheets>{list}</sheets></workbook>"#
        ),
    );
    zip.add(
        "xl/_rels/workbook.xml.rels",
        &format!(
            r#"{HEAD}<Relationships xmlns="{PKG}/relationships">{links}<Relationship Id="rId{style}" Type="{REL}/styles" Target="styles.xml"/></Relationships>"#
        ),
    );
    zip.add("xl/styles.xml", STYLES);
    for (i, body) in bodies.iter().enumerate() {
        zip.add(&format!("xl/worksheets/sheet{}.xml", i + 1), body);
    }
    zip.finish()
}
