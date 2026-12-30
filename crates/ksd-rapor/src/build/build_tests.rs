use super::*;
use crate::fixture::{NOW, doc, raw, text as preview};
use crate::write::{Format, write};

fn section<'a>(d: &'a Doc, id: &str) -> Option<&'a Section> {
    d.sections.iter().find(|s| s.id == id)
}

fn items(s: &Section) -> Vec<(&'static str, &Item)> {
    (s.blocks.iter())
        .filter_map(|b| match b {
            Block::Items { id, items, .. } => Some(items.iter().map(move |i| (*id, i))),
            _ => None,
        })
        .flatten()
        .collect()
}

#[test]
fn every_kind_has_its_parts() {
    let ids = |k| -> Vec<&str> {
        let d = doc(k, Lang::En, true);
        d.sections.iter().map(|s| s.id).collect()
    };
    assert_eq!(
        ids(Kind::Full),
        [
            "summary",
            "problems",
            "load",
            "hardware",
            "processes",
            "services",
            "network",
            "errors",
            "crash",
            "unmeasured",
            "about"
        ]
    );
    assert_eq!(
        ids(Kind::Crash),
        ["crash", "hardware", "unmeasured", "about"]
    );
    assert_eq!(
        ids(Kind::Errors),
        ["summary", "errors", "unmeasured", "about"]
    );
    assert_eq!(
        ids(Kind::Software),
        [
            "summary",
            "problems",
            "load",
            "processes",
            "services",
            "unmeasured",
            "about"
        ]
    );
    assert!(ids(Kind::Network).contains(&"network"));
    assert!(ids(Kind::Hardware).contains(&"hardware"));
    assert_eq!(ids(Kind::Single(0)), ["finding", "about"]);
}

#[test]
fn a_custom_report_has_only_what_was_chosen() {
    let d = build(
        &raw(),
        &Choice {
            kind: Kind::Custom,
            areas: vec![Area::Network],
            lang: Lang::En,
            anonymous: true,
        },
    );
    let ids: Vec<&str> = d.sections.iter().map(|s| s.id).collect();
    assert_eq!(ids, ["network", "unmeasured", "about"]);
    assert!(d.metrics.iter().all(|m| m.key.starts_with("net.")));
    assert!(d.meta.checked.is_empty());
    assert_eq!(d.meta.log, None);
}

#[test]
fn present_and_past_are_kept_apart() {
    let d = doc(Kind::Full, Lang::En, true);
    let now = items(section(&d, "problems").unwrap());
    let past = items(section(&d, "errors").unwrap());
    let titles = |v: &[(&str, &Item)], id: &str| -> Vec<String> {
        (v.iter().filter(|(b, _)| *b == id))
            .map(|(_, i)| i.title.clone())
            .collect()
    };
    assert_eq!(
        titles(&now, "now"),
        ["Disk sda is slow", "Service failed: example.service"]
    );
    assert_eq!(titles(&now, "at_limit"), ["The processor is at its limit"]);
    assert_eq!(
        titles(&past, "past"),
        ["The kernel ended a program", "Program crashed: viewer"]
    );
    assert!(now.iter().all(|(_, i)| i.when.is_current()));
    assert!(past.iter().all(|(_, i)| !i.when.is_current()));
}

#[test]
fn an_old_diagnosis_is_not_called_present() {
    let mut r = raw();
    r.created = NOW + 300.0;
    let choice = Choice {
        kind: Kind::Problems,
        areas: vec![],
        lang: Lang::En,
        anonymous: true,
    };
    let d = build(&r, &choice);
    let found = items(section(&d, "problems").unwrap());
    let disk = found
        .iter()
        .find(|(_, i)| i.title.contains("slow"))
        .unwrap();
    assert_eq!((disk.0, disk.1.when), ("earlier", When::Earlier));
}

#[test]
fn the_error_report_also_names_what_goes_on() {
    let d = doc(Kind::Errors, Lang::En, true);
    let found = items(section(&d, "errors").unwrap());
    assert!(found.iter().any(|(id, _)| *id == "ongoing"));
    // What only the diagnosis measured is not an error of the log.
    let text = preview(&d);
    assert!(!text.contains("The processor is at its limit") && !text.contains("sda is slow"));
    assert!(text.contains("The kernel ended a program"));
}

