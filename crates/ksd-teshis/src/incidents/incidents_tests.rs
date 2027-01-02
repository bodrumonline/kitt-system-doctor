use super::*;
use ksd_olcum::crashes::{Process, Sign, sign};

const NOW: f64 = 1_000_000.0;

fn kernel(ago: f64, text: &str) -> Record {
    Record {
        at: NOW - ago,
        boot: "b1".into(),
        priority: 3,
        kernel: true,
        program: "kernel".into(),
        text: text.into(),
        ..Record::default()
    }
}

fn unit(ago: f64, name: &str, note: Note) -> Record {
    Record {
        at: NOW - ago,
        boot: "b1".into(),
        priority: 4,
        program: "systemd".into(),
        unit: Some(name.into()),
        note: Some(note),
        text: format!("{name}: failed"),
        ..Record::default()
    }
}

fn failed(ago: f64, name: &str, result: &str) -> Record {
    unit(ago, name, Note::Failed(result.into()))
}

fn said(ago: f64, program: &str, text: &str) -> Record {
    Record {
        at: NOW - ago,
        boot: "b1".into(),
        priority: 3,
        program: program.into(),
        text: text.into(),
        ..Record::default()
    }
}

fn service(name: &str, active: &str, sub: &str) -> ServiceInfo {
    ServiceInfo {
        name: name.into(),
        load: "loaded".into(),
        active: active.into(),
        sub: sub.into(),
        description: String::new(),
        scope: ServiceScope::System,
    }
}

fn log(mut records: Vec<Record>) -> Log {
    records.sort_by(|a, b| a.at.total_cmp(&b.at));
    Log {
        records,
        ..Log::default()
    }
}

fn found(l: &Log, units: &[ServiceInfo], p: &Present) -> Vec<Incident> {
    find(l, &faults::find_on(l, &faults::Host::none()), units, p, NOW)
}

fn of(records: Vec<Record>) -> Vec<Incident> {
    found(&log(records), &[], &Present::default())
}

fn only(records: Vec<Record>) -> Incident {
    let mut all = of(records);
    assert_eq!(all.len(), 1, "{:?}", all);
    all.remove(0)
}

const DISK: &str = "I/O error, dev sda, sector 512 op 0x0:(READ) flags 0x0";

#[test]
fn one_burst_is_one_occurrence_with_all_its_records() {
    let i = only(vec![
        kernel(9000.0, DISK),
        kernel(8999.0, DISK),
        kernel(8990.0, DISK),
    ]);
    assert_eq!((i.times, i.records), (1, 3));
    assert_eq!(i.state, State::Past);
    assert_eq!((i.first, i.last), (Some(NOW - 9000.0), Some(NOW - 8990.0)));
    assert_eq!((i.area, i.subject.as_str()), (Area::Disk, "sda"));
    assert_eq!(i.raw.len(), 3);
    assert!(i.raw[0].0 > i.raw[2].0, "newest first");
}

#[test]
fn separate_moments_repeat_and_devices_stay_apart() {
    let all = of(vec![
        kernel(90_000.0, DISK),
        kernel(9000.0, DISK),
        kernel(8000.0, &DISK.replace("sda", "sdb")),
    ]);
    let find = |s: &str| all.iter().find(|i| i.subject == s).unwrap();
    assert_eq!(all.len(), 2);
    assert_eq!(
        (find("sda").state, find("sda").times),
        (State::Repeating, 2)
    );
    assert_eq!(find("sdb").state, State::Past);
}

