use super::*;
use crate::schema::EXAMPLE;

fn faults(text: &str) -> Vec<(String, Fault)> {
    from_bytes(text.as_bytes()).unwrap_err().0
}

fn only(text: &str) -> Fault {
    let all = faults(text);
    assert_eq!(all.len(), 1, "{all:?}");
    all[0].1.clone()
}

#[test]
fn an_answer_with_words_around_the_plan_can_be_pasted() {
    let plan = from_bytes(EXAMPLE.as_bytes()).unwrap();
    for text in [
        format!("Here is the plan:\n\n```json\n{EXAMPLE}```\nGood luck!"),
        format!("\u{feff}{EXAMPLE}"),
        format!("Run `ls` first.\n```\nls\n```\n```ksdrepair\n{EXAMPLE}\n```"),
    ] {
        assert_eq!(from_bytes(text.as_bytes()).unwrap().steps, plan.steps);
    }
    let two = format!("```\n{EXAMPLE}```\n```\n{EXAMPLE}```");
    for bad in [&two, "", "hello", "```\nrm -rf /\n```", "[]"] {
        assert_eq!(only(bad), Fault::NoObject, "{bad}");
    }
}

#[test]
fn what_is_not_a_whole_plan_is_no_plan() {
    let half = &EXAMPLE[..EXAMPLE.len() / 2];
    assert!(matches!(only(half), Fault::NotJson(n) if n > 20));
    let twice = EXAMPLE.replacen("\"format\"", "\"title\": \"x\", \"format\"", 1);
    assert!(matches!(only(&twice), Fault::NotJson(_)));
    assert_eq!(only("{}"), Fault::Format);
    let report = EXAMPLE.replace(REPAIR, crate::REPORT);
    assert_eq!(only(&report), Fault::Format);
    let newer = EXAMPLE.replace("\"format_version\": 1", "\"format_version\": 2");
    assert_eq!(only(&newer), Fault::Version);
    let invalid = from_bytes(b"{\"format\": \"\xff\"}").unwrap_err();
    assert_eq!(invalid.0[0].1, Fault::NoObject);
}

#[test]
fn a_huge_file_is_not_read() {
    let big = EXAMPLE.replace("\n", &" ".repeat(LARGEST / 40));
    assert_eq!(only(&big), Fault::TooLarge);
    let deep = format!("{{\"format\": {}", "[".repeat(200_000));
    assert!(matches!(only(&deep), Fault::NotJson(_)));
}

#[test]
fn every_fault_is_named_with_its_place() {
    let bad = EXAMPLE
        .replace("\"service.inspect\"", "\"shell.run\"")
        .replace("\"cpu_percent\": 100", "\"cpu_percent\": 1")
        .replace("\"author\"", "\"run_as\"");
    let all = faults(&bad);
    let has = |at: &str, f: Fault| assert!(all.contains(&(at.into(), f)), "{all:?}");
    has("", Fault::UnknownKey("run_as".into()));
    has("steps[0].action", Fault::UnknownAction("shell.run".into()));
    has("steps[2].parameters.cpu_percent", Fault::Range(5, 10_000));
    assert_eq!(all.len(), 3);
    let lines = Faults(all).lines(true);
    assert!(lines.contains(&"steps[0].action: desteklenmeyen işlem türü: \"shell.run\"".into()));
}

#[test]
fn commands_have_no_way_in() {
    for (from, to) in [
        ("\"risk\": \"none\"", "\"command\": \"rm -rf /\""),
        ("\"risk\": \"none\"", "\"script\": \"#!/bin/sh\""),
        (
            "\"action\": \"service.inspect\"",
            "\"action\": \"service.inspect; reboot\"",
        ),
        ("\"level\": \"low\"", "\"level\": \"low\", \"exec\": \"x\""),
        ("\"level\": \"low\"", "\"level\": \"$(reboot)\""),
        (
            "\"service-0123456789abcdef\"",
            "\"service-0123456789abcdef --now\"",
        ),
        ("\"service-0123456789abcdef\"", "\"../../etc/passwd\""),
        ("\"id\": \"look\"", "\"id\": \"$(id)\""),
    ] {
        assert!(EXAMPLE.contains(from));
        assert!(!faults(&EXAMPLE.replace(from, to)).is_empty(), "{to}");
    }
    // A name is only ever compared, so it may hold anything one can see.
    let odd = EXAMPLE.replace("demo-indexer.service", "x; reboot");
    assert!(from_bytes(odd.as_bytes()).is_ok());
}

#[test]
fn hidden_letters_are_refused() {
    for c in [
        "\\u202e",
        "\\u200b",
        "\\u0007",
        "\\u2066",
        "\\udb40\\udc41",
        "\\n",
    ] {
        let bad = EXAMPLE.replace("\"Keep the file", &format!("\"Keep{c} the file"));
        assert_eq!(only(&bad), Fault::Characters, "{c}");
    }
    let lines = EXAMPLE.replace("Let other", "Let\\nother");
    assert!(from_bytes(lines.as_bytes()).is_ok());
    // Nor do they reach the message about them.
    let bad = EXAMPLE.replace("\"author\"", "\"a\\u202eb\"");
    let text = Faults(faults(&bad)).lines(false).join("");
    assert!(text.contains("\"ab…\"") && !text.contains('\u{202e}'));
}