#[test]
fn nothing_private_is_left_in_any_format() {
    for lang in [Lang::Tr, Lang::En] {
        for kind in [Kind::Full, Kind::Single(0), Kind::Single(3)] {
            let d = doc(kind, lang, true);
            for f in [Format::Markdown, Format::Json, Format::Text] {
                let text = String::from_utf8(write(&d, f)).unwrap();
                for word in [
                    "alice",
                    "Alice",
                    "atlas-box",
                    "10.0.0.3",
                    "hunter2",
                    "SN12345XYZ",
                    "Alice Home",
                    "Private Notes",
                    "secretfile",
                ] {
                    assert!(!text.contains(word), "{word} in {f:?} of {kind:?}");
                }
            }
        }
    }
}

#[test]
fn switched_off_it_keeps_names_but_no_secrets() {
    let text = preview(&doc(Kind::Full, Lang::En, false));
    assert!(text.contains("atlas-box") && text.contains("10.0.0.3"));
    assert!(!text.contains("hunter2"));
    assert!(text.contains("switched anonymisation off"));
    let json = String::from_utf8(write(&doc(Kind::Full, Lang::En, false), Format::Json)).unwrap();
    assert!(!json.contains("hunter2") && json.contains("secretfile"));
}

#[test]
fn missing_values_are_named_and_never_zero() {
    let d = doc(Kind::Full, Lang::En, true);
    let temperature = d
        .metrics
        .iter()
        .find(|m| m.key == "cpu.temperature")
        .unwrap();
    assert!(temperature.stat.is_err());
    let Some(Block::Lines { lines, .. }) = section(&d, "unmeasured").unwrap().blocks.first() else {
        panic!("no list of what is missing");
    };
    for part in [
        "Processor temperature",
        "Wi-Fi was not looked at",
        "Health of disk",
        "speed test",
        "administrator",
    ] {
        assert!(lines.iter().any(|l| l.contains(part)), "{part}: {lines:?}");
    }
}

#[test]
fn an_unread_log_is_not_a_log_without_errors() {
    let mut r = raw();
    r.log = Some(ksd_olcum::reading::Why::PermissionDenied);
    r.incidents.clear();
    let choice = Choice {
        kind: Kind::Errors,
        areas: vec![],
        lang: Lang::En,
        anonymous: true,
    };
    let text = preview(&build(&r, &choice));
    assert!(text.contains("could not be read"));
    assert!(!text.contains("No record of an error was found"));
    assert!(build(&r, &choice).meta.checked.is_empty());
}

#[test]
fn what_no_readable_record_tells_is_not_counted_as_zero() {
    let mut r = raw();
    r.kernel_log = Some(ksd_olcum::reading::Why::PermissionDenied);
    for i in &mut r.incidents {
        (i.first, i.last, i.times, i.records, i.hidden) = (None, None, 0, 0, true);
    }
    let choice = Choice {
        kind: Kind::Errors,
        areas: vec![],
        lang: Lang::En,
        anonymous: true,
    };
    let text = crate::write::for_ai(&build(&r, &choice));
    assert!(!text.contains("**Times:** 0"), "{text}");
    assert!(
        text.contains("| _not readable_ | _not readable_ | _not readable_ | _not readable_ |"),
        "{text}"
    );
    assert!(text.contains("(kernel log not readable)"), "{text}");
}

#[test]
fn the_tree_leads_to_the_busy_process() {
    let d = doc(Kind::Software, Lang::En, true);
    let tree = section(&d, "processes")
        .unwrap()
        .blocks
        .iter()
        .find_map(|b| match b {
            Block::Tree { nodes, .. } => Some(nodes),
            _ => None,
        });
    let line: Vec<(usize, &str)> = (tree.unwrap().iter())
        .map(|n| (n.depth, n.name.as_str()))
        .collect();
    assert_eq!(line, [(0, "systemd"), (1, "sh"), (2, "backup")]);
    assert_eq!(tree.unwrap()[2].unit, "backup.service");
}