#[test]
fn only_a_spread_run_up_to_now_goes_on() {
    let on = only(vec![
        kernel(1200.0, DISK),
        kernel(600.0, DISK),
        kernel(60.0, DISK),
    ]);
    assert_eq!(on.state, State::Ongoing);
    // One burst a moment ago may be over.
    let burst = only(vec![
        kernel(62.0, DISK),
        kernel(61.0, DISK),
        kernel(60.0, DISK),
    ]);
    assert_eq!(burst.state, State::Past);
    // The same burst while it is not a minute old, and two records alone.
    let now = |ago: &[f64]| only(ago.iter().map(|a| kernel(*a, DISK)).collect()).state;
    assert_eq!(now(&[12.0, 11.0, 10.0]), State::Ongoing);
    assert_eq!(now(&[11.0, 10.0]), State::Past);
    assert_eq!(now(&[10.2, 10.1, 10.0]), State::Past);
    // The same run, but it ended a quarter of an hour ago.
    let ended = only(vec![
        kernel(1700.0, DISK),
        kernel(1300.0, DISK),
        kernel(900.0, DISK),
    ]);
    assert_eq!(ended.state, State::Repeating);
}

#[test]
fn a_service_goes_on_failing_only_while_systemd_says_so() {
    let records = || log(vec![failed(9000.0, "sync.service", "exit-code")]);
    let state = |active: &str, sub: &str| {
        let s = [service("sync.service", active, sub)];
        found(&records(), &s, &Present::default())[0].state
    };
    assert_eq!(state("failed", "failed"), State::Ongoing);
    assert_eq!(state("activating", "auto-restart"), State::Ongoing);
    assert_eq!(state("active", "running"), State::Past);
    assert_eq!(state("inactive", "dead"), State::Past);
}

#[test]
fn a_failed_service_without_a_record_in_the_period_is_not_lost() {
    let s = [
        service("old.service", "failed", "failed"),
        service("fine.service", "active", "running"),
    ];
    let all = found(&Log::default(), &s, &Present::default());
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].state, State::Ongoing);
    assert_eq!((all[0].first, all[0].times), (None, 0));
}

#[test]
fn a_read_only_file_system_goes_on_and_another_one_does_not() {
    let l = log(vec![kernel(
        9000.0,
        "EXT4-fs error (device sda1): ext4_lookup:1: inode #2: comm x: bad entry",
    )]);
    let state = |ro: &str| {
        let p = Present {
            read_only: HashSet::from([ro.to_string()]),
            ..Present::default()
        };
        found(&l, &[], &p)[0].state
    };
    assert_eq!(state("sda1"), State::Ongoing);
    assert_eq!(state("sdb1"), State::Past);
}

#[test]
fn a_program_at_its_own_limit_is_not_a_full_memory() {
    let all = of(vec![
        kernel(
            900.0,
            "Memory cgroup out of memory: Killed process 5 (php) total-vm:1kB",
        ),
        kernel(100.0, "Out of memory: Killed process 6 (php) total-vm:1kB"),
    ]);
    assert_eq!(all.len(), 2);
    assert_ne!(all[0].problem, all[1].problem);
    assert!(
        all.iter()
            .all(|i| i.area == Area::Memory && i.subject == "php")
    );
}

#[test]
fn the_ended_program_is_traced_to_its_application() {
    let i = only(vec![
        kernel(
            100.0,
            "oom-kill:constraint=CONSTRAINT_NONE,nodemask=(null),global_oom,task_memcg=/user.slice/user-1000.slice/user@1000.service/app.slice/app-gnome-org.example.Editor-77.scope,task=editor,pid=77,uid=1000",
        ),
        kernel(
            100.0,
            "Out of memory: Killed process 77 (editor) total-vm:1kB",
        ),
    ]);
    assert!(i.origin.unwrap().en.contains("org.example.Editor"));
}

#[test]
fn a_dropped_wifi_connection_is_a_note_with_its_reason() {
    let i = only(vec![kernel(
        100.0,
        "wlan0: deauthenticated from 02:00:00:00:00:01 (Reason: 4=DISASSOC_DUE_TO_INACTIVITY)",
    )]);
    assert_eq!((i.area, i.weight), (Area::Wifi, 0));
    assert_eq!(i.codes[0].0, "4");
}

