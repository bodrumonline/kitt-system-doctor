//! Takes out what a report must not tell. Passwords and keys always go; what
//! names a person, a computer or a network goes unless the user decides
//! otherwise. The same thing gets the same placeholder within one report, so
//! that it can still be followed.
//!
//! Free text of other programs can hold personal words nobody could recognise;
//! that is why the user sees the report before saving it.

mod names;
mod secrets;

use std::collections::HashMap;
use std::ops::Range;

use ksd_teshis::text::Lang;

use crate::doc::{Block, Cell, Doc};
use crate::words::t;
pub use names::Identity;
use names::Known;

pub const SECRET: &str = "[secret-removed]";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Class {
    User,
    Host,
    Device,
    Wifi,
    PrivateIp,
    PublicIp,
    Mac,
    Address,
    Email,
    Path,
    Serial,
    Id,
}

const CLASSES: [Class; 12] = [
    Class::User,
    Class::Host,
    Class::Device,
    Class::Wifi,
    Class::PrivateIp,
    Class::PublicIp,
    Class::Mac,
    Class::Address,
    Class::Email,
    Class::Path,
    Class::Serial,
    Class::Id,
];

impl Class {
    fn id(self) -> &'static str {
        match self {
            Class::User => "user",
            Class::Host => "host",
            Class::Device => "device",
            Class::Wifi => "wifi",
            Class::PrivateIp => "private-ip",
            Class::PublicIp => "public-ip",
            Class::Mac => "mac",
            Class::Address => "address",
            Class::Email => "email",
            Class::Path => "path",
            Class::Serial => "serial",
            Class::Id => "id",
        }
    }

    fn text(self, l: Lang) -> &'static str {
        let t = |tr, en| t(l, tr, en);
        match self {
            Class::User => t("kullanıcı adı", "user name"),
            Class::Host => t("bilgisayar adı", "computer name"),
            Class::Device => t("ağdaki başka bir aygıtın adı", "name of another device"),
            Class::Wifi => t("Wi-Fi ağ adı", "Wi-Fi network name"),
            Class::PrivateIp => t("yerel ağ adresi", "address in a private network"),
            Class::PublicIp => t("internet adresi", "address on the internet"),
            Class::Mac => t("donanım (MAC) adresi", "hardware (MAC) address"),
            Class::Address => t("sunucu adı veya bağlantı", "server name or link"),
            Class::Email => t("e-posta veya hesap adresi", "e-mail or account address"),
            Class::Path => t("dosya yolu", "file path"),
            Class::Serial => t("seri numarası", "serial number"),
            Class::Id => t("tekil kimlik numarası", "unique identifier"),
        }
    }
}

/// Text on its way through the filters: what is replaced is not looked at
/// again, or a user called "path" would spoil every placeholder.
struct Piece {
    done: bool,
    text: String,
}

type Found = Vec<(Range<usize>, String)>;

pub struct Scrub {
    private: bool,
    known: Vec<Known>,
    seen: HashMap<(Class, String), usize>,
    secrets: usize,
}

impl Scrub {
    pub fn new(private: bool, identity: &Identity) -> Self {
        Self {
            private,
            known: if private { identity.known() } else { vec![] },
            seen: HashMap::new(),
            secrets: 0,
        }
    }

    /// Names that only show themselves in the log, e.g. of Wi-Fi networks.
    pub fn learn(&mut self, text: &str) {
        if self.private {
            for r in names::networks(text) {
                self.known.push(Known::new(Class::Wifi, &text[r]));
            }
        }
    }

    pub fn clean(&mut self, text: &str) -> String {
        if text.is_empty() {
            return String::new();
        }
        if let Some(at) = names::command_in(text).filter(|_| self.private) {
            let (before, command) = text.split_at(at);
            return self.words(before) + &self.words(&names::command(command));
        }
        self.words(text)
    }

    fn words(&mut self, text: &str) -> String {
        let mut pieces = vec![Piece {
            done: false,
            text: text.to_string(),
        }];
        // A comparison is made from texts that were cleaned before.
        pass(&mut pieces, placeholders);
        pass(&mut pieces, |s| {
            let found = secrets::find(s);
            self.secrets += found.len();
            found.into_iter().map(|r| (r, SECRET.to_string())).collect()
        });
        if self.private {
            for find in [
                names::networks_found,
                names::interfaces,
                names::places,
                names::numbers,
            ] {
                pass(&mut pieces, |s| {
                    (find(s).into_iter())
                        .map(|f| {
                            let word = &s[f.range.clone()];
                            (f.range.clone(), self.name(f.class, word, f.before, f.after))
                        })
                        .collect()
                });
            }
            let known = std::mem::take(&mut self.known);
            pass(&mut pieces, |s| {
                (names::known(s, &known).into_iter())
                    .map(|(r, k)| (r, self.name(k.class, &k.word, "", "")))
                    .collect()
            });
            self.known = known;
        }
        pieces.into_iter().map(|p| p.text).collect()
    }