#[test]
fn both_languages_have_the_same_shape() {
    let shape = |l| -> Vec<(String, usize)> {
        let d = doc(Kind::Full, l, true);
        (d.sections.iter())
            .map(|s| (s.id.to_string(), s.blocks.len()))
            .collect()
    };
    assert_eq!(shape(Lang::Tr), shape(Lang::En));
    let tr = preview(&doc(Kind::Full, Lang::Tr, true));
    for english in ["Problems going on", "not measured", "Summary", "Processes"] {
        assert!(!tr.contains(english), "{english}");
    }
}

#[test]
fn device_events_carry_every_part_of_the_model() {
    let d = doc(Kind::Errors, Lang::En, true);
    let errors = section(&d, "errors").unwrap();
    let table = (errors.blocks.iter())
        .find_map(|b| match b {
            Block::Table(t) if t.id == "device-events" => Some(t),
            _ => None,
        })
        .unwrap();
    let at = |key: &str| table.columns.iter().position(|c| c.key == key).unwrap();
    let row = (table.rows.iter())
        .find(|r| {
            r[at("class")].text() == "pcie_resume" && r[at("address")].text() == "0000:0f:00.0"
        })
        .unwrap();
    let cell = |key: &str| row[at(key)].text();
    assert_eq!(cell("pci_id"), "1b21:2421");
    assert_eq!(cell("severity"), "Serious");
    assert_eq!(cell("pattern"), "Failed recovery");
    assert_eq!(cell("records"), "7");
    assert!(cell("id").starts_with("event-") && cell("related").contains("event-"));
    assert!(cell("record").contains("65535ms"));
    assert_eq!(cell("boot"), "one");
    // The network report is about something else.
    let d = doc(Kind::Network, Lang::En, true);
    let has = |b: &Block| matches!(b, Block::Table(t) if t.id == "device-events");
    assert!(!d.sections.iter().flat_map(|s| &s.blocks).any(has));
}

fn table<'a>(s: &'a Section, id: &str) -> &'a Table {
    (s.blocks.iter())
        .find_map(|b| match b {
            Block::Table(t) if t.id == id => Some(t),
            _ => None,
        })
        .unwrap()
}

#[test]
fn the_crash_report_keeps_sessions_and_certainty_apart() {
    for l in [Lang::En, Lang::Tr] {
        let d = doc(Kind::Crash, l, true);
        let s = section(&d, "crash").unwrap();
        for t in s.blocks.iter().filter_map(|b| match b {
            Block::Table(t) => Some(t),
            _ => None,
        }) {
            assert!(
                t.rows.iter().all(|r| r.len() == t.columns.len()),
                "{}",
                t.id
            );
        }
    }
    let d = doc(Kind::Crash, Lang::En, true);
    let s = section(&d, "crash").unwrap();
    let at = |t: &Table, key: &str| t.columns.iter().position(|c| c.key == key).unwrap();

    let line = table(s, "crash-timeline");
    let resume = (line.rows.iter())
        .find(|r| r[at(line, "text")].text().contains("65535ms"))
        .unwrap();
    assert_eq!(resume[at(line, "apart_seconds")].text(), "-3 min 16 s");
    assert_eq!(resume[at(line, "address")].text(), "0000:0f:00.0");
    assert_eq!(resume[at(line, "boot")].text(), "one");
    // What the restart wrote is in a table of its own.
    let after = table(s, "crash-after");
    assert!(
        after
            .rows
            .iter()
            .all(|r| matches!(r[1], Cell::Number(v, _) if v >= 0.0))
    );
    assert!(
        line.rows
            .iter()
            .all(|r| matches!(r[1], Cell::Number(v, _) if v <= 0.0))
    );

    let c = table(s, "crash-candidates");
    assert!(
        c.rows
            .iter()
            .all(|r| r[at(c, "certainty")].text() != "Proven")
    );
    let devices = table(s, "crash-devices");
    let fence = (devices.rows.iter())
        .find(|r| r[at(devices, "address")].text() == "0000:73:00.0")
        .unwrap();
    assert_eq!(
        fence[at(devices, "role")].text(),
        "Graphics inside the processor"
    );
    let has =
        |id: &str| (s.blocks.iter()).any(|b| matches!(b, Block::Lines { id: i, .. } if *i == id));
    assert!(has("crash-proof") && has("crash-open") && has("crash-limits"));
}