#[test]
fn a_graphics_reset_names_the_program_and_whether_it_worked() {
    let hang = "amdgpu 0000:03:00.0: ring gfx_0.0.0 timeout, signaled seq=1, emitted seq=2";
    let recovered = of(vec![
        kernel(100.0, hang),
        kernel(
            100.0,
            "amdgpu 0000:03:00.0:  Process game pid 5 thread game:cs0 pid 6",
        ),
        kernel(
            99.0,
            "amdgpu 0000:03:00.0: GPU reset(1) succeeded! reset succeeded",
        ),
    ]);
    let i = recovered.iter().find(|i| !i.minor).unwrap();
    assert_eq!((i.area, i.subject.as_str()), (Area::Gpu, "0000:03:00.0"));
    assert!(i.origin.as_ref().unwrap().en.contains("game"));
    assert_eq!(i.weight, 1);
    let alone = only(vec![kernel(100.0, hang)]);
    assert_eq!((alone.weight, alone.origin), (2, None));
}

#[test]
fn a_wrong_memory_access_names_the_program_too() {
    let all = of(vec![
        kernel(
            100.0,
            "amdgpu 0000:03:00.0: [gfxhub] page fault (src_id:0 ring:24 vmid:3 pasid:1)",
        ),
        kernel(
            100.0,
            "amdgpu 0000:03:00.0:  Process game pid 5 thread game:cs0 pid 6",
        ),
    ]);
    let i = all.iter().find(|i| i.origin.is_some()).unwrap();
    assert!(i.origin.as_ref().unwrap().en.contains("game"));
    assert_eq!(i.origin_label(Lang::En), "Origin");
}

fn temporary(result: &str, command: &str) -> Incident {
    let name = "run-p77-i78.service";
    let mut l = log(vec![failed(100.0, name, result)]);
    l.commands.insert(name.into(), command.into());
    let mut all = found(&l, &[], &Present::default());
    assert_eq!(all.len(), 1);
    all.remove(0)
}

#[test]
fn a_one_time_command_is_unimportant_and_shows_what_it_ran() {
    let i = temporary("exit-code", "/usr/bin/bwrap --ro-bind / / -- /usr/bin/true");
    assert!(i.minor);
    assert_eq!(i.subject, "bwrap → true");
    // The log does not name the application, and that is said.
    assert!(i.open.iter().any(|o| o.en.contains("PID 77")));
}

#[test]
fn a_one_time_command_that_ran_out_of_memory_or_crashed_matters() {
    assert!(!temporary("oom-kill", "/usr/bin/convert a b").minor);
    assert!(!temporary("core-dump", "/usr/bin/convert a b").minor);
}

#[test]
fn the_path_of_a_command_can_name_its_application() {
    let i = temporary("exit-code", "/usr/bin/env A=1 /opt/editor/helper --x");
    assert_eq!(i.origin.unwrap().en, "Application: editor");
    let i = temporary("exit-code", "/usr/bin/true");
    assert!(!i.origin.unwrap().en.starts_with("Application"));
}

#[test]
fn temporary_units_never_stand_before_real_errors() {
    let mut records: Vec<Record> = (0..40)
        .map(|n| {
            failed(
                f64::from(n) * 100.0,
                &format!("run-p{n}-i{n}.service"),
                "exit-code",
            )
        })
        .collect();
    records.push(kernel(90_000.0, DISK));
    let all = of(records);
    assert_eq!(all[0].area, Area::Disk);
    // Forty units without a known command are one matter, not forty.
    assert_eq!(all.len(), 2);
    assert_eq!(all[1].times, 40);
}

#[test]
fn wrappers_are_followed_to_the_program() {
    for (command, expected) in [
        ("/usr/bin/true", "true"),
        ("/usr/bin/env -i A=1 /usr/libexec/tool --x", "env,tool"),
        (
            "timeout -k 5 10m prlimit --as=100 php /x.php",
            "timeout,prlimit,php",
        ),
        ("bwrap --dev /dev --tmpfs /tmp", "bwrap"),
        ("unshare --user --net -- /bin/sh -c 'x -- y'", "unshare,sh"),
        ("env -i", "env"),
        ("", ""),
    ] {
        assert_eq!(sort::programs(command).join(","), expected, "{command}");
    }
}

