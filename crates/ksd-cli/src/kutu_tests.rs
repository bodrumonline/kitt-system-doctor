use super::*;

fn of(line: &str) -> Option<Order> {
    let args: Vec<String> = line.split_whitespace().map(String::from).collect();
    order(&args)
}

#[test]
fn both_languages_give_the_same_order() {
    let run = Order::Record {
        folder: "/x".into(),
        time: Some(Duration::from_secs(20)),
    };
    assert_eq!(of("run --folder /x --seconds 20").as_ref(), Some(&run));
    assert_eq!(of("calis --klasor /x --sure 20"), Some(run));
    assert_eq!(of("baslat"), Some(Order::Service(Action::Start)));
    assert_eq!(of("disable"), Some(Order::Service(Action::Disable)));
}

#[test]
fn unknown_words_are_refused() {
    for line in [
        "",
        "erase",
        "run --folder",
        "run --seconds 0",
        "stop now",
        "status --seconds 5",
    ] {
        assert_eq!(of(line), None, "{line}");
    }
}
