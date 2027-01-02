//! What the pages and the diagnosis make of faults of the graphics, checked
//! against the cases of `ksd-olcum/src/faults/cases`.

use ksd_olcum::crashes::Process;
use ksd_olcum::faults::{self, Class, Host, find_on, from_case};
use ksd_olcum::records::{Log, Note, Present, Record};

use super::*;
use crate::incidents::{self, Area, Incident, State};

#[path = "../../ksd-olcum/src/faults/cases/mod.rs"]
#[allow(dead_code)]
mod cases;

use cases::{Bond, Case, RECORDED, all, case};

fn shown(log: &Log, now: f64) -> Vec<Incident> {
    let faults = find_on(log, &Host::none());
    incidents::find(log, &faults, &[], &Present::default(), now)
}

/// Long after the last record, and seen from there.
fn later(log: &Log) -> Vec<Incident> {
    shown(log, end(log) + 40_000.0)
}

fn end(log: &Log) -> f64 {
    log.records.last().unwrap().at
}

fn hang(i: &&Incident) -> bool {
    i.faults.first().is_some_and(|f| f.class == Class::GpuRing)
}

/// Program and number of its crashes.
fn crashes(all: &[Incident]) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = (all.iter())
        .filter(|i| i.area == Area::Program)
        .map(|i| (i.subject.clone(), i.times))
        .collect();
    out.sort();
    out
}

/// The case as the diagnosis gets it, with a system that went on writing.
fn evidence(c: &Case, symptom: Symptom) -> Evidence {
    let mut e = healthy();
    let (first, last) = (c.log.records[0].at, end(&c.log));
    let lines = c.log.records.iter().filter(|r| r.kernel);
    let lines = lines.map(|r| format!("{} pc kernel: {}\n", r.at, r.text));
    e.events = Ok(journal::parse(&lines.collect::<String>()));
    e.faults = Ok(find_on(&c.log, &Host::none()));
    e.symptom = symptom;
    e.at = last + 60.0;
    e.period = ((last - 120.0).max(first), last + 30.0);
    e.activity = Ok(Activity {
        records: 213,
        programs: 20,
        longest_gap: 4.0,
    });
    e
}

// ---- What the program already does and must go on doing ----

#[test]
fn crashes_are_counted_without_regard_to_the_graphics() {
    let c = case(RECORDED);
    let want = [
        ("blender", 2),
        ("chrome", 2),
        ("gnome-shell", 1),
        ("timeout", 2),
    ];
    let want = want.map(|(p, n)| (p.to_string(), n));
    assert_eq!(crashes(&later(&c.log)), want);
    let mut without = c.log.clone();
    without.records.retain(|r| !r.text.contains("amdgpu"));
    assert_eq!(crashes(&later(&without)), want);
}

#[test]
fn a_crash_hours_before_is_not_named_with_the_hang() {
    let all = later(&case(RECORDED).log);
    let g = all.iter().find(hang).unwrap();
    let shell = |t: &Text| t.en.contains("gnome-shell");
    assert!(!g.together.iter().any(shell), "{:?}", g.together);
    let s = all.iter().find(|i| i.subject == "gnome-shell").unwrap();
    assert!(s.together.is_empty(), "{:?}", s.together);
}

#[test]
fn a_hang_long_ago_is_past() {
    for c in all() {
        for i in later(&c.log).iter().filter(|i| i.area == Area::Gpu) {
            assert_ne!(i.state, State::Ongoing, "{}", c.name);
        }
    }
}

#[test]
fn a_hang_accuses_neither_a_part_nor_a_program() {
    for c in all() {
        let r = diagnose(&evidence(&c, Symptom::General));
        for f in r.findings.iter().filter(|f| of_kernel(f)) {
            assert_eq!(f.responsible, None, "{}", c.name);
            assert_ne!(f.certainty, Certainty::Proven, "{}", c.name);
            assert!(says(&f.open, "hangi parçanın bozuk"), "{}", c.name);
        }
        assert!(!r.findings.iter().any(|f| f.id == "unclean-end"));
    }
}