fn shutdown(ago: f64) -> Record {
    Record {
        priority: 6,
        ..said(
            ago,
            "systemd-shutdown",
            "Syncing filesystems and block devices.",
        )
    }
}

#[test]
fn what_only_fails_during_shutdown_is_unimportant() {
    let closing = of(vec![
        failed(1010.0, "sync.service", "timeout"),
        shutdown(1000.0),
    ]);
    assert!(closing[0].minor);
    // The same, but the computer kept running for long after it.
    let before = of(vec![
        failed(5000.0, "sync.service", "timeout"),
        shutdown(1000.0),
    ]);
    assert!(!before[0].minor);
    // No orderly end: the failure may be what broke it.
    assert!(!only(vec![failed(1010.0, "sync.service", "timeout")]).minor);
}

#[test]
fn only_a_start_without_a_shutdown_before_it_is_unclean() {
    let in_boot = |boot: &str, r: Record| Record {
        boot: boot.into(),
        ..r
    };
    let boot = |ago: f64| {
        let id = format!("b{ago}");
        in_boot(&id, kernel(ago, "Linux version 7.0.0 (builder)"))
    };
    let end = |ago: f64| in_boot("b9000", shutdown(ago));
    assert!(of(vec![boot(9000.0), end(8000.0), boot(7900.0)]).is_empty());
    // What was before the first start is unknown.
    assert!(of(vec![boot(9000.0)]).is_empty());
    let i = only(vec![boot(9000.0), end(8000.0), boot(7900.0), boot(7000.0)]);
    assert_eq!((i.times, i.last), (1, Some(NOW - 7000.0)));
}

#[test]
fn units_that_miss_the_same_one_are_one_incident() {
    let miss = |ago: f64, n: &str| unit(ago, n, Note::NotStarted("dependency".into()));
    let i = only(vec![
        miss(900.0, "names-a.socket"),
        miss(900.0, "names-b.socket"),
        miss(100.0, "names-a.socket"),
        miss(100.0, "names-b.socket"),
    ]);
    assert!(i.minor);
    assert_eq!((i.times, i.records), (2, 4));
    // A disk that is not mounted matters, whatever the reason.
    assert!(!only(vec![miss(100.0, "data.mount")]).minor);
}

#[test]
fn the_end_of_a_process_alone_is_no_failure() {
    let ended = unit(
        100.0,
        "sync.service",
        Note::Exited("exited".into(), "143".into()),
    );
    assert!(of(vec![ended.clone()]).is_empty());
    let i = only(vec![ended, failed(100.0, "sync.service", "exit-code")]);
    assert_eq!((i.times, i.records), (1, 2));
    let codes: Vec<&str> = i.codes.iter().map(|(c, _)| c.as_str()).collect();
    assert!(codes.contains(&"143") && codes.contains(&"exit-code"));
}

#[test]
fn things_at_the_same_moment_are_named_together() {
    let all = of(vec![
        kernel(
            1000.0,
            "Out of memory: Killed process 6 (editor) total-vm:1kB",
        ),
        failed(998.0, "sync.service", "signal"),
        failed(500.0, "other.service", "signal"),
    ]);
    let find = |s: &str| all.iter().find(|i| i.subject == s).unwrap();
    assert!(find("sync.service").together[0].en.contains("editor"));
    assert!(find("editor").together[0].en.contains("sync.service"));
    assert!(find("other.service").together.is_empty());
}

#[test]
fn a_flood_of_a_program_is_one_unimportant_line() {
    let flood = (0..500).map(|n| said(90_000.0 - f64::from(n), "chatty", "cannot reach peer"));
    let i = only(flood.collect());
    assert!(i.minor);
    assert_eq!(i.records, 500);
    assert_eq!(i.raw.len(), RAW);
}

