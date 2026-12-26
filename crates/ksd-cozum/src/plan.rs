//! Reads a `.ksdrepair` file. The file is taken whole or not at all: whoever
//! wrote it gets every fault at once and can send a corrected one.

use crate::Say;
use crate::catalog::{Action, CATALOG, Risk};
use crate::json::{Value, map, parse_strict};
use crate::seal::{Kind, Origin};
use crate::sha::{hex, sha256};
use crate::{FORMAT, REPAIR};

pub const LARGEST: usize = 256 * 1024;
pub const MOST_STEPS: usize = 20;
/// Longest title and name, and longest explanation, in characters.
pub const SHORT: usize = 160;
pub const LONG: usize = 1200;
/// More would not help anyone who repairs the file.
const MOST_FAULTS: usize = 40;

#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub id: String,
    pub action: Action,
    /// Name of the target in the report, and what it was called there.
    pub target: Option<(Kind, String)>,
    pub target_name: String,
    pub purpose: String,
    pub benefit: String,
    pub side_effects: String,
    /// What the author thinks; shown, never used.
    pub claimed: Option<Risk>,
    /// Key of the problem in the report this step is about.
    pub problem: String,
    /// Earlier steps that have to succeed first.
    pub after: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub origin: Origin,
    pub title: String,
    pub summary: String,
    pub author: String,
    pub steps: Vec<Step>,
    /// SHA-256 of the content, to know a plan again.
    pub sum: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Fault {
    TooLarge,
    /// Neither one object nor one marked block of code with an object.
    NoObject,
    NotJson(usize),
    Format,
    Version,
    UnknownKey(String),
    Missing,
    Type(&'static str),
    Long(usize),
    Characters,
    TooMany(usize),
    UnknownAction(String),
    Range(u64, u64),
    OneOf(&'static [&'static str]),
    NeedsTarget,
    NoTarget,
    BadTarget,
    WrongKind,
    SameId,
    Repeated,
    UnknownStep,
}

impl Fault {
    pub fn text(&self) -> Say {
        match self {
            Fault::TooLarge => Say::new(
                format!("dosya {} KB sınırından büyük", LARGEST / 1024),
                format!("the file is larger than {} KB", LARGEST / 1024),
            ),
            Fault::NoObject => Say::new(
                "metinde tek bir çözüm planı yok",
                "the text does not hold exactly one repair plan",
            ),
            Fault::NotJson(line) => Say::new(
                format!("geçerli JSON değil ya da bir ad iki kez geçiyor ({line}. satır)"),
                format!("not valid JSON, or a name comes twice (line {line})"),
            ),
            Fault::Format => Say::new(
                format!("bir çözüm planı değil; \"format\" değeri \"{REPAIR}\" olmalı"),
                format!("not a repair plan; \"format\" has to be \"{REPAIR}\""),
            ),
            Fault::Version => Say::new(
                format!("bu program yalnızca {FORMAT}. biçim sürümünü bilir"),
                format!("this program only knows format version {FORMAT}"),
            ),
            Fault::UnknownKey(k) => Say::new(
                format!("bilinmeyen alan: {}", shown(k)),
                format!("unknown field: {}", shown(k)),
            ),
            Fault::Missing => Say::new("eksik", "missing"),
            Fault::Type(t) => Say::new(
                format!("türü yanlış; {t} olmalı"),
                format!("wrong type; has to be {t}"),
            ),
            Fault::Long(n) => Say::new(
                format!("{n} karakterden uzun"),
                format!("longer than {n} characters"),
            ),
            Fault::Characters => Say::new(
                "görünmeyen veya yazı yönünü değiştiren karakter içeriyor",
                "holds characters that are invisible or change the direction of the text",
            ),
            Fault::TooMany(n) => Say::new(format!("en çok {n} olabilir"), format!("at most {n}")),
            Fault::UnknownAction(a) => Say::new(
                format!("desteklenmeyen işlem türü: {}", shown(a)),
                format!("unsupported action: {}", shown(a)),
            ),
            Fault::Range(a, b) => Say::new(
                format!("{a} ile {b} arasında tam sayı olmalı"),
                format!("has to be a whole number from {a} to {b}"),
            ),
            Fault::OneOf(all) => Say::new(
                format!("şunlardan biri olmalı: {}", all.join(", ")),
                format!("has to be one of: {}", all.join(", ")),
            ),
            Fault::NeedsTarget => {
                Say::new("bu işlem bir hedef ister", "this action needs a target")
            }
            Fault::NoTarget => Say::new("bu işlemin hedefi olmaz", "this action takes no target"),
            Fault::BadTarget => Say::new(
                "rapordaki hedef kimliklerinden biri değil",
                "is not the id of a target as reports have them",
            ),
            Fault::WrongKind => Say::new(
                "bu işlem bu türden bir hedefe uygulanamaz",
                "this action does not go with a target of this kind",
            ),
            Fault::SameId => Say::new("bu kimlik daha önce kullanıldı", "this id was used before"),
            Fault::Repeated => Say::new(
                "aynı hedef için aynı ya da çelişen işlem daha önce var",
                "the same or a contradicting action on this target came before",
            ),
            Fault::UnknownStep => Say::new(
                "yalnızca daha önceki bir adım gösterilebilir",
                "can only name an earlier step",
            ),
        }
    }
}

