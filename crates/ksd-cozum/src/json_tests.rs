use super::*;

#[test]
fn what_was_written_is_read_back() {
    let v = map([
        ("a", 1.5.into()),
        ("b", Value::List(vec![true.into(), Value::Null])),
        ("ç\"\\\n\u{1}", "x\ty".into()),
        ("n", 21_474_836_480.0.into()),
    ]);
    let mut w = Writer::default();
    w.value(&v);
    assert_eq!(parse_strict(&w.out), Ok(v));
}

#[test]
fn broken_text_is_no_value() {
    for bad in [
        "",
        "{",
        "{\"a\":1",
        "[1,]",
        "{\"a\" 1}",
        "1 2",
        "\"a",
        "nul",
        "1e999",
        "--1",
        "NaN",
        "{'a':1}",
        "\"\\x\"",
        "\"\\u12\"",
        "\"\\ud800\"",
        "\"\\ud83dx\"",
        "{} {}",
    ] {
        assert_eq!(parse(bad), None, "{bad}");
    }
    assert_eq!(parse(&"[".repeat(100_000)), None);
}

#[test]
fn letters_in_two_halves() {
    assert_eq!(parse("\"\\ud83d\\ude00\""), Some("😀".into()));
}

#[test]
fn only_the_strict_reader_minds_a_key_that_comes_twice() {
    let twice = r#"{"a":{"b":1,"b":2}}"#;
    assert!(parse(twice).is_some());
    assert_eq!(parse_strict(twice), Err(1));
    assert_eq!(parse_strict("{\n\"a\": 1,\n\"b\": x\n}"), Err(3));
}

#[test]
fn very_many_keys_do_not_hold_up_the_reader() {
    let keys: Vec<String> = (0..300_000).map(|n| format!("\"{n}\":0")).collect();
    let started = std::time::Instant::now();
    assert!(parse_strict(&format!("{{{}}}", keys.join(","))).is_ok());
    assert!(started.elapsed().as_secs() < 10);
}