#[test]
fn a_corrected_hardware_error_is_less_than_an_uncorrected_one() {
    let i = only(vec![kernel(
        100.0,
        "pcieport 0000:00:01.1: AER: Corrected error message received from 0000:01:00.0",
    )]);
    assert_eq!((i.weight, i.area), (0, Area::Pcie));
}

#[test]
fn codes_of_the_kernel_are_explained_and_ordinary_numbers_are_not() {
    let code = |m: &str| codes::of(&[&kernel(0.0, m)]);
    assert_eq!(
        code("usb 1-2: device descriptor read/64, error -71")[0].0,
        "-71"
    );
    assert_eq!(code("x: probe failed (-110)")[0].0, "-110");
    assert_eq!(
        code("NVRM: Xid (PCI:0000:01:00): 79, pid=1, GPU has fallen off the bus.")[0].0,
        "Xid 79"
    );
    assert!(code("usb 1-2: set to -71 volts").is_empty());
    assert!(code("x: failed with error -9999").is_empty());
}

#[test]
fn no_text_claims_a_broken_part() {
    let words = [
        "bozulmuş",
        "arızalı",
        "is broken",
        "is defective",
        "has failed hardware",
    ];
    let samples = vec![
        kernel(100.0, DISK),
        kernel(200.0, "usb 1-2: device descriptor read/64, error -71"),
        kernel(300.0, "mce: [Hardware Error]: Machine check events logged"),
        kernel(
            400.0,
            "INFO: task worker:5 blocked for more than 122 seconds.",
        ),
        kernel(500.0, "NVRM: Xid (PCI:0000:01:00): 79, pid=1, fell off"),
    ];
    let all = of(samples);
    assert_eq!(all.len(), 5);
    for i in &all {
        assert!(
            !i.open.is_empty(),
            "{:?} says what stays unknown",
            i.problem
        );
        for l in [Lang::Tr, Lang::En] {
            for (_, lines) in i.parts(l) {
                let text = lines.join(" ");
                assert!(!words.iter().any(|w| text.contains(w)), "{text}");
            }
        }
    }
}

#[test]
fn every_part_has_text_in_both_languages() {
    let i = only(vec![failed(100.0, "sync.service", "timeout")]);
    let (tr, en) = (i.parts(Lang::Tr), i.parts(Lang::En));
    assert_eq!(tr.len(), en.len());
    for ((a, x), (b, y)) in tr.iter().zip(&en) {
        assert_ne!(a, b);
        assert_eq!(x.len(), y.len());
    }
}

#[test]
fn listed_one_time_commands_are_grouped_and_say_that_the_log_is_closed() {
    let run = |n: u32| ServiceInfo {
        description: "[systemd-run] /usr/bin/env A=1 /usr/bin/false".into(),
        ..service(&format!("run-p{n}-i{n}.service"), "failed", "failed")
    };
    let units = [run(1), run(2), service("sync.service", "failed", "failed")];
    let closed = Log {
        kernel: Some(ksd_olcum::reading::Why::PermissionDenied),
        ..Log::default()
    };
    let all = found(&closed, &units, &Present::default());
    assert_eq!(all.len(), 2);
    assert_eq!((all[0].minor, all[1].minor), (false, true));
    assert_eq!(all[1].subject, "env → false");
    assert!(all.iter().all(|i| i.hidden));
    assert!(!all[1].basis.en.contains("once"), "nothing says when");
    let text = |l: &Log| {
        format!(
            "{:?}",
            found(l, &units, &Present::default())[0].parts(Lang::En)
        )
    };
    assert!(text(&closed).contains("could not be read"));
    assert!(text(&Log::default()).contains("no record in this period"));
}

#[test]
fn records_from_the_future_prove_nothing_about_now() {
    // The clock was set back after they were written.
    let i = only(vec![
        kernel(-100.0, DISK),
        kernel(-400.0, DISK),
        kernel(-900.0, DISK),
    ]);
    assert_eq!(i.state, State::Repeating);
}

