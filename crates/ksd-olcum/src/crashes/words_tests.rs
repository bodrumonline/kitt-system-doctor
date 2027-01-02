use super::*;
use crate::crashes::{How, Process};

const BOOT: &str = "0123456789abcdef0123456789abcdef";

fn crash(at: f64, pid: u32, signal: &str) -> Record {
    Record {
        at,
        boot: BOOT.into(),
        program: "demo".into(),
        note: Some(Note::Crashed(signal.into())),
        process: Some(Process {
            pid,
            ..Process::default()
        }),
        ..Record::default()
    }
}

fn said(at: f64, pid: u32, priority: u8, text: &str) -> String {
    format!(
        "__CURSOR=s=1\n__REALTIME_TIMESTAMP={:.0}\n_BOOT_ID={BOOT}\nPRIORITY={priority}\n_PID={pid}\nMESSAGE={text}\n\n",
        at * 1e6
    )
}

const ASSERT: &str = "demo:ERROR:x.c:9:f: assertion failed: (a == b)";

fn signed(records: &mut [Record], log: &str) -> Vec<Option<String>> {
    put(records, &parse(log));
    (records.iter())
        .map(|r| Some(r.process.as_ref()?.sign.as_ref()?.key()))
        .collect()
}

#[test]
fn an_assertion_written_as_a_remark_is_found_by_its_process() {
    let log = [
        said(999.0, 41001, 6, "**"),
        said(999.0, 41001, 6, ASSERT),
        said(999.1, 41001, 6, &format!("Bail out! {ASSERT}")),
    ];
    let mut all = [
        crash(1000.0, 41001, "SIGABRT"),
        // Another process at the same moment said nothing.
        crash(1000.0, 41002, "SIGABRT"),
    ];
    let key = Some("assertion|f|a == b".to_string());
    assert_eq!(signed(&mut all, &log.concat()), [key, None]);
}

#[test]
fn words_count_up_to_ten_seconds_before_the_crash() {
    let found = |gap: f64| {
        let log = said(1000.0 - gap, 41001, 6, ASSERT);
        signed(&mut [crash(1000.0, 41001, "SIGABRT")], &log)[0].is_some()
    };
    assert!(found(LAST_WORDS) && !found(LAST_WORDS + 0.1));
}

#[test]
fn a_program_without_a_known_form_needs_a_fatal_priority() {
    let of = |priority| {
        let log = said(1000.0, 41001, priority, "no platform plugin");
        signed(&mut [crash(1000.0, 41001, "SIGABRT")], &log)[0].clone()
    };
    assert_eq!(of(2).as_deref(), Some("fatal||no platform plugin"));
    assert_eq!(of(4), None);
}

#[test]
fn only_processes_that_can_have_said_something_are_asked_for() {
    let mut told = crash(1.0, 41004, "SIGABRT");
    told.process.as_mut().unwrap().sign = sign::said(&[ASSERT]);
    let mut foreign = crash(1.0, 41005, "SIGABRT");
    foreign.boot = "; rm".into();
    let all = [
        crash(1.0, 41001, "SIGABRT"),
        crash(1.0, 41002, "SIGTRAP"),
        crash(1.0, 41003, "SIGSEGV"),
        told,
        foreign,
    ];
    let boot = format!("_BOOT_ID={BOOT}");
    assert_eq!(asked(&all), [&boot, "_PID=41002", "+", &boot, "_PID=41001"]);
}

#[test]
fn of_a_dump_only_the_functions_of_the_first_thread_are_kept() {
    let text = format!(
        "__CURSOR=s=1\n__REALTIME_TIMESTAMP=1\n_BOOT_ID={BOOT}\nCOREDUMP_PID=41001\nMESSAGE\n\u{5}\0\0\0Process 41001 (demo) of user 1000 dumped core.\n\nStack trace of thread 41001:\n#0  0x00007f12 raise (libc.so.6 + 0x45)\n#1  0x00007f12 draw (libx.so.1 + 0x10)\n\nStack trace of thread 41002:\n#0  0x00007f12 other (libx.so.1 + 0x20)\nELF object binary architecture: AMD x86-64\n\n"
    );
    let all = stacks(&text);
    assert_eq!(all[&(BOOT.to_string(), 41001)], ["draw"]);
    let mut r = [crash(1.0, 41001, "SIGABRT")];
    put_stacks(&mut r, &all);
    let s = r[0].process.as_ref().unwrap().sign.as_ref().unwrap();
    assert_eq!((s.how, s.key().as_str()), (How::Fatal, "fatal|draw"));
}
