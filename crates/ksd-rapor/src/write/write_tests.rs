use std::io::Read;

use flate2::read::{DeflateDecoder, ZlibDecoder};

use super::*;
use crate::build::{Choice, build};
use crate::doc::Kind;
use crate::fixture;
use crate::fixture::{doc, text as preview};
use crate::schema_check::valid;
use ksd_cozum::json::{Value, parse};
use ksd_olcum::faults;
use ksd_olcum::records::Present;
use ksd_teshis::incidents;

fn full() -> Doc {
    doc(Kind::Full, Lang::En, true)
}

fn u16_at(b: &[u8], at: usize) -> usize {
    usize::from(u16::from_le_bytes([b[at], b[at + 1]]))
}

/// `(name, text)` of all files of an archive, with their checksums tested.
fn unzip(b: &[u8]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut at = 0;
    while b[at..].starts_with(b"PK\x03\x04") {
        let crc = u32::from_le_bytes(b[at + 14..at + 18].try_into().unwrap());
        let size = u32::from_le_bytes(b[at + 18..at + 22].try_into().unwrap()) as usize;
        let name = u16_at(b, at + 26);
        let from = at + 30 + name + u16_at(b, at + 28);
        let mut text = String::new();
        DeflateDecoder::new(&b[from..from + size])
            .read_to_string(&mut text)
            .unwrap();
        let mut sum = flate2::Crc::new();
        sum.update(text.as_bytes());
        assert_eq!(sum.sum(), crc);
        out.push((
            String::from_utf8_lossy(&b[at + 30..at + 30 + name]).into(),
            text,
        ));
        at = from + size;
    }
    assert!(b[at..].starts_with(b"PK\x01\x02"));
    out
}

#[test]
fn columns_share_the_line() {
    assert_eq!(widths(&[10.0, 20.0], 100.0), [10.0, 20.0]);
    assert_eq!(widths(&[10.0, 200.0, 90.0], 100.0), [10.0, 45.0, 45.0]);
    let w = widths(&[50.0, 60.0, 70.0], 90.0);
    assert!((w.iter().sum::<f64>() - 90.0).abs() < 1e-9);
}

#[test]
fn long_words_are_cut_and_nothing_is_lost() {
    let len = |s: &str| s.chars().count() as f64;
    let lines = wrap("a abcdefghij bc", 4.0, len);
    assert!(lines.iter().all(|l| len(l) <= 4.0), "{lines:?}");
    assert_eq!(lines.concat().replace(' ', ""), "aabcdefghijbc");
    assert_eq!(wrap("", 4.0, len), [""]);
    assert_eq!(wrap("şğü", 0.5, len), ["ş", "ğ", "ü"]);
}

#[test]
fn json_can_be_read_and_has_all_rows() {
    let d = full();
    let v = parse(&String::from_utf8(write(&d, Format::Json)).unwrap()).unwrap();
    assert_eq!(v.get("format").text(), "kitt-system-doctor-report");
    assert_eq!(v.get("report").get("kind").text(), "full");
    assert_eq!(v.get("sections").list().len(), d.sections.len());
    let missing = v
        .get("metrics")
        .list()
        .iter()
        .find(|m| m.get("key").text() == "cpu.temperature");
    assert_eq!(missing.unwrap().get("mean"), &Value::Null);
    assert!(!missing.unwrap().get("unmeasured").text().is_empty());
}

#[test]
fn markdown_keeps_foreign_text_as_text() {
    let md = String::from_utf8(write(&full(), Format::Markdown)).unwrap();
    // The record has a column sign and one of a heading in it.
    assert!(md.contains(r"\| # x"), "{md}");
    let rows: Vec<&str> = md.lines().filter(|l| l.starts_with('|')).collect();
    for pair in rows.windows(2) {
        if pair[1].starts_with("| ---") {
            let count = |s: &str| s.replace(r"\|", "").matches('|').count();
            assert_eq!(count(pair[0]), count(pair[1]));
        }
    }
    assert!(md.starts_with("# Full system report\n"));
}

#[test]
fn the_ai_text_begins_with_the_request() {
    for (l, begin) in [
        (Lang::Tr, "Bu sistem teşhis raporunu incele."),
        (Lang::En, "Examine this system diagnosis report."),
    ] {
        let s = for_ai(&doc(Kind::Problems, l, true));
        assert!(s.starts_with(begin), "{}", &s[..80]);
        assert!(s.contains("\n\n# "));
    }
}

