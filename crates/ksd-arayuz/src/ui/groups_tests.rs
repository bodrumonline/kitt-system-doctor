use super::*;
use ksd_olcum::reading::Why;
use slint::Model;

#[test]
fn an_unmeasured_value_shows_its_reason_and_looks_different() {
    let asleep: Reading<u32> = Reading::Unmeasured(Why::Asleep);
    let g = Group::new("x").reading("a", &asleep, |v| v.to_string());
    assert_eq!(g.rows[0].level, NOT_MEASURED);
    assert!(!g.rows[0].value.contains('0') && !g.rows[0].value.is_empty());
}

#[test]
fn a_group_keeps_its_side_and_its_model() {
    let mut shown = Groups::default();
    let make = |rows: usize| {
        let mut first = Group::new("first");
        for i in 0..rows {
            first = first.row("r", i.to_string());
        }
        vec![first, Group::new("second").row("a", "1")]
    };
    let (left, right) = shown.show(make(1));
    let before = left.row_data(0).unwrap().rows;
    let (left, _) = shown.show(make(5));
    assert_eq!(left.row_data(0).unwrap().rows, before);
    assert_eq!(before.row_count(), 5);
    assert_eq!(right.row_data(0).unwrap().title, "second");
    // Empty groups take no place.
    let (left, right) = shown.show(vec![Group::new("empty"), Group::new("b").row("a", "1")]);
    assert_eq!((left.row_count(), right.row_count()), (1, 0));
}
