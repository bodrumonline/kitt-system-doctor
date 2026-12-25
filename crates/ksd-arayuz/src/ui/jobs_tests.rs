use super::*;
use ksd_olcum::services::ServiceScope;

fn job(kind: Kind) -> Job {
    Job {
        kind,
        scope: ServiceScope::System,
        name: "logs.timer".into(),
        runs: "logs.service".into(),
        description: String::new(),
        schedule: vec![],
        next: None,
        last: None,
        active: true,
        autostart: "enabled".into(),
        file: String::new(),
        user: "root".into(),
    }
}

#[test]
fn filters_by_kind_and_text() {
    let j = job(Kind::Timer);
    assert!(
        shown(&j, 0, "") && shown(&j, 1, "logs") && !shown(&j, 2, "") && !shown(&j, 1, "backup")
    );
}

#[test]
fn a_missing_next_run_is_explained() {
    let now = 1_766_600_000.0;
    let mut j = job(Kind::Timer);
    let known = next_text(&j, now);
    j.active = false;
    assert_ne!(next_text(&j, now), known);
    assert_ne!(next_text(&job(Kind::Socket), now), known);
    j.next = Some(now + 7200.0);
    assert!(next_text(&j, now).contains("(2 "));
}