/// What a stranger wrote, safe to be put into a sentence.
fn shown(s: &str) -> String {
    let mut out: String = s.chars().filter(|c| fits(*c)).take(60).collect();
    if out.chars().count() < s.chars().count() {
        out.push('…');
    }
    format!("\"{out}\"")
}

/// Where in the file, such as `steps[2].action`, and what is wrong.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Faults(pub Vec<(String, Fault)>);

impl Faults {
    pub fn add(&mut self, at: impl Into<String>, fault: Fault) {
        if self.0.len() < MOST_FAULTS {
            self.0.push((at.into(), fault));
        }
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn one(fault: Fault) -> Self {
        Self(vec![(String::new(), fault)])
    }

    /// One line each, for the reader and for whoever wrote the file.
    pub fn lines(&self, turkish: bool) -> Vec<String> {
        (self.0.iter())
            .map(|(at, f)| match (at.as_str(), f.text().get(turkish)) {
                ("", text) => text.to_string(),
                (at, text) => format!("{at}: {text}"),
            })
            .collect()
    }
}

/// Letters that hide something or turn the text around do not belong here:
/// the user has to see what the file says.
fn fits(c: char) -> bool {
    !(c.is_control()
        || matches!(c,
            '\u{ad}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{180e}' | '\u{200b}'
            | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}'
            | '\u{3164}' | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}'
            | '\u{e000}'..='\u{f8ff}' | '\u{e0000}'..='\u{10ffff}'))
}

/// Takes the content of a file or the clipboard. An answer of an assistant may
/// have words around one block of code.
pub fn from_bytes(data: &[u8]) -> Result<Plan, Faults> {
    if data.len() > LARGEST {
        return Err(Faults::one(Fault::TooLarge));
    }
    let text = std::str::from_utf8(data).map_err(|_| Faults::one(Fault::NoObject))?;
    let text = text.trim_start_matches('\u{feff}').trim();
    if text.starts_with('{') {
        return read(text);
    }
    let mut blocks = Vec::new();
    let mut open: Option<Vec<&str>> = None;
    for line in text.lines() {
        match (&mut open, line.trim_start().starts_with("```")) {
            (Some(_), true) => blocks.extend(open.take().map(|b| b.join("\n"))),
            (Some(b), false) => b.push(line),
            (None, true) => open = Some(Vec::new()),
            (None, false) => {}
        }
    }
    blocks.retain(|b| b.trim_start().starts_with('{'));
    match &blocks[..] {
        [one] => read(one.trim()),
        _ => Err(Faults::one(Fault::NoObject)),
    }
}

struct Reader {
    faults: Faults,
}

impl Reader {
    fn keys(&mut self, v: &Value, at: &str, known: &[&str]) {
        for k in v.keys().filter(|k| !known.contains(k)) {
            let at = if at.is_empty() { "" } else { at };
            self.faults.add(at, Fault::UnknownKey(k.into()));
        }
    }

    fn text(&mut self, v: &Value, at: String, need: bool, longest: usize) -> String {
        let s = match v {
            Value::Null if !need => return String::new(),
            Value::Null => {
                self.faults.add(at, Fault::Missing);
                return String::new();
            }
            Value::Text(s) => s.trim(),
            _ => {
                self.faults.add(at, Fault::Type("string"));
                return String::new();
            }
        };
        let lines = longest == LONG;
        if s.is_empty() && need {
            self.faults.add(at, Fault::Missing);
        } else if s.chars().count() > longest {
            self.faults.add(at, Fault::Long(longest));
        } else if !s.chars().all(|c| fits(c) || (lines && c == '\n')) {
            self.faults.add(at, Fault::Characters);
        }
        s.to_string()
    }

    fn mark(&mut self, v: &Value, at: String) -> String {
        let s = v.text();
        let sane = s.len() == 32 && s.bytes().all(|b| b"0123456789abcdef".contains(&b));
        if !sane {
            let fault = match v {
                Value::Null => Fault::Missing,
                _ => Fault::Type("32 × 0-9a-f"),
            };
            self.faults.add(at, fault);
        }
        s.to_string()
    }