#[test]
fn the_field_case_is_shown_with_device_and_recovery() {
    let l = faults::from_case(include_str!("../../../ksd-olcum/src/faults/case.txt"));
    let host = faults::Host {
        names: |ids| {
            let name = |i: &faults::pci::Id| (*i, format!("{:04x}:{:04x}", i.vendor, i.device));
            ids.iter().map(name).collect()
        },
        ..faults::Host::none()
    };
    let known = faults::find_on(&l, &host);
    let all = find(&l, &known, &[], &Present::default(), NOW);
    let of = |c: Class| -> Vec<&Incident> {
        let is = |i: &&Incident| i.faults.first().is_some_and(|f| f.class == c);
        all.iter().filter(is).collect()
    };
    let p = of(Class::PcieResume);
    assert_eq!((p.len(), p[0].weight, p[0].minor), (1, 2, false));
    assert_eq!((p[0].area, p[0].records, p[0].times), (Area::Pcie, 8, 2));
    let parts = p[0].parts(Lang::Tr);
    let part = |name: &str| parts.iter().find(|(l, _)| *l == name).unwrap().1.join(" ");
    assert!(part("Donanım").contains("1b21:2421"));
    assert!(part("Kurtarma").contains("Başarısız kurtarma"));
    assert!(part("Olay kimliği").starts_with("event-"));
    assert!(
        of(Class::GpuFence)
            .iter()
            .all(|i| !i.minor && i.area == Area::Gpu)
    );
    assert!(of(Class::Worker).iter().all(|i| i.minor));
    let g = of(Class::GpuFence);
    assert_eq!((g.len(), g[0].times), (1, 5), "one chip at two addresses");
    let ends = of(Class::UncleanEnd);
    assert_eq!((ends.len(), ends[0].times), (1, 2));
}

fn crashed(ago: f64, program: &str, pid: u32, signal: &str, sign: Option<Sign>) -> Record {
    Record {
        at: NOW - ago,
        boot: "b1".into(),
        priority: 2,
        program: program.into(),
        note: Some(Note::Crashed(signal.into())),
        process: Some(Process {
            pid,
            sign,
            ..Process::default()
        }),
        text: format!("{program} (PID {pid}): {signal}"),
        ..Record::default()
    }
}

fn assertion(line: u32, expression: &str) -> Option<Sign> {
    sign::said(&[&format!(
        "demo:ERROR:../src/x.c:{line}:f: assertion failed: ({expression})"
    )])
}

#[test]
fn crashes_with_one_signature_are_one_incident_and_others_stay_apart() {
    let all = of(vec![
        crashed(90_000.0, "demo", 41001, "SIGABRT", assertion(365, "a == b")),
        // A newer version has moved the line.
        crashed(9000.0, "demo", 41002, "SIGABRT", assertion(371, "a == b")),
        crashed(8000.0, "demo", 41003, "SIGABRT", assertion(365, "a > b")),
        crashed(7000.0, "demo", 41004, "SIGABRT", None),
        crashed(6000.0, "other", 41005, "SIGABRT", assertion(365, "a == b")),
    ]);
    assert_eq!(all.len(), 4);
    let twice = all.iter().find(|i| i.times == 2).unwrap();
    assert_eq!(twice.sign, "assertion|f|a == b");
    assert!(twice.proven[0].en.contains("a == b (f, x.c:371)"));
    let silent = all.iter().find(|i| i.sign.is_empty()).unwrap();
    assert!(silent.proven.is_empty());
    assert!(silent.open.iter().any(|o| o.en.contains("No record tells")));
}

