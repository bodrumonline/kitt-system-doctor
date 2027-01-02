//! The cases of `ksd-olcum/src/cases` from their records to what is shown.

use ksd_olcum::crashes::case::read;
use ksd_olcum::faults::{Harm, Host, find_on};
use ksd_olcum::records::Present;

use crate::incidents::{Incident, find};
use crate::text::{Lang, Text};

#[path = "../../ksd-olcum/src/cases/mod.rs"]
mod cases;
use cases::FILES;

const LEVELS: [&str; 3] = ["note", "warning", "serious"];

fn incidents(text: &str) -> Vec<Incident> {
    let log = read(text);
    let faults = find_on(&log, &Host::none());
    find(&log, &faults, &[], &Present::default(), 200_000.0)
}

fn heads(text: &'static str) -> impl Iterator<Item = (&'static str, &'static str)> {
    (text.lines().filter_map(|l| l.strip_prefix("#: "))).map(|l| l.split_once(' ').unwrap())
}

fn harmless(i: &Incident) -> bool {
    !i.faults.is_empty()
        && i.faults
            .iter()
            .all(|f| f.harm.as_ref().is_some_and(Harm::none))
}

fn told(i: &Incident) -> String {
    let level = LEVELS[i.weight as usize];
    format!("{level} {} {} :: {}", i.times, i.subject, i.problem.en)
}

