//! JSON as the files use it: a reader that takes nothing for granted, because
//! files may come from anywhere, and a writer with a fixed layout.

use std::collections::HashSet;

/// Deeper than any report; stops a hostile file before the stack ends.
const DEEPEST: usize = 40;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    List(Vec<Value>),
    Map(Vec<(String, Value)>),
}

impl Value {
    pub fn get(&self, key: &str) -> &Value {
        match self {
            Value::Map(m) => m
                .iter()
                .find(|(k, _)| k == key)
                .map_or(&Value::Null, |v| &v.1),
            _ => &Value::Null,
        }
    }

    pub fn text(&self) -> &str {
        if let Value::Text(s) = self { s } else { "" }
    }

    pub fn number(&self) -> Option<f64> {
        if let Value::Number(v) = self {
            Some(*v)
        } else {
            None
        }
    }

    pub fn flag(&self) -> Option<bool> {
        if let Value::Bool(v) = self {
            Some(*v)
        } else {
            None
        }
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> {
        let all: &[(String, Value)] = if let Value::Map(m) = self { m } else { &[] };
        all.iter().map(|(k, _)| k.as_str())
    }

    pub fn list(&self) -> &[Value] {
        if let Value::List(l) = self { l } else { &[] }
    }
}

struct Parser<'a> {
    s: &'a str,
    at: usize,
    /// Refuse an object that names the same key twice.
    strict: bool,
}

pub fn parse(s: &str) -> Option<Value> {
    read(s, false).ok()
}

/// Two programs may read `{"a":1,"a":2}` differently, so a file that leads to
/// changes must not hold such a thing. The error is the line it was found in.
pub fn parse_strict(s: &str) -> Result<Value, usize> {
    read(s, true)
}

fn read(s: &str, strict: bool) -> Result<Value, usize> {
    let mut p = Parser { s, at: 0, strict };
    let value = p.value(0);
    p.space();
    let value = value.filter(|_| p.rest().is_empty());
    value.ok_or_else(|| {
        let at = p.at.min(s.len());
        1 + s.as_bytes()[..at].iter().filter(|b| **b == b'\n').count()
    })
}

impl Parser<'_> {
    fn rest(&self) -> &str {
        &self.s[self.at..]
    }

    fn space(&mut self) {
        let rest = self.rest();
        self.at += rest.len() - rest.trim_start_matches([' ', '\n', '\r', '\t']).len();
    }

    fn take(&mut self, word: &str) -> Option<()> {
        self.space();
        self.rest().starts_with(word).then(|| self.at += word.len())
    }

    fn value(&mut self, depth: usize) -> Option<Value> {
        if depth > DEEPEST {
            return None;
        }
        self.space();
        match self.rest().bytes().next()? {
            b'{' => {
                let mut all = Vec::new();
                let mut seen = HashSet::new();
                self.take("{")?;
                if self.take("}").is_some() {
                    return Some(Value::Map(all));
                }
                loop {
                    self.space();
                    let key = self.string()?;
                    if self.strict && !seen.insert(key.clone()) {
                        return None;
                    }
                    self.take(":")?;
                    all.push((key, self.value(depth + 1)?));
                    if self.take(",").is_none() {
                        self.take("}")?;
                        return Some(Value::Map(all));
                    }
                }
            }
            b'[' => {
                let mut all = Vec::new();
                self.take("[")?;
                if self.take("]").is_some() {
                    return Some(Value::List(all));
                }
                loop {
                    all.push(self.value(depth + 1)?);
                    if self.take(",").is_none() {
                        self.take("]")?;
                        return Some(Value::List(all));
                    }
                }
            }
            b'"' => self.string().map(Value::Text),
            b't' => self.take("true").map(|()| Value::Bool(true)),
            b'f' => self.take("false").map(|()| Value::Bool(false)),
            b'n' => self.take("null").map(|()| Value::Null),
            _ => {
                let rest = self.rest();
                let end = rest
                    .find(|c: char| !matches!(c, '0'..='9' | '-' | '+' | '.' | 'e' | 'E'))
                    .unwrap_or(rest.len());
                let v: f64 = rest[..end].parse().ok()?;
                self.at += end;
                v.is_finite().then_some(Value::Number(v))
            }
        }
    }

    fn string(&mut self) -> Option<String> {
        let mut out = String::new();
        let mut chars = self.rest().strip_prefix('"')?.char_indices();
        while let Some((i, c)) = chars.next() {
            match c {
                '"' => {
                    self.at += i + 2;
                    return Some(out);
                }
                '\\' => match chars.next()?.1 {
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    'b' | 'f' => out.push(' '),
                    'u' => {
                        let mut code = || {
                            (0..4).try_fold(0, |v, _| Some(v * 16 + chars.next()?.1.to_digit(16)?))
                        };
                        let mut c = code()?;
                        // Letters outside the first plane come in two halves.
                        if (0xd800..0xdc00).contains(&c) {
                            if (chars.next()?.1, chars.next()?.1) != ('\\', 'u') {
                                return None;
                            }
                            let mut code = || {
                                (0..4).try_fold(0, |v, _| {
                                    Some(v * 16 + chars.next()?.1.to_digit(16)?)
                                })
                            };
                            let low = code()?.checked_sub(0xdc00).filter(|l| *l < 0x400)?;
                            c = 0x10000 + ((c - 0xd800) << 10) + low;
                        }
                        out.push(char::from_u32(c)?);
                    }
                    c @ ('"' | '\\' | '/') => out.push(c),
                    _ => return None,
                },
                c => out.push(c),
            }
        }
        None
    }
}

