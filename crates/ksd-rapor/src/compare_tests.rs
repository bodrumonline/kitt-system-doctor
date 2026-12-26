use super::*;
use crate::doc::When;
use crate::fixture::{identity, text as preview};
use crate::write::{Format, write};

fn item(key: &str, state: &str, last: Option<f64>) -> OldItem {
    OldItem {
        key: key.into(),
        title: format!("Title of {key}"),
        state: state.into(),
        severity: "warning".into(),
        last,
        times: None,
    }
}

fn metric(key: &str, mean: f64, samples: usize) -> OldMetric {
    OldMetric {
        key: key.into(),
        label: key.into(),
        unit: Unit::Percent,
        mean: Ok((mean, samples)),
    }
}

fn old(created: f64) -> Old {
    Old {
        kind: "full".into(),
        created,
        method: "timed".into(),
        secs: 30.0,
        log_from: Some(0.0),
        anonymous: true,
        checked: vec!["diagnosis".into(), "log".into()],
        ..Old::default()
    }
}

fn of(a: &Old, b: &Old) -> Doc {
    compare(a, b, Lang::En, true, &identity())
}

fn table<'a>(d: &'a Doc, id: &str) -> Vec<&'a Vec<Cell>> {
    (d.sections.iter().flat_map(|s| &s.blocks))
        .filter_map(|b| match b {
            Block::Table(t) if t.id == id => Some(&t.rows),
            _ => None,
        })
        .flatten()
        .collect()
}

#[test]
fn problems_are_gone_continue_or_are_new() {
    let (mut a, mut b) = (old(1000.0), old(5000.0));
    a.items = vec![item("x", "now", None), item("y", "now", None)];
    b.items = vec![item("y", "at-limit", None), item("z", "now", None)];
    let d = of(&a, &b);
    for (id, key) in [("gone", "x"), ("continuing", "y"), ("new", "z")] {
        let rows = table(&d, id);
        assert_eq!(rows.len(), 1, "{id}");
        assert_eq!(rows[0][0].text(), format!("Title of {key}"));
    }
    assert!(preview(&d).contains("not proven to be solved"));
}

#[test]
fn the_order_of_the_files_does_not_matter() {
    let (mut a, b) = (old(1000.0), old(5000.0));
    a.items = vec![item("x", "now", None)];
    assert_eq!(table(&of(&b, &a), "gone").len(), 1);
}

#[test]
fn what_was_not_looked_for_is_not_gone() {
    let (mut a, mut b) = (old(1000.0), old(5000.0));
    a.items = vec![
        item("x", "now", None),
        item("log|Service|failed|s", "now", None),
    ];
    b.checked = vec!["log".into()];
    let d = of(&a, &b);
    assert_eq!(table(&d, "gone").len(), 1);
    assert_eq!(table(&d, "unclear").len(), 1);
    // The other way round it is not new either.
    b.items = std::mem::take(&mut a.items);
    a.checked = vec![];
    b.checked = vec!["diagnosis".into(), "log".into()];
    let d = of(&a, &b);
    assert!(table(&d, "new").is_empty());
    assert_eq!(table(&d, "unclear").len(), 2);
}

#[test]
fn one_that_is_only_past_now_is_not_called_gone() {
    let (mut a, mut b) = (old(1000.0), old(5000.0));
    a.items = vec![item("x", "now", None)];
    b.items = vec![item("x", When::Earlier.id(), None)];
    let d = of(&a, &b);
    assert!(table(&d, "gone").is_empty());
    assert_eq!(table(&d, "unclear").len(), 1);
}

#[test]
fn differences_need_equal_measurements() {
    let (mut a, mut b) = (old(1000.0), old(5000.0));
    a.metrics = vec![
        metric("cpu.load", 80.0, 30),
        metric("cpu.temperature", 70.0, 1),
    ];
    b.metrics = vec![
        metric("cpu.load", 20.0, 30),
        metric("cpu.temperature", 50.0, 1),
    ];
    let difference = |d: &Doc, i: usize| table(d, "values")[i][3].clone();
    let d = of(&a, &b);
    assert_eq!(
        difference(&d, 0),
        Cell::Number(-60.0, "-60.0 points".into())
    );
    assert!(matches!(difference(&d, 1), Cell::Missing(_)));

    b.secs = 32.0;
    assert!(matches!(difference(&of(&a, &b), 0), Cell::Number(..)));
    b.secs = 60.0;
    assert!(matches!(difference(&of(&a, &b), 0), Cell::Missing(_)));
    b.secs = 30.0;
    b.method = "window-history".into();
    let d = of(&a, &b);
    assert!(matches!(difference(&d, 0), Cell::Missing(_)));
    assert!(preview(&d).contains("different ways"));
}

