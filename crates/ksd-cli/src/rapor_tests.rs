use super::*;

fn of(s: &str) -> Option<Order> {
    order(&s.split_whitespace().map(String::from).collect::<Vec<_>>())
}

#[test]
fn reads_options_in_both_languages() {
    let tr = of("--tur ag --sure 30 --gunluk 168 --bicim pdf --dosya a.pdf --anonim-degil");
    let en = of("--kind network --seconds 30 --log 168 --format pdf --file a.pdf --not-anonymous");
    assert_eq!(tr, en);
    let o = tr.unwrap();
    assert_eq!(
        (o.kind, o.seconds, o.anonymous),
        (Kind::Network, Some(30), false)
    );
}

#[test]
fn is_anonymous_and_sends_nothing_unless_asked() {
    let o = of("").unwrap();
    assert!(o.anonymous && !o.latency);
    assert_eq!(o.kind, Kind::Full);
}

#[test]
fn refuses_what_it_does_not_know() {
    for s in [
        "--tur x",
        "--sure 1",
        "--sure 9999",
        "--gunluk 0",
        "--bicim doc",
        "--dosya",
        "x",
        "--bolumler a",
        "--karsilastir a.json",
    ] {
        assert_eq!(of(s), None, "{s}");
    }
}

#[test]
fn the_text_for_an_ai_is_never_saved_as_something_else() {
    assert!(of("--yapay-zeka").is_some());
    assert!(of("--for-ai --file a.md").is_some());
    for s in [
        "--for-ai --format pdf --file a.pdf",
        "--for-ai --file a.xlsx",
        "--yapay-zeka --bicim json",
    ] {
        assert_eq!(of(s), None, "{s}");
    }
}