#[test]
fn text_fits_the_page() {
    let s = preview(&full());
    let longest = s.lines().map(|l| l.chars().count()).max().unwrap();
    assert!(longest <= 104, "{longest}");
    assert!(!s.contains('\t') && !s.contains('\u{1b}'));
}

#[test]
fn sheets_hold_texts_and_never_formulas() {
    let files = unzip(&write(&full(), Format::Xlsx));
    let book = &files.iter().find(|f| f.0 == "xl/workbook.xml").unwrap().1;
    for name in [
        "Summary",
        "Processes",
        "Network",
        "Hardware",
        "Services",
        "Error records",
        "Raw log",
    ] {
        assert!(book.contains(&format!("name=\"{name}\"")), "{name}");
    }
    let sheets: String = (files.iter().filter(|f| f.0.contains("worksheets")))
        .map(|f| f.1.as_str())
        .collect();
    assert!(!sheets.contains("<f>") && !sheets.contains("<f "));
    // A spreadsheet shows a text cell as it is; this one even after editing.
    assert!(sheets.contains("example[7]: =cmd|'/c calc'!A1"));
    assert!(xlsx_text("=1+1").contains("s=\"9\" t=\"inlineStr\""));
}

#[test]
fn a_column_has_room_for_its_numbers_as_they_are_shown() {
    for (v, shown) in [
        (0.0, "0"),
        (999.0, "999"),
        (1000.0, "1,000"),
        (3_892_065_894.4, "3,892,065,894.40"),
        (-12.5, "-12.50"),
    ] {
        assert_eq!(xlsx::digits(v), shown.len(), "{shown}");
    }
}

fn xlsx_text(s: &str) -> String {
    let mut d = full();
    d.title = "x".into();
    d.head[0].value = Cell::Text(s.into());
    let files = unzip(&write(&d, Format::Xlsx));
    files
        .into_iter()
        .find(|f| f.0.ends_with("sheet1.xml"))
        .unwrap()
        .1
}

#[test]
fn sheets_survive_every_character() {
    let xml = xlsx_text("a<b>&\"\u{1}\u{1b}[0m _x0041_ é日");
    assert!(
        xml.contains("a&lt;b&gt;&amp;&quot;  [0m _x005F_x0041_x005F_ é日"),
        "{xml}"
    );
}

#[test]
fn the_pdf_is_whole() {
    let b = write(&full(), Format::Pdf);
    assert!(b.starts_with(b"%PDF-1.5"));
    assert!(b.ends_with(b"%%EOF\n"));
    let find = |from: usize, what: &[u8]| {
        b[from..]
            .windows(what.len())
            .position(|w| w == what)
            .map(|i| from + i)
    };
    // Every entry of the table points at its object.
    let end = String::from_utf8_lossy(&b[b.len() - 60..]).into_owned();
    let xref: usize = end
        .split("startxref\n")
        .nth(1)
        .unwrap()
        .lines()
        .next()
        .unwrap()
        .parse()
        .unwrap();
    let table = String::from_utf8_lossy(&b[xref..]).into_owned();
    let mut objects = 0;
    for (n, line) in table
        .lines()
        .skip(3)
        .take_while(|l| l.ends_with(" n "))
        .enumerate()
    {
        let at: usize = line[..10].parse().unwrap();
        assert!(b[at..].starts_with(format!("{} 0 obj\n", n + 1).as_bytes()));
        objects += 1;
    }
    assert!(objects > 10);
    // The streams can be unpacked.
    let from = find(0, b"stream\n").unwrap() + 7;
    let mut out = Vec::new();
    ZlibDecoder::new(&b[from..]).read_to_end(&mut out).unwrap();
    assert!(out.len() > 50_000);
}

#[test]
fn a_report_without_anything_can_be_written() {
    let mut d = full();
    d.sections.clear();
    d.head.clear();
    d.metrics.clear();
    for f in Format::ALL {
        assert!(!write(&d, f).is_empty());
    }
}

#[test]
fn very_long_cells_do_not_break_the_pages() {
    let mut d = full();
    for s in &mut d.sections {
        for b in &mut s.blocks {
            if let crate::doc::Block::Table(t) = b {
                for c in t.rows.iter_mut().flatten() {
                    *c = Cell::Text("word ".repeat(3000));
                }
            }
        }
    }
    assert!(write(&d, Format::Pdf).len() > 1000);
}