#[test]
fn a_program_that_stops_itself_did_not_touch_foreign_memory() {
    let trap = |ago, pid: u32, what: &str, at: &str| {
        kernel(
            ago,
            &format!(
                "traps: chrome[{pid}] trap {what} ip:55556f073c2a sp:7fff error:0 in chrome[{at},555565ddf000+e7fa000]"
            ),
        )
    };
    let all = of(vec![
        trap(9000.0, 41001, "int3", "c6cac2a"),
        trap(5000.0, 41002, "int3", "c6cac2a"),
        trap(1000.0, 41003, "invalid opcode", "5863793"),
    ]);
    assert_eq!(all.len(), 2);
    let stopped = all.iter().find(|i| i.times == 2).unwrap();
    assert_eq!(stopped.problem.en, "Program stopped itself: chrome");
    for i in &all {
        assert!(!i.meaning.tr.contains("segfault") && !i.meaning.en.contains("segfault"));
    }
    let fell = only(vec![kernel(
        10.0,
        "demo[41001]: segfault at 0 ip 0000000000401234 sp 00007ffd error 4 in demo[1234,400000+2000]",
    )]);
    assert!(fell.meaning.en.contains("segfault"));
}

#[test]
fn a_harmless_line_of_every_start_is_one_note_that_says_nothing_needs_doing() {
    let mut text = String::new();
    for (boot, at) in [("b1", 0.0), ("b2", 10_000.0), ("b3", 20_000.0)] {
        text += &format!("{boot} 5 {at} kernel: Linux version 7\n");
        for (up, p, m) in [
            (1.0, 6, "nvme nvme0: pci function 0000:a1:00.0"),
            (1.1, 4, "nvme nvme0: missing or invalid SUBNQN field."),
            (1.2, 6, "nvme nvme0: 16/0/0 default/read/poll queues"),
        ] {
            text += &format!("{boot} {p} {} kernel: {m}\n", at + up);
        }
    }
    let log = ksd_olcum::faults::from_case(&text);
    let faults = ksd_olcum::faults::find_on(&log, &ksd_olcum::faults::Host::none());
    let mut all = find(&log, &faults, &[], &Present::default(), 30_000.0);
    all.retain(|i| i.area == Area::Disk);
    assert_eq!(all.len(), 1);
    let i = &all[0];
    assert_eq!((i.weight, i.times, i.area), (0, 3, Area::Disk));
    assert!(i.basis.en.contains("3 of the 3 starts"));
    assert!(i.harm[0].en.starts_with("Harmless"));
    assert_eq!(i.remedies, [crate::remedy::Remedy::nothing()]);
    // What came three times is not called a single event; a lone one is.
    let outcome = |i: &Incident, l, label| {
        let parts = i.parts(l);
        parts.into_iter().find(|(k, _)| *k == label).unwrap().1
    };
    let first: String = text.lines().take(4).map(|l| format!("{l}\n")).collect();
    let log = ksd_olcum::faults::from_case(&first);
    let faults = ksd_olcum::faults::find_on(&log, &ksd_olcum::faults::Host::none());
    let lone = find(&log, &faults, &[], &Present::default(), 9_000.0);
    let lone = lone.iter().find(|i| i.area == Area::Disk).unwrap();
    for (l, label, single) in [
        (Lang::Tr, "Sonuç", "Tekil olay"),
        (Lang::En, "Outcome", "Single event"),
    ] {
        assert!(!outcome(i, l, label)[0].contains(single));
        assert!(outcome(lone, l, label)[0].starts_with(single));
    }
    // Without a record that the disk was ready, nobody may call it harmless.
    let silent: String = text
        .lines()
        .filter(|l| !l.contains("queues"))
        .fold(String::new(), |a, l| a + l + "\n");
    let log = ksd_olcum::faults::from_case(&silent);
    let faults = ksd_olcum::faults::find_on(&log, &ksd_olcum::faults::Host::none());
    let mut all = find(&log, &faults, &[], &Present::default(), 30_000.0);
    all.retain(|i| i.area == Area::Disk);
    assert!(all[0].harm[0].en.starts_with("Cannot be called harmless"));
    assert!(!all[0].remedies.contains(&crate::remedy::Remedy::nothing()));
}