#[test]
fn a_computer_without_a_crash_is_not_called_healthy() {
    let mut r = raw();
    let a = r.crash.as_mut().unwrap();
    a.sessions.retain(|s| !s.ended.is_crash());
    a.crashes = 0;
    a.common.clear();
    let choice = Choice {
        kind: Kind::Crash,
        areas: vec![],
        lang: Lang::En,
        anonymous: true,
    };
    let text = preview(&build(&r, &choice));
    assert!(text.contains("none found"));
    r.crash = None;
    let d = build(&r, &choice);
    assert!(!d.meta.checked.contains(&"sessions"));
    assert!(preview(&d).contains("Earlier sessions could not be examined"));
}

#[test]
fn last_records_hide_what_other_programs_wrote_about_people() {
    let mut r = raw();
    let past = &mut r.crash.as_mut().unwrap().sessions;
    let crashed = past.iter_mut().find(|s| s.ended.is_crash()).unwrap();
    crashed.tail = vec![(
        crashed.last,
        "sync: alice at atlas-box password=hunter2 to /home/me/x 'Alice Home 5G'".into(),
    )];
    let choice = |anonymous| Choice {
        kind: Kind::Crash,
        areas: vec![],
        lang: Lang::En,
        anonymous,
    };
    let text = preview(&build(&r, &choice(true)));
    assert!(text.contains("sync:"));
    for s in ["alice", "atlas-box", "hunter2", "/home/me", "Alice Home"] {
        assert!(!text.contains(s), "{s}");
    }
    let open = preview(&build(&r, &choice(false)));
    assert!(open.contains("atlas-box") && !open.contains("hunter2"));
}

#[test]
fn changes_of_the_setup_say_who_told_them_and_what_they_prove() {
    let mut r = raw();
    r.notes_lost = true;
    let choice = Choice {
        kind: Kind::Crash,
        areas: vec![],
        lang: Lang::En,
        anonymous: true,
    };
    let d = build(&r, &choice);
    let s = section(&d, "crash").unwrap();
    let all = table(s, "setup-changes");
    let row = |key: &str| all.rows.iter().find(|r| r[9].text() == key).unwrap();
    assert_eq!(
        (row("bios")[5].text(), row("bios")[10].text()),
        ("1.A82".into(), "measured".into())
    );
    assert_eq!(row("agesa")[10].text(), "reported");
    assert!(row("agesa")[8].text().contains("cannot be measured here"));
    assert!(
        !row("agesa")[5].text().contains("alice"),
        "reports of the user are scrubbed too"
    );
    let counters = table(s, "setup-counters");
    let c: Vec<String> = counters.rows[0].iter().map(Cell::text).collect();
    assert_eq!(
        (c[2].as_str(), c[4].as_str(), c[5].as_str()),
        ("88", "86", "+2")
    );
    assert_eq!(table(s, "setup-before-after").rows.len(), 2);
    let lines = |id: &str| {
        let found = s.blocks.iter().find_map(|b| match b {
            Block::Lines { id: i, lines, .. } if *i == id => Some(lines.join(" ")),
            _ => None,
        });
        found.unwrap()
    };
    let verdict = lines("setup-verdict");
    assert!(verdict.contains("Too early to tell"), "{verdict}");
    assert!(lines("crash-limits").contains("you reported could not be read"));
    let agesa = table(s, "setup")
        .rows
        .iter()
        .find(|r| r[0].text() == "AGESA")
        .unwrap();
    assert!(matches!(&agesa[2], Cell::Missing(why) if why.contains("administrator")));
}

