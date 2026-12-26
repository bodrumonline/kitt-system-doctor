//! JSON Schema (2020-12) of the three files, for programs and assistants that
//! never saw this one. The schema of a plan is made from the catalog, so the
//! two cannot differ.

use crate::catalog::{CATALOG, Need, Spec};
use crate::json::{Value, Writer, map};
use crate::plan::{LONG, MOST_STEPS, SHORT};
use crate::seal::Kind;
use crate::{FORMAT, REPAIR};

pub const REPORT: &str = include_str!("../schema/ksdreport.schema.json");
pub const RESULT: &str = include_str!("../schema/ksdresult.schema.json");
/// A plan for an invented computer.
pub const EXAMPLE: &str = include_str!("../schema/example.ksdrepair");

const DIALECT: &str = "https://json-schema.org/draft/2020-12/schema";

pub fn text(v: &Value) -> String {
    let mut w = Writer::default();
    w.value(v);
    w.out + "\n"
}

fn list<'a>(all: impl IntoIterator<Item = &'a str>) -> Value {
    Value::List(all.into_iter().map(Value::from).collect())
}

fn string(longest: usize, what: &str) -> Value {
    map([
        ("type", "string".into()),
        ("minLength", 1.0.into()),
        ("maxLength", (longest as f64).into()),
        ("description", what.into()),
    ])
}

/// Explanations may be left empty where they are not required.
fn maybe(longest: usize, what: &str) -> Value {
    map([
        ("type", "string".into()),
        ("maxLength", (longest as f64).into()),
        ("description", what.into()),
    ])
}

fn pattern(p: &str, what: &str) -> Value {
    map([
        ("type", "string".into()),
        ("pattern", p.into()),
        ("description", what.into()),
    ])
}

pub fn origin() -> Value {
    let mark = |what| pattern("^[0-9a-f]{32}$", what);
    map([
        ("type", "object".into()),
        (
            "description",
            "Copied unchanged from \"origin\" of the report. The program refuses the plan if anything in it differs.".into(),
        ),
        ("additionalProperties", false.into()),
        ("required", list(["report", "created_unix", "computer", "boot"])),
        (
            "properties",
            map([
                ("report", mark("random number of the report")),
                (
                    "created_unix",
                    map([("type", "integer".into()), ("minimum", 0.0.into())]),
                ),
                ("computer", mark("mark only that computer can recognise")),
                ("boot", mark("mark of the start of the computer")),
            ]),
        ),
    ])
}

fn parameters(s: &Spec) -> Value {
    let all = s.params.iter().map(|p| {
        let mut v = match p.need {
            Need::Whole(low, high) => vec![
                ("type".to_string(), "integer".into()),
                ("minimum".into(), (low as f64).into()),
                ("maximum".into(), (high as f64).into()),
            ],
            Need::One(all) => vec![("enum".to_string(), list(all.iter().copied()))],
            Need::Flag => vec![("type".to_string(), "boolean".into())],
        };
        v.push(("description".into(), p.what.into()));
        (p.name.to_string(), Value::Map(v))
    });
    let mut v = vec![
        ("type".to_string(), "object".into()),
        ("additionalProperties".into(), false.into()),
        ("properties".into(), Value::Map(all.collect())),
        (
            "required".into(),
            list(s.params.iter().filter(|p| p.required).map(|p| p.name)),
        ),
    ];
    if s.any {
        v.push(("minProperties".into(), 1.0.into()));
    }
    Value::Map(v)
}

/// What only this action demands of a step.
fn step(s: &Spec) -> Value {
    let ids: Vec<&str> = s.kinds.iter().map(|k| k.id()).collect();
    let mut need = vec!["action"];
    let mut own = vec![
        (
            "action".to_string(),
            map([("const", s.id.into()), ("description", s.what.into())]),
        ),
        ("parameters".into(), parameters(s)),
    ];
    if s.params.iter().any(|p| p.required) || s.any {
        need.push("parameters");
    }
    if s.kinds.is_empty() {
        own.push(("target".into(), false.into()));
        own.push(("target_name".into(), false.into()));
    } else {
        need.extend(["target", "target_name"]);
        let p = format!("^({})-[0-9a-f]{{16}}$", ids.join("|"));
        own.push(("target".into(), map([("pattern", p.as_str().into())])));
    }
    map([("required", list(need)), ("properties", Value::Map(own))])
}

pub fn repair() -> Value {
    let kinds: Vec<&str> = Kind::ALL.iter().map(|k| k.id()).collect();
    let steps = map([
        ("type", "object".into()),
        ("additionalProperties", false.into()),
        ("required", list(["id", "action", "purpose", "expected_benefit"])),
        (
            "properties",
            map([
                ("id", pattern("^[A-Za-z0-9_.-]{1,40}$", "unique in the plan")),
                ("action", list_of_actions()),
                (
                    "target",
                    pattern(
                        &format!("^({})-[0-9a-f]{{16}}$", kinds.join("|")),
                        "\"id\" of one of the \"targets\" of the report, which lists the actions that go with it",
                    ),
                ),
                (
                    "target_name",
                    string(SHORT, "\"name\" of that target, copied unchanged"),
                ),
                ("parameters", map([("type", "object".into())])),
                ("purpose", string(LONG, "what the step is for, in the language of the user")),
                (
                    "expected_benefit",
                    string(LONG, "what should improve and by which measurement one can tell"),
                ),
                ("side_effects", maybe(LONG, "what the user may notice")),
                (
                    "risk",
                    map([
                        ("enum", list(["none", "low", "medium", "high"])),
                        (
                            "description",
                            "opinion of the author; the program works out the risk itself".into(),
                        ),
                    ]),
                ),
                (
                    "problem",
                    maybe(LONG, "\"key\" of the finding in the report this step is about"),
                ),
                (
                    "depends_on",
                    map([
                        ("type", "array".into()),
                        ("items", map([("type", "string".into())])),
                        (
                            "description",
                            "ids of earlier steps; the step is skipped if one of them does not succeed".into(),
                        ),
                    ]),
                ),
            ]),
        ),
        ("oneOf", Value::List(CATALOG.iter().map(step).collect())),
    ]);
    map([
        ("$schema", DIALECT.into()),
        ("title", "KITT System Doctor repair plan (.ksdrepair)".into()),
        (
            "description",
            "A proposal of steps for one computer. The user looks at every step and approves or rejects it; nothing runs by itself. There is no action for shell commands or scripts, and unknown fields make the program refuse the file.".into(),
        ),
        ("type", "object".into()),
        ("additionalProperties", false.into()),
        (
            "required",
            list(["format", "format_version", "origin", "title", "steps"]),
        ),
        (
            "properties",
            map([
                ("$schema", map([("type", "string".into())])),
                ("format", map([("const", REPAIR.into())])),
                ("format_version", map([("const", f64::from(FORMAT).into())])),
                ("origin", origin()),
                ("title", string(SHORT, "one line about the plan")),
                ("summary", maybe(LONG, "why these steps and in this order")),
                ("author", maybe(SHORT, "who or which assistant wrote the plan")),
                (
                    "steps",
                    map([
                        ("type", "array".into()),
                        ("minItems", 1.0.into()),
                        ("maxItems", (MOST_STEPS as f64).into()),
                        ("items", steps),
                    ]),
                ),
            ]),
        ),
    ])
}

fn list_of_actions() -> Value {
    map([("enum", list(CATALOG.iter().map(|s| s.id)))])
}

#[cfg(test)]
#[path = "schema_tests.rs"]
mod tests;
