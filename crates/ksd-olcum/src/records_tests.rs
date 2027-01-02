use super::*;

const FAILED: &str = "__CURSOR=s=1
__REALTIME_TIMESTAMP=1700000000500000
_BOOT_ID=b1
PRIORITY=4
_SYSTEMD_USER_UNIT=init.scope
SYSLOG_IDENTIFIER=systemd
MESSAGE_ID=d9b373ed55a64feb8242e02dbe79a49c
USER_UNIT=sync.service
UNIT_RESULT=exit-code
MESSAGE=sync.service: Failed with result 'exit-code'.
";

#[test]
fn a_failure_names_the_unit_it_is_about_not_the_one_that_wrote_it() {
    let r = &parse(FAILED)[0];
    assert_eq!(r.unit.as_deref(), Some("sync.service"));
    assert!(r.user && !r.kernel);
    assert_eq!(r.at, 1_700_000_000.5);
    assert_eq!(r.note, Some(Note::Failed("exit-code".into())));
}

#[test]
fn a_result_only_in_the_sentence_is_found() {
    let old = FAILED.replace("UNIT_RESULT=exit-code\n", "");
    assert_eq!(parse(&old)[0].note, Some(Note::Failed("exit-code".into())));
}

#[test]
fn a_system_unit_is_not_taken_for_one_of_the_user() {
    let text = FAILED
        .replace("USER_UNIT=sync", "UNIT=sync")
        .replace("_SYSTEMD_UNIT=init.scope\n", "");
    let r = &parse(&text)[0];
    assert_eq!(r.unit.as_deref(), Some("sync.service"));
    assert!(!r.user);
}

#[test]
fn a_crash_belongs_to_the_program_and_unit_that_crashed() {
    let text = "__REALTIME_TIMESTAMP=1700000000000000
MESSAGE_ID=fc2e22bc6ee647b6b90729ab34a250b1
SYSLOG_IDENTIFIER=systemd-coredump
_SYSTEMD_UNIT=systemd-coredump@1.service
COREDUMP_EXE=/opt/x/editor
COREDUMP_SIGNAL_NAME=SIGSEGV
COREDUMP_UNIT=user@1000.service
COREDUMP_USER_UNIT=app-editor.scope
MESSAGE=Process 5 (editor) of user 1000 dumped core.
";
    let r = &parse(text)[0];
    assert_eq!(r.program, "editor");
    assert_eq!(r.unit.as_deref(), Some("app-editor.scope"));
    assert_eq!(r.note, Some(Note::Crashed("SIGSEGV".into())));
}

#[test]
fn a_message_with_line_breaks_does_not_hide_its_neighbours() {
    let text = format!(
        "{FAILED}\n__REALTIME_TIMESTAMP=1700000001000000\nMESSAGE\n\u{5}\0\0\0\0\0\0\0a\nb=c\nPRIORITY=3\n\n{FAILED}"
    );
    let all = parse(&text);
    assert_eq!(all.len(), 3);
    assert_eq!(all[1].priority, 3);
}

#[test]
fn the_command_of_a_temporary_unit_is_kept() {
    let text = "USER_UNIT=run-p5-i6.service
MESSAGE=Started run-p5-i6.service - [systemd-run] /usr/bin/bwrap --ro-bind / / -- /usr/bin/true.

UNIT=ssh.service
MESSAGE=Started ssh.service - OpenBSD Secure Shell server.
";
    let c = commands(text);
    assert_eq!(c.len(), 1);
    assert!(c["run-p5-i6.service"].ends_with("-- /usr/bin/true"));
}

#[test]
fn only_disks_for_data_count_as_read_only() {
    let mounts = "/dev/sda1 /data ext4 ro,relatime 0 0
/dev/sdb1 / ext4 rw,errors=remount-ro 0 0
/dev/sdc1 /old ext4 rw,relatime,errors=remount-ro,emergency_ro 0 0
/dev/loop3 /snap/x squashfs ro 0 0
/dev/sr0 /cd iso9660 ro 0 0
";
    assert_eq!(
        read_only(mounts),
        HashSet::from(["sda1".to_string(), "sdc1".to_string()])
    );
}

#[test]
fn the_black_box_adds_only_what_did_not_reach_the_log() {
    use crate::tape::Head;
    let record = |boot: &str, up: f64, text: &str| Record {
        at: 1000.0 + up,
        up,
        boot: boot.into(),
        kernel: true,
        text: text.into(),
        ..Record::default()
    };
    let tape = |boot: &str| Tape {
        head: Head {
            boot: boot.into(),
            at: 1000.0,
            ..Head::default()
        },
        events: vec![
            Event::new(0, 1050.0, 50.0, "kept by both"),
            Event::new(1, 1070.0, 70.0, "nvme nvme0: controller is down"),
        ],
        ..Tape::default()
    };
    let mut log = Log {
        records: vec![
            record("a", 1.0, "start"),
            record("a", 50.0, "kept by both"),
            record("b", 100.0, "next start"),
        ],
        order: vec!["a".into(), "b".into()],
        ..Log::default()
    };
    complete(&mut log, &[tape("a"), tape("unknown")]);
    let texts: Vec<&str> = log.records.iter().map(|r| r.text.as_str()).collect();
    assert_eq!(
        texts,
        [
            "start",
            "kept by both",
            "nvme nvme0: controller is down",
            "next start"
        ]
    );
    assert_eq!(log.boxed.len(), 1);
    assert_eq!(log.boxed["a"].len(), 1);
}

#[test]
fn a_dump_is_dated_by_the_crash_and_not_by_its_record() {
    let text = "__REALTIME_TIMESTAMP=1700000009000000
__MONOTONIC_TIMESTAMP=509000000
MESSAGE_ID=fc2e22bc6ee647b6b90729ab34a250b1
COREDUMP_EXE=/home/me/editor
COREDUMP_SIGNAL_NAME=SIGSEGV
COREDUMP_PID=41001
COREDUMP_TIMESTAMP=1700000000000000
";
    let r = &parse(text)[0];
    assert_eq!((r.at, r.up), (1_700_000_000.0, 500.0));
    let p = r.process.as_ref().unwrap();
    assert_eq!((p.pid, p.started), (41001, None));
    assert_eq!(r.text, "editor (PID 41001): SIGSEGV");
}

#[test]
fn the_journal_is_not_asked_for_private_parts_of_a_crash() {
    for f in [
        "CMDLINE",
        "ENVIRON",
        "CWD",
        "ROOT",
        "OPEN_FDS",
        "MESSAGE,",
        "COREDUMP=",
        "PROC_",
    ] {
        assert!(!CRASH_FIELDS.contains(f), "{f}");
    }
    assert!(!FIELDS.contains("COREDUMP_CMDLINE") && !FIELDS.contains("COREDUMP_ENVIRON"));
}

#[test]
fn a_program_the_kernel_only_remarks_on_is_not_dropped() {
    for m in [
        "traps: chrome[41001] trap int3 ip:55556f073c2a sp:7fff39de00d0 error:0 in chrome[c6cac2a,555565ddf000+e7fa000]",
        "traps: chrome[41001] trap invalid opcode ip:58a1abdd4793 sp:7ffdee7acfe0 error:0 in chrome[5863793,58a1a99a7000+e7fa000]",
        "traps: demo[41001] general protection fault ip:7f0000001234 sp:7ffd0000 error:0",
        "in chrome[c6cac2a,651f85746000+e7fa000]",
    ] {
        assert!(known(m), "{m}");
    }
    assert!(!known("perf: interrupt took too long"));
}