// ---- One model behind every page ----

/// How a fault of the graphics reads on the page of errors.
fn page(c: &Case, l: Lang) -> Vec<String> {
    let all = later(&c.log);
    let own = all.iter().filter(|i| i.area == Area::Gpu);
    own.map(|i| format!("{}\n{:?}", i.problem.get(l), i.parts(l)))
        .collect()
}

#[test]
fn a_hang_is_told_once_with_everything_that_belongs_to_it() {
    let c = case(RECORDED);
    let tr = page(&c, Lang::Tr);
    assert_eq!(tr.len(), 1, "{tr:#?}");
    for want in [
        "1 olay, 5 zaman aşımı",
        "Motor reseti: 3 başarılı, 2 başarısız · Tam reset: 2 başarılı",
        "Motor reseti başarısız oldu, tam reset kartı kurtardı",
        "Etkilenen program",
        "blender, chrome",
    ] {
        assert!(tr[0].contains(want), "{want}: {}", tr[0]);
    }
    let r = diagnose(&evidence(&c, Symptom::General));
    let found: Vec<&Finding> = (r.findings.iter()).filter(|f| of_kernel(f)).collect();
    assert_eq!(found.len(), 1);
    for want in [
        "1 event, 5 timeouts",
        "Engine resets: 3 worked, 2 failed · Full resets: 2 worked",
        "The engine reset failed, the full reset recovered the card",
        "Affected program: blender, chrome",
    ] {
        let said = found[0].evidence.iter().any(|t| t.en.contains(want));
        assert!(said, "{want}: {:#?}", found[0].evidence);
    }
}

#[test]
fn a_hang_reads_the_same_whoever_made_the_card() {
    for c in all() {
        if c.gpus.iter().all(|g| g.events == 0) {
            continue;
        }
        for (l, title) in [
            (Lang::Tr, "Ekran kartı yanıt vermedi"),
            (Lang::En, "The graphics card did not answer"),
        ] {
            let page = page(&c, l);
            assert_eq!(page.len(), c.gpus.len(), "{}: {page:#?}", c.name);
            assert!(page.iter().all(|p| p.starts_with(title)), "{page:#?}");
        }
    }
}

#[test]
fn no_hang_is_ever_a_proven_stop_of_the_system() {
    for c in all() {
        // `evidence` leaves out the record that a start ended in order.
        let first = &c.log.records[0].boot;
        if c.log.records.iter().any(|r| r.boot != *first) {
            continue;
        }
        let within = |s| {
            let mut e = evidence(&c, s);
            e.period.0 = c.log.records[0].at;
            diagnose(&e)
        };
        let r = within(Symptom::Freeze);
        let f = find(&r, "freeze");
        assert_ne!(f.certainty, Certainty::Proven, "{}", c.name);
        let hung = f.problem.en.contains("graphics card did not answer");
        assert_eq!(hung, c.gpus.iter().any(|g| g.events > 0), "{}", c.name);
        // A picture that stands still is no fault of the mouse.
        let r = within(Symptom::MouseLost);
        let mouse = find(&r, "mouse");
        let said = mouse.problem.en.contains("graphics card did not answer");
        assert_eq!(said, hung, "{}", c.name);
    }
}

#[test]
fn a_lockup_the_kernel_recorded_stays_a_stop_of_the_system() {
    let mut c = case(RECORDED);
    c.log.records.last_mut().unwrap().text =
        "watchdog: BUG: soft lockup - CPU#3 stuck for 26s! [demo:41001]".into();
    let r = diagnose(&evidence(&c, Symptom::Freeze));
    let f = find(&r, "freeze");
    assert!(f.problem.en.contains("really stopped"), "{}", f.problem.en);
    assert_eq!(f.certainty, Certainty::Proven);
}

#[test]
fn a_grave_event_that_was_recovered_stays_in_sight() {
    let all = later(&case("synthetic/amd_newer_wording").log);
    assert_eq!((all[0].weight, all[0].state), (1, State::Past));
    assert!(all[0].grave());
}