#[derive(Default)]
pub struct Writer {
    pub out: String,
    depth: usize,
    /// The next entry is the first one of its object or list.
    first: bool,
}

impl Writer {
    fn line(&mut self) {
        self.out.push('\n');
        self.out.push_str(&" ".repeat(self.depth));
    }

    pub fn item(&mut self) -> &mut Self {
        if !std::mem::take(&mut self.first) {
            self.out.push(',');
        }
        self.line();
        self
    }

    pub fn key(&mut self, k: &str) -> &mut Self {
        self.item();
        self.text(k);
        self.out.push_str(": ");
        self
    }

    fn within(&mut self, ends: [char; 2], fill: impl FnOnce(&mut Self)) {
        self.out.push(ends[0]);
        self.depth += 1;
        self.first = true;
        fill(self);
        self.depth -= 1;
        if !std::mem::take(&mut self.first) {
            self.line();
        }
        self.out.push(ends[1]);
    }

    pub fn object(&mut self, fill: impl FnOnce(&mut Self)) {
        self.within(['{', '}'], fill);
    }

    pub fn array(&mut self, fill: impl FnOnce(&mut Self)) {
        self.within(['[', ']'], fill);
    }

    pub fn raw(&mut self, s: &str) {
        self.out.push_str(s);
    }

    pub fn boolean(&mut self, v: bool) {
        self.raw(if v { "true" } else { "false" });
    }

    pub fn number(&mut self, v: f64) {
        if v.is_finite() {
            // Three decimals are more than any of the measurements has.
            let v = (v * 1000.0).round() / 1000.0;
            self.out.push_str(&format!("{v}"));
        } else {
            self.raw("null");
        }
    }

    pub fn text(&mut self, s: &str) {
        self.out.push('"');
        for c in s.chars() {
            match c {
                '"' => self.out.push_str("\\\""),
                '\\' => self.out.push_str("\\\\"),
                '\n' => self.out.push_str("\\n"),
                '\r' => self.out.push_str("\\r"),
                '\t' => self.out.push_str("\\t"),
                c if c.is_control() => self.out.push_str(&format!("\\u{:04x}", c as u32)),
                c => self.out.push(c),
            }
        }
        self.out.push('"');
    }
}

impl Writer {
    pub fn value(&mut self, v: &Value) {
        match v {
            Value::Null => self.raw("null"),
            Value::Bool(b) => self.boolean(*b),
            Value::Number(n) => self.number(*n),
            Value::Text(s) => self.text(s),
            Value::List(l) => self.array(|j| {
                for v in l {
                    j.item().value(v);
                }
            }),
            Value::Map(m) => self.object(|j| {
                for (k, v) in m {
                    j.key(k).value(v);
                }
            }),
        }
    }
}

/// `map([("a", 1.0.into())])`
pub fn map<const N: usize>(all: [(&str, Value); N]) -> Value {
    Value::Map(all.map(|(k, v)| (k.to_string(), v)).into())
}

impl From<f64> for Value {
    fn from(v: f64) -> Self {
        Value::Number(v)
    }
}

impl From<bool> for Value {
    fn from(v: bool) -> Self {
        Value::Bool(v)
    }
}

impl From<&str> for Value {
    fn from(v: &str) -> Self {
        Value::Text(v.into())
    }
}

impl<T: Into<Value>> From<Option<T>> for Value {
    fn from(v: Option<T>) -> Self {
        v.map_or(Value::Null, Into::into)
    }
}

#[cfg(test)]
#[path = "json_tests.rs"]
mod tests;