#[test]
fn the_preview_shows_what_the_file_holds() {
    let d = full();
    let has = |all: bool, s: &str| {
        (lines(&d, all).iter()).any(|l| {
            l.text.contains(s) || l.label.contains(s) || l.cells.iter().any(|c| c.text.contains(s))
        })
    };
    assert!(has(false, "Disk sda is slow") && has(false, "Full system report"));
    // The command lines are only in spreadsheets and data files.
    assert!(has(true, "--password") && !has(false, "--password"));
    let all = lines(&d, true);
    for l in all.iter().filter(|l| !l.cells.is_empty()) {
        let sum: f32 = l.cells.iter().map(|c| c.share).sum();
        assert!((sum - 1.0).abs() < 0.001);
    }
}

#[test]
fn a_report_fits_its_schema_and_names_its_targets() {
    let schema = parse(ksd_cozum::schema::REPORT).unwrap();
    for kind in [
        Kind::Full,
        Kind::Network,
        Kind::Errors,
        Kind::Crash,
        Kind::Single(0),
    ] {
        for anonymous in [true, false] {
            let doc = fixture::doc(kind, Lang::Tr, anonymous);
            let json = String::from_utf8(write(&doc, Format::Report)).unwrap();
            let v = parse(&json).unwrap();
            assert!(valid(&schema, &schema, &v), "{kind:?}");
            assert_eq!(
                json.contains("Notes of alice"),
                kind == Kind::Full && !anonymous
            );
            assert!(!json.contains("invented"), "the secret stays here");
        }
    }
}

#[test]
fn the_request_for_a_plan_has_all_an_assistant_needs() {
    for lang in [Lang::Tr, Lang::En] {
        let doc = fixture::doc(Kind::Full, lang, true);
        let text = for_repair(&doc).unwrap();
        for s in &ksd_cozum::catalog::CATALOG {
            assert!(text.contains(s.id), "{}", s.id);
        }
        let t = &doc.targets[0];
        assert!(text.contains(&t.id) && text.contains(&doc.origin.as_ref().unwrap().computer));
        assert!(text.contains("\"$schema\""));
        assert!(!text.contains("alice"));
    }
    let nothing = Doc {
        targets: vec![],
        origin: None,
        ..fixture::doc(Kind::Full, Lang::En, true)
    };
    assert_eq!(for_repair(&nothing), None);
}

/// The three degrees of certainty with what the fixture says under each.
const CLAIMS: [(&str, &str, &str); 3] = [
    ("proven", "Proven", "The program wrote that a check failed"),
    (
        "likely",
        "Likely cause or effect",
        "The card could not be opened before",
    ),
    ("causes", "Unverified possibility", "A wrong setting"),
];

/// The heading of certainty that stands last before a text.
fn heading_before(whole: &str, said: &str) -> Vec<&'static str> {
    let mut out = Vec::new();
    for (at, _) in whole.match_indices(said) {
        let last = CLAIMS
            .iter()
            .filter_map(|(key, title, _)| Some((whole[..at].rfind(title)?, *key)))
            .max();
        out.push(last.map_or("none", |(_, key)| key));
    }
    out
}

/// The words of a PDF in the order they are drawn.
fn pdf_text(b: &[u8]) -> String {
    let mut streams = Vec::new();
    let mut at = 0;
    while let Some(i) = b[at..].windows(7).position(|w| w == b"stream\n") {
        at += i + 7;
        let mut out = Vec::new();
        if ZlibDecoder::new(&b[at..]).read_to_end(&mut out).is_ok()
            && let Ok(text) = String::from_utf8(out)
        {
            streams.push(text);
        }
    }
    let maps: Vec<std::collections::HashMap<&str, char>> = (streams.iter())
        .filter(|s| s.contains("beginbfchar"))
        .map(|s| {
            let pairs = s.lines().filter_map(|l| {
                let (g, c) = l.strip_prefix('<')?.strip_suffix('>')?.split_once("><")?;
                let c = u32::from_str_radix(c, 16).ok()?;
                Some((g, char::from_u32(c)?))
            });
            pairs.collect()
        })
        .collect();
    assert_eq!(maps.len(), 2);
    let mut out = String::new();
    for l in streams.iter().flat_map(|s| s.lines()) {
        let Some((head, hex)) = l.strip_suffix("> Tj ET").and_then(|l| l.split_once("Td <")) else {
            continue;
        };
        let map = &maps[usize::from(head.contains("/F2 "))];
        let glyphs = (0..hex.len() / 4).map(|i| &hex[4 * i..4 * i + 4]);
        out.extend(glyphs.filter_map(|g| map.get(g)));
        out.push('\n');
    }
    out
}

