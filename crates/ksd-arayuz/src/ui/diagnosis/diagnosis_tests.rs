use super::*;

#[test]
fn only_the_fields_of_the_symptom_matter() {
    let o = options(1, "nonsense", "65,81", "").unwrap();
    assert_eq!(o.symptom, Symptom::SlowInternet);
    assert_eq!((o.period, o.speed_test.up_bps), (None, None));
    assert!((o.speed_test.down_bps.unwrap() - 8_226_250.0).abs() < 1.0);

    let o = options(2, "19:40-19:51", "nonsense", "").unwrap();
    let (from, to) = o.period.unwrap();
    assert_eq!(to - from, 12.0 * 60.0);
}

#[test]
fn wrong_input_is_named_and_starts_nothing() {
    assert_eq!(options(0, "", "fast", "").err(), Some(Problem::Speed));
    assert_eq!(
        options(3, "25:00-26:00", "", "").err(),
        Some(Problem::Period)
    );
    let mut s = State {
        symptom: 3,
        ..State::default()
    };
    s.start("abc", "", "");
    assert!(s.run.is_none());
    assert!(!s.status().is_empty());
}

#[test]
fn cancelling_tells_the_measurement_to_stop() {
    let mut s = State::default();
    s.start("", "", "");
    let cancel = s.run.as_ref().unwrap().cancel.clone();
    s.cancel();
    assert!(cancel.load(Ordering::Relaxed));
    assert!(!s.poll());
}

#[test]
fn the_start_page_looks_again_sooner_when_something_changed() {
    let secs = Duration::from_secs;
    assert!(due(None, 0, secs(0)));
    assert!(!due(Some((secs(30), 0)), 0, secs(9)) && due(Some((secs(30), 0)), 1, secs(9)));
    assert!(!due(Some((secs(30), 1)), 1, secs(9)) && due(Some((secs(61), 1)), 1, secs(9)));
    assert!(!due(Some((secs(5), 0)), 1, secs(9)));
    assert!(due(Some((secs(601), 0)), 0, secs(9)));
    assert!(due(Some((secs(30), 0)), OFFLINE, secs(9)));
    assert!(!due(Some((secs(61), OFFLINE)), OFFLINE, secs(9)));
    // A short peak is not worth a look.
    assert!(!due(Some((secs(30), 0)), 1, secs(1)));
}

#[test]
fn a_running_diagnosis_is_never_replaced_by_a_look() {
    let mut s = State::default();
    s.start("", "", "");
    s.look_if_due(7);
    assert!(s.detailed_run().is_some());
    s.stop_look();
    assert!(s.detailed_run().is_some());
}

fn found(id: &'static str, severity: Severity) -> Finding {
    let text = || Text::name("x");
    Finding {
        id,
        severity,
        problem: text(),
        responsible: None,
        cause: text(),
        certainty: ksd_teshis::finding::Certainty::Proven,
        evidence: vec![text()],
        impact: text(),
        open: vec![],
        remedies: vec![],
        places: vec![],
    }
}

fn verdict_of(findings: Vec<Finding>, asked_past: bool) -> (i32, String) {
    let r = Report {
        findings,
        ..Report::default()
    };
    verdict(&r, asked_past)
}

#[test]
fn the_headline_names_what_the_cards_show() {
    use Severity::*;
    let quiet = verdict_of(vec![], false);
    assert_eq!(quiet, (0, "No problem in sight right now".into()));
    // A resource at its limit is no fault, and is not hidden either.
    let (level, text) = verdict_of(vec![found("link-full", Note)], false);
    assert_eq!(level, 0);
    assert!(text.contains("1 resource works at its limit"), "{text}");
    // Yesterday's crash is no alarm of this moment.
    let (level, text) = verdict_of(vec![found("oom", Serious)], false);
    assert_eq!(level, 0);
    assert!(text.contains("No problem") && text.contains("1 past event"));
    // Unless that is what was asked for.
    let (level, text) = verdict_of(vec![found("usb", Warning)], true);
    assert_eq!((level, text.contains("No problem")), (1, false));
    let (level, text) = verdict_of(vec![found("queue", Serious), found("usb", Note)], false);
    assert_eq!(level, 2);
    assert_eq!(text, "1 serious problem · 1 past event on record");
}
