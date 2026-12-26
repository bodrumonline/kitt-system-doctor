use super::*;

#[test]
fn every_class_is_explained_in_both_languages() {
    for c in Class::ALL {
        let a = about(c);
        let all = [&a.title, &a.meaning]
            .into_iter()
            .chain(&a.causes)
            .chain(&a.remedies);
        for t in all {
            assert!(!t.tr.is_empty() && !t.en.is_empty(), "{c:?}");
        }
        assert!(!a.causes.is_empty() && !a.remedies.is_empty(), "{c:?}");
    }
}

#[test]
fn titles_differ() {
    let mut all: Vec<String> = Class::ALL.iter().map(|c| about(*c).title.en).collect();
    all.sort();
    all.dedup();
    assert_eq!(all.len(), Class::ALL.len());
}