#[test]
fn what_is_proven_likely_and_unverified_stays_apart_in_every_format() {
    let d = full();
    for f in [Format::Markdown, Format::Text] {
        let whole = String::from_utf8(write(&d, f)).unwrap();
        for (key, _, said) in CLAIMS {
            let found = heading_before(&whole, said);
            assert!(
                !found.is_empty() && found.iter().all(|k| *k == key),
                "{f:?} {key}: {found:?}"
            );
        }
    }
    let whole = pdf_text(&write(&d, Format::Pdf));
    for (key, _, said) in CLAIMS {
        let found = heading_before(&whole, said);
        assert!(
            !found.is_empty() && found.iter().all(|k| *k == key),
            "PDF {key}: {found:?}"
        );
    }

    let v = parse(&String::from_utf8(write(&d, Format::Json)).unwrap()).unwrap();
    let sections = v.get("sections").list().iter();
    let blocks = sections.flat_map(|s| s.get("blocks").list());
    let mut seen = 0;
    for i in blocks.flat_map(|b| b.get("findings").list()) {
        for (at, _, _) in CLAIMS {
            for l in i.get("details").get(at).list() {
                if let Some((key, ..)) = CLAIMS.iter().find(|(.., said)| *said == l.text()) {
                    assert_eq!(*key, at);
                    seen += 1;
                }
            }
        }
    }
    assert!(seen >= CLAIMS.len(), "{seen}");

    let mut seen = 0;
    for (name, xml) in unzip(&write(&d, Format::Xlsx)) {
        // Column and text of every cell of a sheet.
        let cells: Vec<(String, &str)> = (xml.split("<c r=\"").skip(1))
            .map(|c| {
                let column = c.chars().take_while(char::is_ascii_uppercase).collect();
                (column, c.split("</c>").next().unwrap_or(""))
            })
            .collect();
        for (_, title, said) in CLAIMS {
            for (column, _) in cells.iter().filter(|(_, t)| t.contains(said)) {
                let claim = |t: &str| CLAIMS.iter().any(|(_, title, _)| t.contains(title));
                let head = cells.iter().find(|(c, t)| c == column && claim(t));
                assert!(
                    head.is_some_and(|(_, t)| t.contains(title)),
                    "{name} {column} {title}"
                );
                seen += 1;
            }
        }
    }
    assert!(seen >= CLAIMS.len(), "{seen}");
}

#[test]
fn no_format_tells_of_a_recovery_nobody_tried() {
    const CLAIMED: [[&str; 2]; 2] = [
        ["Kurtarma başarısız", "Başarısız kurtarma"],
        ["Recovery failed", "Failed recovery"],
    ];
    let log = ksd_olcum::crashes::case::read(concat!(
        include_str!("../../../ksd-olcum/src/cases/recorded/devices_described_oddly.txt"),
        "three 5 90000.0 kernel: Linux version 7\n",
        "three 3 92000.0 kernel: usb 3-1: device descriptor read/64, error -71\n",
        "three 3 92001.0 kernel: usb usb3-port1: unable to enumerate USB device\n",
        "three 4 92002.0 kernel: demo 0000:a9:00.0: PM: failed to suspend: error -5\n",
    ));
    let mut raw = fixture::raw();
    // These hold a recovery that did fail.
    (raw.report, raw.crash) = (None, None);
    raw.faults = faults::find_on(&log, &faults::Host::none());
    raw.incidents = incidents::find(&log, &raw.faults, &[], &Present::default(), 95_000.0);
    for (lang, claimed) in [Lang::Tr, Lang::En].into_iter().zip(CLAIMED) {
        let said = match lang {
            Lang::Tr => "Sürücünün ya da çekirdeğin bir adımı başarısız oldu",
            Lang::En => "A step of the driver or the kernel failed",
        };
        for kind in [Kind::Errors, Kind::Hardware, Kind::Full] {
            let choice = Choice {
                kind,
                areas: vec![],
                lang,
                anonymous: true,
            };
            let d = build(&raw, &choice);
            for f in Format::ALL {
                let b = write(&d, f);
                let text = match f {
                    Format::Pdf => pdf_text(&b),
                    Format::Xlsx => unzip(&b).into_iter().map(|(_, t)| t).collect(),
                    _ => String::from_utf8(b).unwrap(),
                };
                let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
                assert!(text.contains("Usb KeyBoard"), "{f:?} {kind:?}");
                for c in claimed {
                    assert!(!text.contains(c), "{f:?} {kind:?}: {c}");
                }
                if matches!(f, Format::Json | Format::Xlsx) {
                    assert!(text.contains(said), "{f:?} {kind:?}");
                }
            }
        }
    }
}