#[test]
fn a_serious_hang_stands_before_services_that_failed() {
    let mut c = case(RECORDED);
    let failed = |at: f64| Record {
        at,
        up: at - 1000.0,
        boot: "one".into(),
        priority: 4,
        program: "systemd".into(),
        unit: Some("demo.service".into()),
        note: Some(Note::Failed("exit-code".into())),
        text: "demo.service: Failed with result 'exit-code'.".into(),
        ..Record::default()
    };
    c.log.records.extend([failed(20_000.0), failed(30_000.0)]);
    c.log.records.sort_by(|a, b| a.at.total_cmp(&b.at));
    let all = later(&c.log);
    let place = |what: &dyn Fn(&Incident) -> bool| all.iter().position(what).unwrap();
    let (gpu, service) = (
        place(&|i| hang(&i)),
        place(&|i| i.subject == "demo.service"),
    );
    assert!(gpu < service, "hang at {gpu}, service at {service}");
}

#[test]
fn both_pages_name_the_same_programs() {
    let c = case(RECORDED);
    let all = later(&c.log);
    let g = all.iter().find(hang).unwrap();
    let page = format!("{:?}", g.parts(Lang::En));
    let r = diagnose(&evidence(&c, Symptom::General));
    let found = r.to_text(Lang::En);
    for name in ["blender", "chrome"] {
        assert!(page.contains(name), "the page of errors: {name}");
        assert!(found.contains(name), "the diagnosis does not name {name}");
    }
}

#[test]
fn a_hang_that_was_recovered_is_no_stop_of_the_system() {
    let r = diagnose(&evidence(&case(RECORDED), Symptom::Freeze));
    let f = find(&r, "freeze");
    let stopped = f.problem.en.contains("really stopped");
    assert!(!stopped, "{} ({:?})", f.problem.en, f.certainty);
}

#[test]
fn hangs_within_a_minute_go_on_until_they_stop() {
    let log = case(RECORDED).log;
    let state = |after: f64| {
        let all = shown(&log, end(&log) + after);
        all.iter().find(hang).unwrap().state
    };
    assert_eq!(state(400.0), State::Past);
    assert_eq!(state(10.0), State::Ongoing);
}

/// How the program ties crashes to hangs: start of the computer, process and
/// bond. A crash without a bond stands apart.
fn tied(log: &Log) -> Option<Vec<(String, u32, Bond)>> {
    let links = find_on(log, &Host::none()).links;
    let crashes = log
        .records
        .iter()
        .filter_map(|r| Some((r, r.process.as_ref()?.pid)));
    let bond = |(r, pid): (&Record, u32)| {
        let own = links
            .iter()
            .find(|k| (&k.boot, k.pid, k.up) == (&r.boot, pid, r.up));
        let bond = own.map_or(Bond::Apart, |k| match k.bond {
            faults::Bond::Confirmed => Bond::Confirmed,
            faults::Bond::Likely => Bond::Likely,
            faults::Bond::Near => Bond::Near,
        });
        (r.boot.clone(), pid, bond)
    };
    Some(crashes.map(bond).collect())
}

#[test]
fn only_a_proven_process_is_tied_to_a_hang() {
    for c in all().iter().filter(|c| !c.crashes.is_empty()) {
        let Some(mut got) = tied(&c.log) else {
            panic!("{}: no links between crashes and hangs", c.name);
        };
        let mut want = c.links.clone();
        got.sort_by_key(|l| (l.0.clone(), l.1));
        want.sort_by_key(|l| (l.0.clone(), l.1));
        assert_eq!(got, want, "{}", c.name);
    }
}

// ---- What goes on, what is over and what was not recovered ----

const CARD: &str = "amdgpu 0000:a3:00.0";
const HANG: &str = "ring gfx_0.0.0 timeout, signaled seq=1, emitted seq=2";
const WORKED: &str = "GPU reset(1) succeeded!";
const FAILED: &str = "GPU reset(1) failed";

