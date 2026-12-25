use super::*;

fn read(line: &str) -> Option<Options> {
    options(&line.split(' ').map(String::from).collect::<Vec<_>>())
}

#[test]
fn both_languages_name_the_same_options() {
    let tr =
        read("--belirti fare --hiz-testi-inen 100 --hiz-testi-giden 20 --sure 5 --hedef 192.0.2.1");
    let en = read("--symptom mouse --speed-down 100 --speed-up 20 --seconds 5 --target 192.0.2.1");
    let shown = |o: &Option<Options>| format!("{:?}", o.as_ref().expect("options are known"));
    assert_eq!(shown(&tr), shown(&en));
    assert!(shown(&en).contains("MouseLost"));
}

#[test]
fn unknown_or_senseless_options_are_refused() {
    for line in [
        "--colour red",
        "--seconds 1",
        "--symptom",
        "--target nowhere",
    ] {
        assert!(read(line).is_none(), "{line}");
    }
}
