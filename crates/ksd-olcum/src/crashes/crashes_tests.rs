use super::*;

fn crash(boot: &str, at: f64, program: &str, pid: u32, source: Source) -> Record {
    Record {
        at,
        up: at - 1000.0,
        boot: boot.into(),
        program: program.into(),
        note: Some(Note::Crashed("SIGSEGV".into())),
        process: Some(Process {
            pid,
            sources: vec![source],
            ..Process::default()
        }),
        text: "ended".into(),
        ..Record::default()
    }
}

fn line(boot: &str, at: f64, text: &str) -> Record {
    Record {
        at,
        up: at - 1000.0,
        boot: boot.into(),
        kernel: true,
        program: "kernel".into(),
        text: text.into(),
        ..Record::default()
    }
}

fn joined(kernel: Vec<Record>, crashes: Vec<Record>) -> Vec<Record> {
    let mut all = kernel;
    join(&mut all, crashes);
    all
}

use Source::{ApportLog, ApportReport, Coredump, Kernel};

#[test]
fn one_process_told_by_every_source_is_one_crash() {
    let segfault = "demo[41001]: segfault at 0 ip 1 sp 2 error 4 in demo[1000+1]";
    let mut kept = crash("a", 2001.0, "demo", 41001, ApportReport);
    kept.process.as_mut().unwrap().report = Report::Kept;
    let all = joined(
        vec![line("a", 1999.5, segfault)],
        vec![
            crash("a", 2000.0, "demo", 41001, Coredump),
            crash("a", 2000.4, "demo", 41001, ApportLog),
            kept,
        ],
    );
    assert_eq!(all.len(), 1);
    let p = all[0].process.as_ref().unwrap();
    assert_eq!(p.sources, [Coredump, ApportLog, ApportReport, Kernel]);
    assert_eq!(p.report, Report::Kept);
    // The kernel was there first; its words are not lost.
    assert_eq!(all[0].at, 1999.5);
    assert!(all[0].text.contains("segfault at"));
}

#[test]
fn different_processes_starts_and_times_stay_apart() {
    let all = joined(
        vec![],
        vec![
            crash("a", 2000.0, "demo", 41001, ApportLog),
            crash("a", 2000.1, "demo", 41002, ApportLog),
            // The number in another start, and given out again hours later.
            crash("b", 2000.2, "demo", 41001, ApportLog),
            crash("a", 9000.0, "demo", 41001, ApportLog),
            // The number again at once, but another program.
            crash("a", 2003.0, "other", 41001, ApportLog),
        ],
    );
    assert_eq!(all.len(), 5);
}

#[test]
fn crashes_are_the_same_up_to_ten_seconds_apart() {
    let count = |gap: f64| {
        let two = [2000.0, 2000.0 + gap].map(|at| crash("a", at, "demo", 41001, ApportLog));
        joined(vec![], two.to_vec()).len()
    };
    assert_eq!((count(SAME_CRASH), count(SAME_CRASH + 0.1)), (1, 2));
}

#[test]
fn a_thread_of_the_kernel_is_matched_once_and_only_by_name_and_time() {
    let thread = "demo[41050]: segfault at 0 ip 1 sp 2 error 4";
    let one = || crash("a", 2001.0, "demo", 41001, ApportLog);
    assert_eq!(
        joined(vec![line("a", 2000.0, thread)], vec![one()]).len(),
        1
    );
    // Another start, another program, or too long ago: a crash of its own.
    for k in [
        line("b", 2000.0, thread),
        line("a", 2000.0, &thread.replace("demo", "other")),
        line("a", 2001.0 - SAME_NAME - 0.1, thread),
    ] {
        assert_eq!(joined(vec![k], vec![one()]).len(), 2);
    }
    // Two lines of the kernel are two threads that fell; one crash takes one.
    let two = vec![line("a", 2000.0, thread), line("a", 2000.5, thread)];
    assert_eq!(joined(two, vec![one()]).len(), 2);
}

#[test]
fn a_crash_only_the_kernel_has_keeps_its_process() {
    let trap = "traps: demo[41001] trap int3 ip:1 sp:2 error:0";
    let all = joined(vec![line("a", 2000.0, trap)], vec![]);
    let p = all[0].process.as_ref().unwrap();
    assert_eq!((p.pid, &p.sources[..]), (41001, &[Kernel][..]));
}

#[test]
fn a_long_name_is_compared_as_the_kernel_cuts_it() {
    assert!(same_name("a-very-long-pro", "a-very-long-program"));
    assert!(same_name("demo", "demo"));
    assert!(!same_name("demo", "demo-two"));
    assert!(!same_name("a-very-long", "a-very-long-program"));
    assert!(!same_name("", ""));
}

fn span(boot: &str, begun: f64, last: f64) -> Span {
    Span {
        boot: boot.into(),
        first: (begun + 5.0, 5.0),
        last,
    }
}

#[test]
fn a_crash_is_put_into_the_start_that_ran_then() {
    let all = [span("a", 1000.0, 2000.0), span("b", 3000.0, 4000.0)];
    let at = |t: f64| running(&all, t).map(|s| s.boot.as_str());
    assert_eq!(at(999.0), None);
    assert_eq!((at(1001.0), at(1500.0)), (Some("a"), Some("a")));
    // Between the last record of one and the start of the next.
    assert_eq!((at(2500.0), at(3000.0)), (Some("a"), Some("b")));
    assert_eq!(at(5000.0), Some("b"));
    // The clock was set back: both could be meant, so neither is.
    let back = [span("a", 1000.0, 4000.0), span("b", 3000.0, 5000.0)];
    assert!(running(&back, 3500.0).is_none());
    assert!(running(&[], 1.0).is_none());
}

#[test]
fn whether_anything_records_crashes_is_read_from_the_kernel() {
    assert!(collected("|/usr/share/apport/apport -p%p -s%s"));
    assert!(collected("|/usr/lib/systemd/systemd-coredump %P"));
    assert!(!collected("core"));
    assert!(!collected("|/bin/false"));
}