fn told(lines: &[(&str, f64, &str)]) -> Log {
    let mut text = String::from("one 5 1000 kernel: Linux version 7\n");
    for (boot, at, m) in lines {
        let kernel = if m.starts_with("Linux") { "" } else { CARD };
        let between = if kernel.is_empty() { "" } else { ": " };
        text += &format!("{boot} 3 {at} kernel: {kernel}{between}{m}\n");
    }
    from_case(&text)
}

fn graphics(log: &Log, now: f64) -> Incident {
    let all = shown(log, now);
    all.into_iter().find(|i| i.area == Area::Gpu).unwrap()
}

#[test]
fn a_recovered_hang_never_goes_on_by_itself() {
    let one = told(&[("one", 2000.0, HANG), ("one", 2001.0, WORKED)]);
    for after in [0.5, 10.0, 59.0, 400.0] {
        let i = graphics(&one, 2001.0 + after);
        assert_eq!((i.state, i.unrecovered), (State::Past, false), "{after}");
    }
    // Several, minutes apart and each recovered: they repeat, but none goes on.
    let slow: Vec<(&str, f64, &str)> = (0..4)
        .flat_map(|k| {
            let at = 2000.0 + f64::from(k) * 200.0;
            [("one", at, HANG), ("one", at + 1.0, WORKED)]
        })
        .collect();
    assert_eq!(graphics(&told(&slow), 2610.0).state, State::Repeating);
    // The same without a word of recovery does go on.
    let open: Vec<_> = slow.into_iter().filter(|l| l.2 == HANG).collect();
    assert_eq!(graphics(&told(&open), 2610.0).state, State::Ongoing);
}

#[test]
fn a_run_of_hangs_ends_a_minute_after_the_last_one() {
    let log = told(&[2000.0, 2010.0, 2020.0].map(|at| ("one", at, HANG)));
    assert_eq!(graphics(&log, 2079.9).state, State::Ongoing);
    assert_eq!(graphics(&log, 2080.0).state, State::Past);
    let two = told(&[2000.0, 2010.0].map(|at| ("one", at, HANG)));
    assert_eq!(graphics(&two, 2011.0).state, State::Past);
}

#[test]
fn one_failed_recovery_is_enough_to_be_seen() {
    let lines = [("one", 2000.0, HANG), ("one", 2001.0, FAILED)];
    // Hours later, and with services that failed again and again beside it.
    let mut log = told(&lines);
    for at in [2100.0, 5000.0, 9000.0] {
        log.records.push(Record {
            at,
            up: at - 1000.0,
            boot: "one".into(),
            priority: 4,
            program: "systemd".into(),
            unit: Some("sync.service".into()),
            note: Some(Note::Failed("exit-code".into())),
            ..Record::default()
        });
    }
    let all = shown(&log, 30_000.0);
    assert_eq!((all[0].area, all[0].times), (Area::Gpu, 1));
    // Not measured now, so it is not said to go on.
    assert_eq!((all[0].state, all[0].unrecovered), (State::Past, true));
    assert!(all[0].basis.en.contains("not measured"));

    // A later success, or another start of the computer, ends it.
    let healed = told(&[
        lines[0],
        lines[1],
        ("one", 2050.0, HANG),
        ("one", 2051.0, WORKED),
    ]);
    assert!(!graphics(&healed, 30_000.0).unrecovered);
    let next = told(&[lines[0], lines[1], ("two", 2100.0, "Linux version 7")]);
    let i = graphics(&next, 2101.0);
    assert!(!i.unrecovered && i.grave());
}

#[test]
fn a_run_of_an_earlier_start_does_not_go_on() {
    let mut lines = [2000.0, 2010.0, 2020.0]
        .map(|at| ("one", at, HANG))
        .to_vec();
    lines.push(("two", 2040.0, "Linux version 7"));
    assert_ne!(graphics(&told(&lines), 2041.0).state, State::Ongoing);
}

// ---- The chain of an event ----

fn chain(c: &Case, l: Lang) -> Vec<String> {
    let all = later(&c.log);
    let i = all.iter().find(|i| !i.faults.is_empty()).unwrap();
    i.chain.iter().map(|t| t.get(l).to_string()).collect()
}