#[test]
fn every_case_finds_what_its_head_says_and_nothing_else() {
    let mut wrong = Vec::new();
    for (name, text) in FILES {
        let found = incidents(text);
        let mut left: Vec<String> = found.iter().map(told).collect();
        for (_, want) in heads(text).filter(|(k, _)| *k == "finds") {
            match left.iter().position(|t| t.starts_with(want)) {
                Some(i) => drop(left.remove(i)),
                None => wrong.push(format!("{name}: missing: {want}")),
            }
        }
        wrong.extend(left.iter().map(|t| format!("{name}: not expected: {t}")));
        let calm: Vec<&str> = (heads(text).filter(|(k, _)| *k == "harmless"))
            .map(|(_, s)| s)
            .collect();
        for i in &found {
            if harmless(i) != calm.contains(&i.subject.as_str()) {
                wrong.push(format!(
                    "{name}: harmless is {}: {}",
                    harmless(i),
                    i.subject
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

#[test]
fn events_records_and_lines_of_the_log_are_counted_apart() {
    let mut seen = 0;
    for (name, text) in FILES {
        let found = incidents(text);
        for (_, want) in heads(text).filter(|(k, _)| *k == "counts") {
            let count = |i: &Incident| {
                let (n, r, l) = (i.times, i.records, i.lines);
                format!("{n} {r} {l} {}", i.subject)
            };
            let all: Vec<String> = found.iter().map(count).collect();
            assert!(all.iter().any(|c| c == want), "{name}: {want}: {all:?}");
            seen += 1;
        }
    }
    assert!(seen >= 2, "no case counts");
    let shown = |name: &str, l| {
        let (_, text) = FILES.iter().find(|(n, _)| *n == name).unwrap();
        let parts = incidents(text)[0].parts(l);
        parts
            .into_iter()
            .find(|(k, _)| ["Tekrar", "Times"].contains(k))
            .unwrap()
            .1
            .remove(0)
    };
    let burst = "recorded/one_fault_in_many_equal_lines";
    assert_eq!(shown(burst, Lang::Tr), "1 kez, 14 kayıt");
    assert_eq!(shown(burst, Lang::En), "1 time, 14 records");
    let twice = "synthetic/records_kept_twice";
    assert_eq!(
        shown(twice, Lang::Tr),
        "2 kez, 4 kayıt; günlükte 7 satır, 3 kopya sayılmadı"
    );
    assert_eq!(
        shown(twice, Lang::En),
        "2 times, 4 records; 7 lines in the log, 3 copies not counted"
    );
}

/// The degrees of certainty of one incident by their names in the cases.
fn degrees(i: &Incident) -> [(&'static str, &[Text]); 4] {
    [
        ("proven", &i.proven),
        ("likely", &i.likely),
        ("unverified", &i.causes),
        ("unknown", &i.open),
    ]
}

#[test]
fn every_statement_stands_under_its_own_degree_of_certainty() {
    let mut wrong = Vec::new();
    for (name, text) in FILES {
        let found = incidents(text);
        for (key, rest) in heads(text) {
            let Some((subject, words)) = rest.split_once(" :: ") else {
                continue;
            };
            if key == "finds" {
                continue;
            }
            let own: Vec<&Incident> = found.iter().filter(|i| i.subject == subject).collect();
            let has = |all: &[Text]| all.iter().any(|t| t.en.contains(words));
            let ok = match key {
                "chain" => own.iter().any(|i| has(&i.chain)),
                "cards" => own.iter().any(|i| has(&i.cards)),
                "not" => {
                    let parts = |i: &Incident| i.parts(Lang::En);
                    let all = own.iter().flat_map(|i| parts(i)).flat_map(|(_, l)| l);
                    !all.into_iter().any(|l| l.contains(words))
                }
                _ => {
                    let at = |i: &Incident| -> Vec<&str> {
                        let all = degrees(i).into_iter().filter(|(_, all)| has(all));
                        all.map(|(k, _)| k).collect()
                    };
                    own.iter().any(|i| at(i) == [key])
                        && own.iter().all(|i| at(i).iter().all(|k| *k == key))
                }
            };
            if own.is_empty() || !ok {
                wrong.push(format!("{name}: {key} {rest}"));
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

#[test]
fn recorded_and_synthetic_cases_cannot_be_mistaken_for_each_other() {
    for (name, text) in FILES {
        let real = name.starts_with("recorded/");
        assert!(real || name.starts_with("synthetic/"), "{name}");
        let said = if real { "yes" } else { "no" };
        assert!(heads(text).any(|h| h == ("real-hardware", said)), "{name}");
        assert!(heads(text).any(|(k, _)| k == "source"), "{name}");
    }
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../ksd-olcum/src/cases");
    for kind in ["recorded", "synthetic"] {
        for f in std::fs::read_dir(format!("{folder}/{kind}")).unwrap() {
            let file = f.unwrap().file_name().into_string().unwrap();
            let name = format!("{kind}/{}", file.trim_end_matches(".txt"));
            assert!(FILES.iter().any(|(n, _)| *n == name), "{name} is not read");
        }
    }
}

/// What in a line could be private.
fn private(l: &str) -> Option<&'static str> {
    const PATHS: [&str; 9] = [
        "/home", "/root", "/usr", "/opt", "/var", "/tmp", "/run", "/media", "/mnt",
    ];
    let has = |w: &str| l.contains(w);
    if has("~/") || PATHS.iter().any(|p| has(p)) {
        return Some("path");
    }
    if has("SerialNumber: ") || has("serial number") {
        return Some("serial number");
    }
    if has("-----") || has("://") {
        return Some("address");
    }
    let after = |w: &'static str| {
        l.split(w)
            .skip(1)
            .map(|r| r.split([' ', '}']).next().unwrap())
    };
    if after("for user ").any(|u| u != "demo") || after("uid=").any(|u| !["0", "1000"].contains(&u))
    {
        return Some("user");
    }
    let ours = |n: &str| n.parse().is_ok_and(|n| (41_000..42_000).contains(&n));
    if after("pid=").any(|n| !ours(n.trim_end_matches(','))) {
        return Some("process");
    }
    for w in l.split(|c: char| c.is_whitespace() || "{}()[],'\"=".contains(c)) {
        let w = w.trim_matches([':', '.', ',']);
        // A service may have an instance, `name@instance.service`.
        if w.contains('@') && !w.ends_with(".service") {
            return Some("address");
        }
        let parts: Vec<&str> = w.split(':').collect();
        let hex = |p: &str, n: usize| p.len() == n && p.bytes().all(|b| b.is_ascii_hexdigit());
        if parts.len() == 6 && parts.iter().all(|p| hex(p, 2)) {
            return Some("address of a card");
        }
        if parts.len() == 3 && hex(parts[0], 4) && hex(parts[1], 2) && !parts[1].starts_with('a') {
            return Some("place of a device");
        }
        let dots: Vec<&str> = w.split('.').collect();
        if dots.len() == 4 && dots.iter().all(|n| n.parse::<u8>().is_ok()) {
            return Some("address of the network");
        }
        let groups: Vec<&str> = w.split('-').collect();
        if groups.len() == 5
            && [8, 4, 4, 4, 12]
                .iter()
                .zip(&groups)
                .all(|(n, g)| hex(g, *n))
        {
            return Some("identifier");
        }
        if w.len() >= 20 && hex(w, w.len()) {
            return Some("identifier");
        }
    }
    // The number of a process or thread of the kernel's own words.
    let bracket = l.split_once("traps: ").and_then(|(_, r)| r.split_once('['));
    let number = bracket.and_then(|(_, r)| r.split_once(']'));
    number.filter(|(n, _)| !ours(n)).map(|_| "process")
}

#[test]
fn no_case_holds_private_data() {
    for (name, text) in FILES {
        for l in text.lines() {
            assert_eq!(private(l), None, "{name}: {l}");
        }
        for r in read(text).records {
            assert!(r.at < 100_000.0, "{name}: time {}", r.at);
        }
    }
    // The check itself finds what it is meant to find. Two of them are put
    // together here, because the scan before a release looks for them too.
    for l in [
        concat!("one 6 1 x: opened /home", "/demo/a"),
        "one 6 1 kernel: usb 1-1: SerialNumber: 0001",
        "one 6 1 gdm{pid=41001 uid=0}: session closed for user alice",
        "one 6 1 demo{pid=3206 uid=1000}: x",
        "one 6 1 demo{pid=41001 uid=1001}: x",
        "one 6 1 kernel: traps: demo[3206] trap int3 ip:1 sp:2 error:0",
        "one 6 1 kernel: nvme nvme0: pci function 0000:04:00.0",
        concat!("one 6 1 x: mail alice", "@example.org"),
        "one 6 1 x: 02:00:00:00:00:01",
        "one 6 1 x: 192.0.2.7",
        "one 6 1 x: 0f8fad5b-d9cb-469f-a165-70867728950e",
        "one 6 1 x: 0123456789abcdef0123456789abcdef",
    ] {
        assert!(private(l).is_some(), "{l}");
    }
}