    fn origin(&mut self, v: &Value) -> Origin {
        self.keys(v, "origin", &["report", "created_unix", "computer", "boot"]);
        let created = v.get("created_unix").number();
        if !created.is_some_and(|c| c.fract() == 0.0 && (0.0..1e12).contains(&c)) {
            self.faults
                .add("origin.created_unix", Fault::Type("integer"));
        }
        Origin {
            report: self.mark(v.get("report"), "origin.report".into()),
            created: created.unwrap_or_default() as u64,
            computer: self.mark(v.get("computer"), "origin.computer".into()),
            boot: self.mark(v.get("boot"), "origin.boot".into()),
        }
    }

    fn step(&mut self, v: &Value, at: &str, ids: &[String]) -> Option<Step> {
        const KEYS: [&str; 11] = [
            "id",
            "action",
            "target",
            "target_name",
            "parameters",
            "purpose",
            "expected_benefit",
            "side_effects",
            "risk",
            "problem",
            "depends_on",
        ];
        if !matches!(v, Value::Map(_)) {
            self.faults.add(at, Fault::Type("object"));
            return None;
        }
        self.keys(v, at, &KEYS);
        let id = self.id(v, at);
        if ids.contains(&id) {
            self.faults.add(format!("{at}.id"), Fault::SameId);
        }
        let name = self.text(v.get("action"), format!("{at}.action"), true, SHORT);
        let action = (!name.is_empty())
            .then(|| Action::read(&name, v.get("parameters"), at, &mut self.faults))
            .flatten();
        let target = self.target(v, at, &name);
        let target_name = self.text(
            v.get("target_name"),
            format!("{at}.target_name"),
            target.is_some(),
            SHORT,
        );
        let mut after = Vec::new();
        let earlier = v.get("depends_on");
        if !matches!(earlier, Value::Null | Value::List(_)) {
            self.faults
                .add(format!("{at}.depends_on"), Fault::Type("array"));
        }
        for d in earlier.list() {
            match ids.iter().position(|i| i == d.text()) {
                Some(n) if after.contains(&n) => {}
                Some(n) => after.push(n),
                None => (self.faults).add(format!("{at}.depends_on"), Fault::UnknownStep),
            }
        }
        let claimed = match v.get("risk") {
            Value::Null => None,
            r => {
                let risk = Risk::from_id(r.text());
                if risk.is_none() {
                    let all = &["none", "low", "medium", "high"];
                    self.faults.add(format!("{at}.risk"), Fault::OneOf(all));
                }
                risk
            }
        };
        let mut long = |key: &str, need| self.text(v.get(key), format!("{at}.{key}"), need, LONG);
        let purpose = long("purpose", true);
        let benefit = long("expected_benefit", true);
        let side_effects = long("side_effects", false);
        let problem = self.text(v.get("problem"), format!("{at}.problem"), false, LONG);
        Some(Step {
            id,
            action: action?,
            target,
            target_name,
            purpose,
            benefit,
            side_effects,
            claimed,
            problem,
            after,
        })
    }

    fn id(&mut self, v: &Value, at: &str) -> String {
        let id = self.text(v.get("id"), format!("{at}.id"), true, 40);
        let sane = |b: u8| b.is_ascii_alphanumeric() || b"-_.".contains(&b);
        if !id.bytes().all(sane) {
            self.faults.add(format!("{at}.id"), Fault::Characters);
        }
        id
    }

    fn target(&mut self, v: &Value, at: &str, action: &str) -> Option<(Kind, String)> {
        let spec = CATALOG.iter().find(|s| s.id == action)?;
        let at = format!("{at}.target");
        let fault = match (v.get("target"), spec.kinds) {
            (Value::Null, []) if *v.get("target_name") == Value::Null => return None,
            (_, []) => Fault::NoTarget,
            (Value::Null, _) => Fault::NeedsTarget,
            (t, kinds) => match Kind::of(t.text()) {
                Some(k) if kinds.contains(&k) => return Some((k, t.text().to_string())),
                Some(_) => Fault::WrongKind,
                None => Fault::BadTarget,
            },
        };
        self.faults.add(at, fault);
        None
    }
}

/// What cannot be asked for twice on one target: whichever came first would
/// have been for nothing.
fn group(a: Action) -> Option<&'static str> {
    match a {
        Action::Start | Action::Stop | Action::Restart => Some("run"),
        Action::EnableStart | Action::DisableStart => Some("startup"),
        a if a.changes() => Some(a.id()),
        _ => None,
    }
}