#[test]
fn the_chain_tells_every_step_and_what_ties_it() {
    let c = case(RECORDED);
    let tr = chain(&c, Lang::Tr);
    // The day, five hangs, six crashes near them and the remark; the desktop
    // that crashed hours before is not in it.
    assert_eq!(tr.len(), 13, "{tr:#?}");
    let has = |want: &str| tr.iter().filter(|s| s.contains(want)).count();
    assert_eq!(has("Zaman aşımı"), 5);
    assert_eq!(has("motor reseti başarısız → tam reset başarılı"), 2);
    assert_eq!(has("Muhtemel: aynı süreç numarası"), 3);
    assert_eq!(has("Doğrulanamadı: yalnızca zamanca yakın"), 3);
    assert_eq!(has("Kesinleşmiş: aynı süreç"), 0);
    assert_eq!(has("gnome-shell"), 0);
    let en = chain(&c, Lang::En);
    assert_eq!(en.len(), tr.len());
    assert!(en[1].contains("Timeout (blender) → engine reset failed → full reset worked"));
}

#[test]
fn no_word_of_the_chain_makes_the_graphics_the_cause() {
    for c in all().iter().filter(|c| !c.crashes.is_empty()) {
        for l in [Lang::Tr, Lang::En] {
            for line in chain(c, l) {
                let low = line.to_lowercase();
                let blamed = [
                    "yüzünden",
                    "nedeniyle",
                    "yol açtı",
                    "because of",
                    "caused by",
                    "led to",
                ];
                assert!(!blamed.iter().any(|w| low.contains(w)), "{line}");
            }
            let last = chain(c, l).pop().unwrap();
            assert!(
                last.contains("kanıtlamaz") || last.contains("does not prove"),
                "{last}"
            );
        }
        // A crash beside a hang never becomes the one responsible for it.
        let r = diagnose(&evidence(c, Symptom::General));
        let own = r.findings.iter().filter(|f| of_kernel(f));
        assert!(
            own.map(|f| &f.responsible).all(Option::is_none),
            "{}",
            c.name
        );
    }
}

#[test]
fn a_program_tells_how_it_is_tied_to_the_graphics() {
    let c = case("synthetic/amd_process_identity");
    let all = later(&c.log);
    let demo = all
        .iter()
        .find(|i| i.area == Area::Program && i.subject == "demo");
    let ties: Vec<&str> = demo.unwrap().chain.iter().map(|t| t.en.as_ref()).collect();
    assert!(
        ties.iter()
            .any(|t| t.contains("Likely: the same process number"))
    );
    assert!(ties.last().unwrap().contains("does not prove"));
}

#[test]
fn an_engine_that_did_not_hang_is_no_certain_answer() {
    let i = graphics(
        &told(&[
            ("one", 2000.0, HANG),
            ("one", 2001.0, "Ring sdma0 reset succeeded"),
        ]),
        9000.0,
    );
    assert!(
        i.chain[1]
            .en
            .contains("Likely: the same card, but another engine")
    );
}

#[test]
fn a_crash_tells_what_became_of_its_report() {
    use ksd_olcum::crashes::Report;
    let mut log = case(RECORDED).log;
    let mut own = (log.records.iter_mut()).filter(|r| r.program == "blender");
    let mut set = |r| own.next().unwrap().process.as_mut().unwrap().report = r;
    set(Report::Refused);
    set(Report::Skipped);
    let all = later(&log);
    let i = all.iter().find(|i| i.subject == "blender").unwrap();
    assert_eq!((i.times, i.open.len()), (2, 3));
    assert!(i.open[0].en.contains("an earlier one") && i.open[1].en.contains("no package"));
    assert!(i.open[2].en.contains("No record tells where"));
}