fn with_steps(steps: &str) -> String {
    let at = EXAMPLE.find("\"steps\"").unwrap();
    format!("{}\"steps\": [{steps}]}}", &EXAMPLE[..at])
}

fn step(id: &str, action: &str, target: &str, more: &str) -> String {
    let target = if target.is_empty() {
        String::new()
    } else {
        format!("\"target\": \"service-{target:0>16}\", \"target_name\": \"x\",")
    };
    format!(
        "{{\"id\": \"{id}\", \"action\": \"{action}\", {target} {more} \
         \"purpose\": \"p\", \"expected_benefit\": \"b\"}}"
    )
}

#[test]
fn an_action_comes_once_per_target() {
    let try_two = |a: &str, b: &str, other: &str| {
        let text = with_steps(&[step("1", a, "1", ""), step("2", b, other, "")].join(","));
        from_bytes(text.as_bytes()).map(|p| p.steps.len())
    };
    for (a, b) in [
        ("service.stop", "service.stop"),
        ("service.stop", "service.start"),
        ("service.restart", "service.stop"),
        ("startup.enable", "startup.disable"),
    ] {
        assert_eq!(try_two(a, b, "1").unwrap_err().0[0].1, Fault::Repeated);
        assert_eq!(try_two(a, b, "2"), Ok(2));
    }
    assert_eq!(try_two("service.inspect", "service.inspect", "1"), Ok(2));
    assert_eq!(try_two("service.stop", "startup.disable", "1"), Ok(2));
}

#[test]
fn steps_only_depend_on_earlier_ones() {
    let after = |a: &str, b: &str| {
        let one = step("1", "service.stop", "1", a);
        let two = step("2", "service.stop", "2", b);
        from_bytes(with_steps(&format!("{one},{two}")).as_bytes())
    };
    let good = after("", "\"depends_on\": [\"1\", \"1\"],").unwrap();
    assert_eq!(good.steps[1].after, [0]);
    for (a, b) in [
        ("\"depends_on\": [\"2\"],", ""),
        ("", "\"depends_on\": [\"2\"],"),
        ("", "\"depends_on\": [\"9\"],"),
        ("", "\"depends_on\": [1],"),
    ] {
        assert_eq!(after(a, b).unwrap_err().0[0].1, Fault::UnknownStep);
    }
    let same = [
        step("1", "system.compare", "", ""),
        step("1", "system.compare", "", ""),
    ];
    assert_eq!(only(&with_steps(&same.join(","))), Fault::SameId);
}

#[test]
fn there_is_a_limit_to_the_steps() {
    let many = |n: usize| {
        let all: Vec<_> = (0..n)
            .map(|i| step(&i.to_string(), "system.compare", "", ""))
            .collect();
        with_steps(&all.join(","))
    };
    assert!(from_bytes(many(MOST_STEPS).as_bytes()).is_ok());
    assert_eq!(only(&many(MOST_STEPS + 1)), Fault::TooMany(MOST_STEPS));
    assert_eq!(only(&with_steps("")), Fault::Missing);
}

#[test]
fn an_action_goes_with_its_kind_of_target() {
    let stop = |t: &str| {
        only(&with_steps(
            &step("1", "service.stop", "1", "").replace("service-", t),
        ))
    };
    assert_eq!(stop("process-"), Fault::WrongKind);
    assert_eq!(stop("wifi-"), Fault::WrongKind);
    assert_eq!(stop("disk-"), Fault::BadTarget);
    assert_eq!(
        only(&with_steps(&step("1", "service.stop", "", ""))),
        Fault::NeedsTarget
    );
    assert_eq!(
        only(&with_steps(&step("1", "system.compare", "1", ""))),
        Fault::NoTarget
    );
}

#[test]
fn a_plan_is_known_again() {
    let a = from_bytes(EXAMPLE.as_bytes()).unwrap();
    let b = from_bytes(EXAMPLE.replace("one core", "1 core").as_bytes()).unwrap();
    let c = from_bytes(format!("```\n{EXAMPLE}```").as_bytes()).unwrap();
    assert_ne!(a.sum, b.sum);
    assert_eq!(a.sum, c.sum);
}

#[test]
fn names_are_compared_around_what_was_hidden() {
    for (said, real, same) in [
        ("demo.service", "demo.service", true),
        ("demo.service", "other.service", false),
        ("backup-[user-1].service", "backup-demo.service", true),
        ("backup-[user-1].service", "restore-demo.service", false),
        ("backup-[user-1].service", "backup-demo.timer", false),
        ("[host-1]-[user-2].x", "a-b.x", true),
        ("[host-1]-[user-2].x", "ab.x", false),
        ("[secret]", "anything", true),
        ("a[0]", "a[0]", true),
        ("", "x", false),
    ] {
        assert_eq!(same_name(said, real), same, "{said} {real}");
    }
}
