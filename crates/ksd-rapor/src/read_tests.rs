use super::*;
use crate::doc::Kind;
use crate::fixture::{NOW, doc};
use crate::write::{Format, write};

fn json(kind: Kind) -> String {
    String::from_utf8(write(&doc(kind, Lang::En, true), Format::Json)).unwrap()
}

#[test]
fn reads_values_and_refuses_the_rest() {
    let v = parse(r#" {"a": [1, -2.5e1, true, null], "b": "x\n\u0131\"", "c": {}} "#).unwrap();
    assert_eq!(v.get("a").list()[1], Value::Number(-25.0));
    assert_eq!(v.get("b").text(), "x\nı\"");
    assert_eq!(v.get("missing"), &Value::Null);
    for s in [
        "",
        "{",
        "[1,]",
        "{\"a\"}",
        "\"open",
        "1 2",
        "nul",
        "\"\\u12\"",
        "\"\\x\"",
        "1e999",
        "é",
    ] {
        assert_eq!(parse(s), None, "{s}");
    }
    assert_eq!(parse(&"[".repeat(100_000)), None);
}

#[test]
fn a_written_report_comes_back() {
    let old = report(&json(Kind::Full)).unwrap();
    assert_eq!(
        (old.created, old.secs, old.method.as_str()),
        (NOW, 10.0, "timed")
    );
    assert_eq!(old.checked, ["diagnosis", "log", "sessions"]);
    assert!(old.anonymous);
    let load = old.metrics.iter().find(|m| m.key == "cpu.load").unwrap();
    assert_eq!(load.mean, Ok((25.0, 2)));
    assert!(
        old.items
            .iter()
            .any(|i| i.key == "disk-wait|sda,backup" && i.state == "now")
    );
    assert!(
        old.items
            .iter()
            .any(|i| i.key == "log|Service|Program crashed|viewer" && i.last.is_some())
    );
}

#[test]
fn other_files_are_refused() {
    assert_eq!(report("{}"), Err(Wrong::NotReport));
    assert_eq!(report("no json"), Err(Wrong::NotReport));
    let newer = json(Kind::Full).replace("\"format_version\": 1", "\"format_version\": 2");
    assert_eq!(report(&newer), Err(Wrong::Newer));
    assert_eq!(report(&json(Kind::Single(0))), Err(Wrong::Nothing));
}

#[test]
fn numbers_of_placeholders_do_not_tell_reports_apart() {
    assert_eq!(same_key("disk-space|[path-3]"), "disk-space|[path]");
    assert_eq!(same_key("a [x] [private-ip-12]!"), "a [x] [private-ip]!");
    assert_eq!(same_key("open [ end"), "open [ end");
}