fn read(text: &str) -> Result<Plan, Faults> {
    let v = parse_strict(text).map_err(|line| Faults::one(Fault::NotJson(line)))?;
    if v.get("format").text() != REPAIR {
        return Err(Faults::one(Fault::Format));
    }
    if v.get("format_version").number() != Some(f64::from(FORMAT)) {
        return Err(Faults::one(Fault::Version));
    }
    let mut r = Reader {
        faults: Faults::default(),
    };
    const KEYS: [&str; 8] = [
        "$schema",
        "format",
        "format_version",
        "origin",
        "title",
        "summary",
        "author",
        "steps",
    ];
    r.keys(&v, "", &KEYS);
    let origin = match v.get("origin") {
        o @ Value::Map(_) => r.origin(o),
        _ => {
            r.faults.add("origin", Fault::Missing);
            Origin::default()
        }
    };
    let title = r.text(v.get("title"), "title".into(), true, SHORT);
    let summary = r.text(v.get("summary"), "summary".into(), false, LONG);
    let author = r.text(v.get("author"), "author".into(), false, SHORT);
    let list = v.get("steps").list();
    if list.is_empty() {
        r.faults.add("steps", Fault::Missing);
    } else if list.len() > MOST_STEPS {
        r.faults.add("steps", Fault::TooMany(MOST_STEPS));
    }
    let mut ids = Vec::new();
    let mut steps: Vec<Step> = Vec::new();
    for (n, s) in list.iter().take(MOST_STEPS).enumerate() {
        let at = format!("steps[{n}]");
        let step = r.step(s, &at, &ids);
        ids.push(s.get("id").text().trim().to_string());
        let Some(step) = step else { continue };
        let same = |o: &&Step| {
            let g = group(step.action);
            g.is_some() && g == group(o.action) && o.target == step.target
        };
        if steps.iter().any(|o| same(&o)) {
            r.faults.add(at, Fault::Repeated);
        }
        steps.push(step);
    }
    if !r.faults.is_empty() {
        return Err(r.faults);
    }
    Ok(Plan {
        origin,
        title,
        summary,
        author,
        steps,
        sum: hex(&sha256(text.as_bytes())),
    })
}

impl Plan {
    /// The file again, as an assistant should write it.
    pub fn value(&self) -> Value {
        let steps = self.steps.iter().map(|s| {
            let mut all = vec![
                ("id".to_string(), s.id.as_str().into()),
                ("action".to_string(), s.action.id().into()),
            ];
            let mut add = |k: &str, v: Value| all.push((k.to_string(), v));
            if let Some((_, id)) = &s.target {
                add("target", id.as_str().into());
                add("target_name", s.target_name.as_str().into());
            }
            add("parameters", s.action.params());
            add("purpose", s.purpose.as_str().into());
            add("expected_benefit", s.benefit.as_str().into());
            if !s.side_effects.is_empty() {
                add("side_effects", s.side_effects.as_str().into());
            }
            if let Some(r) = s.claimed {
                add("risk", r.id().into());
            }
            if !s.problem.is_empty() {
                add("problem", s.problem.as_str().into());
            }
            if !s.after.is_empty() {
                let ids = s.after.iter().map(|n| self.steps[*n].id.as_str().into());
                add("depends_on", Value::List(ids.collect()));
            }
            Value::Map(all)
        });
        map([
            ("format", REPAIR.into()),
            ("format_version", f64::from(FORMAT).into()),
            ("origin", self.origin.value()),
            ("title", self.title.as_str().into()),
            ("summary", self.summary.as_str().into()),
            ("author", self.author.as_str().into()),
            ("steps", Value::List(steps.collect())),
        ])
    }
}

/// Whether a name of the plan is the one the target really has. Reports replace
/// private parts by `[user-1]` and the like, so these fit anything.
pub fn same_name(said: &str, real: &str) -> bool {
    let mut parts = Vec::new();
    let mut rest = said;
    while let Some(a) = rest.find('[') {
        let Some(b) = rest[a..].find(']') else { break };
        let inside = &rest[a + 1..a + b];
        let numbered = (inside.rsplit_once('-'))
            .is_some_and(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        if !numbered && inside.bytes().any(|b| !b.is_ascii_lowercase()) {
            break;
        }
        parts.push(&rest[..a]);
        rest = &rest[a + b + 1..];
    }
    let Some((first, middle)) = parts.split_first() else {
        return said == real;
    };
    let Some(mut left) = real.strip_prefix(first) else {
        return false;
    };
    for m in middle {
        let Some(at) = left.find(m) else { return false };
        left = &left[at + m.len()..];
    }
    left.ends_with(rest)
}

#[cfg(test)]
#[path = "plan_tests.rs"]
mod tests;