#[test]
fn a_value_missing_in_one_report_is_no_difference() {
    let (mut a, mut b) = (old(1000.0), old(5000.0));
    a.metrics = vec![OldMetric {
        mean: Err("no permission".into()),
        ..metric("cpu.load", 0.0, 0)
    }];
    b.metrics = vec![
        metric("cpu.load", 20.0, 30),
        metric("disk.sda.busy", 5.0, 30),
    ];
    let d = of(&a, &b);
    let rows = table(&d, "values");
    assert!(matches!(rows[0][1], Cell::Missing(_)));
    assert_eq!(rows[0][3], Cell::Empty);
    assert!(matches!(rows[1][1], Cell::Missing(_)));
}

#[test]
fn only_records_after_the_first_report_are_news() {
    let (mut a, mut b) = (old(1000.0), old(5000.0));
    let key = "log|Service|failed|";
    a.items = vec![
        item(&format!("{key}a"), "past", Some(900.0)),
        item(&format!("{key}b"), "past", Some(900.0)),
    ];
    b.items = vec![
        item(&format!("{key}a"), "past", Some(900.0)),
        item(&format!("{key}b"), "repeating", Some(3000.0)),
        item(&format!("{key}c"), "past", Some(4000.0)),
    ];
    let d = of(&a, &b);
    assert_eq!(table(&d, "recorded").len(), 2);
    let quiet = table(&d, "quiet");
    assert_eq!(quiet.len(), 1);
    assert!(quiet[0][2].text().starts_with("No new record"));
    // With a gap between the logs nobody can say that.
    b.log_from = Some(2000.0);
    let d = of(&a, &b);
    assert!(
        table(&d, "quiet")[0][2]
            .text()
            .starts_with("Not in the log")
    );
}

#[test]
fn another_computer_is_noticed() {
    let (mut a, mut b) = (old(1000.0), old(5000.0));
    a.computer = vec![("processor".into(), "One".into())];
    b.computer = vec![("processor".into(), "Two".into())];
    assert!(preview(&of(&a, &b)).contains("different computers"));
    b.computer = a.computer.clone();
    assert!(!preview(&of(&a, &b)).contains("different computers"));
}

#[test]
fn hostile_texts_of_a_file_are_cleaned() {
    let (mut a, b) = (old(1000.0), old(5000.0));
    a.items = vec![OldItem {
        title: "for alice password=hunter2".into(),
        ..item("x", "now", None)
    }];
    let d = of(&a, &b);
    for f in [Format::Markdown, Format::Json, Format::Text] {
        let s = String::from_utf8(write(&d, f)).unwrap();
        assert!(!s.contains("alice") && !s.contains("hunter2"));
    }
    for f in [Format::Pdf, Format::Xlsx] {
        assert!(!write(&d, f).is_empty());
    }
}

#[test]
fn the_same_problem_with_another_program_says_whose_it_is() {
    let (mut a, mut b) = (old(100.0), old(200.0));
    let named = |key: &str| OldItem {
        title: "One program is slow".into(),
        ..item(key, "now", None)
    };
    a.items = vec![named("slow|indexer,indexer.service"), named("lone")];
    b.items = vec![named("slow|indexer,packer.service")];
    b.items.push(OldItem {
        title: "Other".into(),
        ..item("other|x", "now", None)
    });
    let titles: Vec<String> = (measured(&a, &b).problems.into_iter())
        .map(|p| p.title)
        .collect();
    assert!(titles.contains(&"One program is slow (indexer, indexer.service)".into()));
    assert!(titles.contains(&"One program is slow (indexer, packer.service)".into()));
    assert!(titles.contains(&"Other".into()), "{titles:?}");
}