    /// A command line: its values can be anything, so only the program and the
    /// names of its options stay.
    pub fn command(&mut self, command: &str) -> String {
        if self.private {
            let short = names::command(command);
            self.words(&short)
        } else {
            self.words(command)
        }
    }

    fn name(&mut self, class: Class, word: &str, before: &str, after: &str) -> String {
        let next = self.seen.keys().filter(|(c, _)| *c == class).count() + 1;
        let n = *(self.seen.entry((class, word.to_lowercase()))).or_insert(next);
        format!("{before}[{}-{n}]{after}", class.id())
    }

    /// What was replaced: `(placeholder, meaning, how many different ones)`.
    pub fn replaced(&self, l: Lang) -> Vec<(String, &'static str, usize)> {
        let mut count: HashMap<Class, usize> = HashMap::new();
        for (class, _) in self.seen.keys() {
            *count.entry(*class).or_default() += 1;
        }
        let mut all: Vec<_> = count.into_iter().collect();
        all.sort();
        (all.into_iter())
            .map(|(c, n)| (format!("[{}-N]", c.id()), c.text(l), n))
            .collect()
    }

    pub fn secrets(&self) -> usize {
        self.secrets
    }

    /// Cleans every text of a report that comes from the computer. What the
    /// program itself wrote around it, such as headings, stays.
    pub fn doc(&mut self, doc: &mut Doc) {
        for f in &mut doc.head {
            self.cell(&mut f.value);
        }
        for m in &mut doc.metrics {
            m.key = self.clean(&m.key);
            m.label = self.clean(&m.label);
        }
        for t in &mut doc.targets {
            t.name = self.clean(&t.name);
            t.detail = self.clean(&t.detail);
        }
        for s in &mut doc.sections {
            s.title = self.clean(&s.title);
            for line in &mut s.intro {
                *line = self.clean(line);
            }
            for b in &mut s.blocks {
                self.block(b);
            }
        }
    }

    fn block(&mut self, b: &mut Block) {
        match b {
            Block::Facts { title, facts, .. } => {
                *title = self.clean(title);
                for f in facts {
                    f.label = self.clean(&f.label);
                    self.cell(&mut f.value);
                }
            }
            Block::Table(t) => {
                for row in &mut t.rows {
                    for (cell, column) in row.iter_mut().zip(&t.columns) {
                        match cell {
                            Cell::Text(s) if column.key == "command" => *s = self.command(s),
                            _ => self.cell(cell),
                        }
                    }
                }
            }
            Block::Items { items, .. } => {
                for i in items {
                    i.key = self.clean(&i.key);
                    i.title = self.clean(&i.title);
                    for line in i.parts.iter_mut().flat_map(|p| &mut p.lines) {
                        *line = self.clean(line);
                    }
                }
            }
            Block::Lines { lines, .. } => {
                for line in lines {
                    *line = self.clean(line);
                }
            }
            Block::Tree { nodes, .. } => {
                for n in nodes {
                    n.name = self.clean(&n.name);
                    n.unit = self.clean(&n.unit);
                }
            }
        }
    }

    fn cell(&mut self, c: &mut Cell) {
        if let Cell::Text(s) = c {
            *s = self.clean(s);
        }
    }
}

fn placeholders(s: &str) -> Found {
    let mut out = Vec::new();
    for (i, _) in s.match_indices('[') {
        let Some(n) = s[i..].find(']') else { break };
        let text = &s[i..=i + n];
        let numbered = text[1..n].rsplit_once('-').is_some_and(|(class, n)| {
            CLASSES.iter().any(|c| c.id() == class) && n.bytes().all(|b| b.is_ascii_digit())
        });
        if numbered || text == SECRET {
            out.push((i..i + n + 1, text.to_string()));
        }
    }
    out
}

/// Replaces what `find` finds in the text that is not replaced yet.
fn pass(pieces: &mut Vec<Piece>, mut find: impl FnMut(&str) -> Found) {
    let mut out = Vec::with_capacity(pieces.len());
    for p in pieces.drain(..) {
        if p.done {
            out.push(p);
            continue;
        }
        let mut found = find(&p.text);
        found.sort_by_key(|(r, _)| r.start);
        let mut at = 0;
        for (r, new) in found {
            if r.start < at {
                continue;
            }
            out.push(Piece {
                done: false,
                text: p.text[at..r.start].to_string(),
            });
            out.push(Piece {
                done: true,
                text: new,
            });
            at = r.end;
        }
        out.push(Piece {
            done: false,
            text: p.text[at..].to_string(),
        });
    }
    out.retain(|p| !p.text.is_empty());
    *pieces = out;
}

#[cfg(test)]
#[path = "privacy_tests.rs"]
mod tests;