#[test]
fn what_the_black_box_kept_is_reported_with_its_gaps() {
    let d = doc(Kind::Crash, Lang::En, true);
    let s = section(&d, "crash").unwrap();
    let all = table(s, "crash-recordings");
    assert_eq!(all.rows.len(), 1);
    assert_eq!(all.rows[0][0].text(), "one");
    assert_eq!(all.rows[0][5].text(), "yes");
    let values = table(s, "crash-recording-values");
    let row = |key: &str| values.rows.iter().find(|r| r[8].text() == key).unwrap();
    assert!(matches!(row("cpu")[3], Cell::Number(..)));
    assert_eq!(row("cpu")[6].text().split(' ').count(), 12);
    // Not measured is never a zero.
    assert!(matches!(&row("gpu0-load")[3], Cell::Missing(why) if why.contains("asleep")));
    assert_eq!(row("gpu0-load")[6].text(), "");
    let sleep = table(s, "crash-recording-sleep");
    assert_eq!(sleep.rows[0][3].text(), "asleep");
    assert_eq!(sleep.rows[0][4].text(), "waking up");
    let lost = table(s, "crash-recording-events");
    assert!(lost.rows[0][2].text().contains("flip_done timed out"));
}

#[test]
fn messages_of_the_black_box_are_scrubbed_like_all_others() {
    let mut r = raw();
    let past = &mut r.crash.as_mut().unwrap().sessions;
    let one = past.iter_mut().find_map(|s| s.recording.as_mut()).unwrap();
    one.extra[0].text = "nfs: atlas-box /home/me/x password=hunter2 alice".into();
    let choice = Choice {
        kind: Kind::Crash,
        areas: vec![],
        lang: Lang::En,
        anonymous: true,
    };
    let text = preview(&build(&r, &choice));
    assert!(text.contains("nfs:"));
    for s in ["alice", "atlas-box", "hunter2", "/home/me"] {
        assert!(!text.contains(s), "{s}");
    }
}

#[test]
fn a_grave_event_that_is_over_is_listed_before_lesser_ones_that_repeat() {
    use crate::fixture::incident;
    use ksd_teshis::incidents::State;
    let mut r = raw();
    let mut card = incident("The card hung", "card", State::Past, NOW - 9000.0);
    card.weight = 2;
    r.incidents = vec![
        incident("A lesser one", "a.service", State::Past, NOW - 50.0),
        incident("One again and again", "b.service", State::Repeating, NOW),
        card,
        incident("One that goes on", "c.service", State::Ongoing, NOW),
    ];
    let choice = Choice {
        kind: Kind::Errors,
        areas: vec![],
        lang: Lang::En,
        anonymous: true,
    };
    let d = build(&r, &choice);
    let lines = |b: &Block| match b {
        Block::Lines {
            id: "list", lines, ..
        } => Some(lines.clone()),
        _ => None,
    };
    let summary = section(&d, "summary").unwrap();
    let list = summary.blocks.iter().find_map(lines).unwrap();
    let at = |s: &str| list.iter().position(|l| l.contains(s)).unwrap();
    let order = [
        at("goes on"),
        at("card hung"),
        at("again and again"),
        at("lesser one"),
    ];
    assert!(order.is_sorted(), "{list:#?}");
}

#[test]
fn an_event_that_diagnosis_and_log_both_tell_of_counts_once() {
    use crate::fixture::incident;
    use ksd_teshis::incidents::State;
    use ksd_teshis::text::Text;
    let mut r = raw();
    let mut told = r.report.as_ref().unwrap().findings[0].clone();
    told.id = "kernel-record";
    told.problem = Text::name("The card hung: 0000:a3:00.0");
    let mut alone = told.clone();
    alone.problem = Text::name("Only the diagnosis knows this");
    r.report.as_mut().unwrap().findings = vec![told, alone];
    r.incidents = vec![incident(
        "The card hung",
        "0000:a3:00.0",
        State::Past,
        NOW - 9000.0,
    )];
    let choice = Choice {
        kind: Kind::Errors,
        areas: vec![],
        lang: Lang::En,
        anonymous: true,
    };
    let d = build(&r, &choice);
    let summary = format!("{:?}", section(&d, "summary").unwrap());
    assert_eq!(summary.matches("The card hung: 0000:a3:00.0").count(), 1);
    assert_eq!(summary.matches("Only the diagnosis knows this").count(), 1);
    // The report itself keeps both, each with its own evidence.
    let errors = format!("{:?}", section(&d, "errors").unwrap());
    assert!(errors.matches("The card hung: 0000:a3:00.0").count() >= 2);
}
