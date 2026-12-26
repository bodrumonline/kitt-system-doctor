use super::*;

fn of(s: &str) -> Option<Order> {
    order(&s.split_whitespace().map(String::from).collect::<Vec<_>>())
}

#[test]
fn reads_options_in_both_languages() {
    assert_eq!(of("--sema"), of("--schema"));
    assert_eq!(of("--ornek"), of("--example"));
    let tr = of("--talep --anonim-degil --dosya a.md");
    assert_eq!(tr, of("--request --file a.md --not-anonymous"));
    assert!(tr.is_some());
    assert_eq!(of("a.ksdrepair"), Some(Order::Check("a.ksdrepair".into())));
    assert_eq!(of("-"), Some(Order::Check("-".into())));
}

#[test]
fn there_is_no_way_to_apply_a_plan_here() {
    for s in [
        "",
        "--uygula a",
        "--apply a",
        "a --yes",
        "--talep a",
        "--sema a",
    ] {
        assert_eq!(of(s), None, "{s}");
    }
}

#[test]
fn a_request_is_anonymous_unless_asked_otherwise() {
    let Some(Order::Request { anonymous, file }) = of("--request") else {
        panic!("not a request");
    };
    assert!(anonymous && file.is_none());
}
