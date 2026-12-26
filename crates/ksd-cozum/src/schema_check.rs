//! Checks files against the published schemas. For the tests of this crate and
//! of those that write such files.

use ksd_cozum::json::Value;

/// As much of JSON Schema as the files here use.
pub fn valid(root: &Value, s: &Value, v: &Value) -> bool {
    let Value::Map(rules) = s else {
        return *s == Value::Bool(true);
    };
    let len = |v: &Value| match v {
        Value::Text(t) => t.chars().count(),
        Value::List(l) => l.len(),
        v => v.keys().count(),
    };
    rules.iter().all(|(rule, x)| {
        let n = || x.number().unwrap();
        match rule.as_str() {
            "$schema" | "title" | "description" | "$defs" => true,
            "$ref" => {
                let at = x.text().strip_prefix("#/$defs/").unwrap();
                valid(root, root.get("$defs").get(at), v)
            }
            "type" => match (x.text(), v) {
                ("integer", Value::Number(n)) => n.fract() == 0.0,
                ("object", Value::Map(_)) | ("array", Value::List(_)) => true,
                ("string", Value::Text(_)) | ("number", Value::Number(_)) => true,
                ("boolean", Value::Bool(_)) | ("null", Value::Null) => true,
                _ => false,
            },
            "const" => x == v,
            "enum" => x.list().contains(v),
            "oneOf" => x.list().iter().filter(|s| valid(root, s, v)).count() == 1,
            "required" => (x.list().iter()).all(|k| v.keys().any(|h| h == k.text())),
            "properties" => {
                (v.keys()).all(|k| !x.keys().any(|p| p == k) || valid(root, x.get(k), v.get(k)))
            }
            "additionalProperties" => {
                assert_eq!(*x, Value::Bool(false));
                v.keys().all(|k| s.get("properties").keys().any(|p| p == k))
            }
            "items" => v.list().iter().all(|i| valid(root, x, i)),
            "minItems" | "minLength" | "minProperties" => len(v) >= n() as usize,
            "maxItems" | "maxLength" => len(v) <= n() as usize,
            "minimum" => v.number().is_none_or(|v| v >= n()),
            "maximum" => v.number().is_none_or(|v| v <= n()),
            "pattern" => fits(x.text(), v.text()),
            other => panic!("rule {other}"),
        }
    })
}

/// `^(a|b)-[0-9a-f]{16}$` and the like.
fn fits(pattern: &str, s: &str) -> bool {
    let hex = |s: &str, n| s.len() == n && s.bytes().all(|b| b"0123456789abcdef".contains(&b));
    match pattern {
        "^[0-9a-f]{32}$" => hex(s, 32),
        "^[0-9a-f]{64}$" => hex(s, 64),
        "^[A-Za-z0-9_.-]{1,40}$" => {
            let good = |b: u8| b.is_ascii_alphanumeric() || b"_.-".contains(&b);
            (1..=40).contains(&s.len()) && s.bytes().all(good)
        }
        p => {
            let kinds = p.strip_prefix("^(").unwrap();
            let kinds = kinds.strip_suffix(")-[0-9a-f]{16}$").unwrap();
            let Some((kind, mark)) = s.rsplit_once('-') else {
                return false;
            };
            kinds.split('|').any(|k| k == kind) && hex(mark, 16)
        }
    }
}
