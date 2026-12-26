use super::*;
use crate::json::parse;
use crate::plan;
use crate::schema_check::valid;

/// With `KSD_WRITE_SCHEMA=1` the file is written instead.
#[test]
fn the_published_schema_of_a_plan_is_the_one_of_the_catalog() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/schema/ksdrepair.schema.json");
    let now = text(&repair());
    if std::env::var_os("KSD_WRITE_SCHEMA").is_some() {
        std::fs::write(path, &now).unwrap();
    }
    assert!(std::fs::read_to_string(path).unwrap() == now);
}

#[test]
fn the_example_is_a_plan() {
    let v = parse(EXAMPLE).unwrap();
    assert!(valid(&repair(), &repair(), &v));
    let p = plan::from_bytes(EXAMPLE.as_bytes()).unwrap();
    assert_eq!(p.steps.len(), 4);
    assert!(valid(&repair(), &repair(), &p.value()));
}

/// What the program refuses must not look right to whoever used the schema.
#[test]
fn schema_and_program_refuse_the_same() {
    let s = repair();
    let long = format!("\"purpose\": \"{}\"", "x".repeat(LONG + 1));
    for (from, to) in [
        ("\"service.inspect\"", "\"shell\""),
        ("\"cpu_percent\": 100", "\"cpu_percent\": 1"),
        ("\"cpu_percent\": 100", "\"command\": \"reboot\""),
        ("\"level\": \"low\"", "\"level\": \"high\""),
        ("\"level\": \"low\"", ""),
        ("service-0123456789abcdef", "wifi-0123456789abcdef"),
        ("service-0123456789abcdef", "demo-indexer.service"),
        ("\"risk\": \"none\"", "\"script\": \"x\""),
        ("\"risk\": \"none\"", "\"risk\": \"safe\""),
        (
            "\"action\": \"system.compare\"",
            "\"action\": \"service.stop\"",
        ),
        ("\"id\": \"look\",", ""),
        ("\"id\": \"look\"", "\"id\": \"look at\""),
        (
            "\"purpose\": \"Check whether the limits made a difference.\"",
            &long,
        ),
        ("\"boot\": \"f0", "\"boot\": \"zz"),
        ("\"format_version\": 1", "\"format_version\": 2"),
    ] {
        assert!(EXAMPLE.contains(from), "{from}");
        let bad = EXAMPLE.replace(from, to);
        assert!(!valid(&s, &s, &parse(&bad).unwrap()), "schema: {to}");
        assert!(plan::from_bytes(bad.as_bytes()).is_err(), "program: {to}");
    }
}