#[test]
fn a_device_that_recovered_later_is_not_told_as_lost() {
    let pcie = |lines: &[(f64, &str)]| {
        let mut text = String::from("one 5 1000 kernel: Linux version 7\n");
        for (at, m) in lines {
            text += &format!("one 3 {at} kernel: pcieport 0000:a9:00.0: AER: {m}\n");
        }
        let all = shown(&from_case(&text), 9000.0);
        all.into_iter().find(|i| !i.faults.is_empty()).unwrap()
    };
    let failed = (2000.0, "device recovery failed");
    assert!(pcie(&[failed]).unrecovered);
    // At once or much later; the failure itself stays visible.
    for later in [2010.0, 5000.0] {
        let i = pcie(&[failed, (later, "device recovery successful")]);
        assert!(!i.unrecovered && i.grave(), "{later}");
    }
    assert!(pcie(&[failed, (5000.0, "Correctable error message received")]).unrecovered);
}

#[test]
fn missing_crashes_are_told_beside_a_hang_and_only_there() {
    use ksd_olcum::crashes::Gap;
    let said = |c: &Case, gaps: Vec<Gap>| {
        let mut e = evidence(c, Symptom::General);
        e.faults.as_mut().unwrap().gaps = gaps;
        let all = diagnose(&e).unmeasured;
        all.iter().filter(|t| t.en.contains("Apport")).count()
    };
    let hang = case(RECORDED);
    assert_eq!(said(&hang, vec![]), 0);
    assert_eq!(said(&hang, vec![Gap::LogClosed, Gap::ReportsClosed(2)]), 2);
}

#[test]
fn several_starts_are_summed_and_the_last_event_is_named_as_such() {
    let log = told(&[
        ("one", 2000.0, HANG),
        ("one", 2000.1, "Ring gfx_0.0.0 reset succeeded"),
        ("two", 90_000.0, "Linux version 7"),
        ("two", 91_000.0, HANG),
        ("two", 91_000.1, "Ring gfx_0.0.0 reset failed"),
        ("two", 91_001.0, WORKED),
        ("three", 180_000.0, "Linux version 7"),
        ("three", 181_000.0, HANG),
    ]);
    let i = graphics(&log, 200_000.0);
    let hung: Vec<_> = i.faults.iter().collect();
    let resets = crate::faults::resets(&hung).unwrap();
    assert_eq!(
        resets.en,
        "Engine resets: 1 worked, 1 failed · Full resets: 1 worked"
    );
    assert_eq!(i.hangs().unwrap().en, "3 events, 3 timeouts");
    let last = |s: &str| s.starts_with("The last event: ");
    assert!(last(&crate::faults::last_ended(&hung).unwrap().en));
    let parts = i.parts(Lang::En);
    assert!(parts.iter().flat_map(|(_, v)| v).any(|s| last(s)));
    assert!(i.chain.is_empty(), "a hang alone is no chain");
    // With an answer it is one, and tells of which day and event it is.
    let log = told(&[
        ("one", 2000.0, HANG),
        ("two", 90_000.0, "Linux version 7"),
        ("two", 91_000.0, HANG),
        ("two", 91_001.0, WORKED),
    ]);
    let head = &graphics(&log, 200_000.0).chain[0].en;
    assert!(
        head.contains("1970") && head.ends_with("the last of 2 events"),
        "{head}"
    );
}

/// What the kernel recorded, recovered or not.
fn of_kernel(f: &Finding) -> bool {
    f.id == "kernel-record" || f.unrecovered()
}

#[test]
fn a_failed_recovery_looks_the_same_in_the_diagnosis_and_among_the_errors() {
    let mut seen = 0;
    for c in all() {
        let r = diagnose(&evidence(&c, Symptom::General));
        let found = r.findings.iter().filter(|f| f.unrecovered()).count();
        let listed = later(&c.log);
        let listed = listed.iter().filter(|i| i.unrecovered).count();
        assert_eq!(found, listed, "{}", c.name);
        assert_eq!(r.summary().unrecovered, found, "{}", c.name);
        for f in r.findings.iter().filter(|f| f.unrecovered()) {
            assert_eq!(f.label(Lang::Tr), "Kurtarılamadı");
            // It was not measured now, so it is no present problem either.
            assert_eq!(f.standing(), Standing::Past);
        }
        seen += found;
    }
    assert!(seen > 0);
}
