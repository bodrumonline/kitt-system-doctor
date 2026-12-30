use super::*;
use Signal::*;
use Stage::*;

fn signal(driver: &str, m: &str) -> Option<Signal> {
    read(driver, m).map(|s| s.signal)
}

#[test]
fn old_and_new_words_of_amd_mean_the_same() {
    let program = |m| read("amdgpu", m).unwrap().program;
    // 5.15 to 6.10, then from 6.11 on.
    for m in [
        "[drm:amdgpu_job_timedout [amdgpu]] *ERROR* Process information: process demo pid 41001 thread demo:cs0 pid 41002",
        "amdgpu 0000:a3:00.0:  Process demo pid 41001 thread demo:cs0 pid 41002",
    ] {
        assert_eq!(program(m), Some(("demo", 41001)), "{m}");
    }
    for (m, want) in [
        ("ring gfx timeout, signaled seq=1, emitted seq=2", Timeout),
        ("ring gfx timeout, but soft recovered", Late),
        ("GPU reset begin!", Full(Begun)),
        ("GPU reset begin!. Source:  1", Full(Begun)),
        ("MODE1 reset", Full(Going)),
        ("BACO reset", Full(Going)),
        ("GPU reset succeeded, trying to resume", Full(Resuming)),
        ("GPU reset(1) succeeded!", Full(Worked)),
        ("GPU reset(1) failed", Full(Failed)),
        ("GPU reset(1) failed with error -110", Full(Failed)),
        ("GPU reset end with ret = -110", Full(Failed)),
        ("GPU reset end with ret = 0", Full(Going)),
        ("GPU Recovery Failed: -110", Full(Failed)),
    ] {
        let m = format!("amdgpu 0000:a3:00.0: {m}");
        assert_eq!(signal("amdgpu", &m), Some(want), "{m}");
    }
    // `radeon` writes nothing after this one unless it fails.
    let m = "radeon 0000:a3:00.0: GPU reset succeeded, trying to resume";
    assert_eq!(signal("radeon", m), Some(Full(Worked)));
    let m = "radeon 0000:a3:00.0: GPU lockup (current fence id 0x0000000000000001 last fence id 0x0000000000000002 on ring 0)";
    assert_eq!(signal("radeon", m), Some(Timeout));
}

#[test]
fn old_and_new_words_of_intel_mean_the_same() {
    let program = |d, m| read(d, m).unwrap().program;
    for (driver, m) in [
        (
            "",
            "[drm] GPU HANG: ecode 7:0:0x87d3bffa, in demo [41050], reason: Hang on render ring, action: reset",
        ),
        (
            "i915",
            "i915 0000:a2:00.0: [drm] GPU HANG: ecode 12:1:85dffffb, in demo [41050]",
        ),
        (
            "i915",
            "i915 0000:a2:00.0: [drm] demo[41050] context reset due to GPU hang",
        ),
        (
            "xe",
            "xe 0000:a2:00.0: [drm] Timedout job: seqno=1, guc_id=2, flags=0x0 in demo [41050]",
        ),
        (
            "xe",
            "xe 0000:a2:00.0: [drm] Tile0: GT0: Timedout job: seqno=1, guc_id=2, flags=0x0 in demo [41050]",
        ),
    ] {
        assert_eq!(program(driver, m), Some(("demo", 41050)), "{m}");
    }
    // Work of the kernel itself has no program.
    let m = "xe 0000:a2:00.0: [drm] Tile0: GT0: Timedout job: seqno=1, guc_id=2, flags=0x0 in no process [-1]";
    assert_eq!(program("xe", m), None);
    for (driver, m, want, unit) in [
        (
            "i915",
            "Resetting chip for stopped heartbeat on rcs0",
            Full(Begun),
            "",
        ),
        (
            "i915",
            "GT0: Resetting chip for stopped heartbeat on rcs0",
            Full(Begun),
            "GT0",
        ),
        (
            "i915",
            "Resetting vecs1 for preemption time out",
            Engine(Begun),
            "vecs1",
        ),
        ("xe", "GT1: reset started", Full(Begun), "GT1"),
        ("xe", "Tile1: GT2: reset done", Full(Worked), "Tile1: GT2"),
        (
            "xe",
            "*ERROR* Tile0: GT0: reset failed (-ETIMEDOUT)",
            Full(Failed),
            "Tile0: GT0",
        ),
        ("xe", "Tile0: GT0: reset queued", Full(Going), "Tile0: GT0"),
    ] {
        let m = format!("{driver} 0000:a2:00.0: [drm] {m}");
        let s = read(driver, &m).unwrap();
        assert_eq!((s.signal, s.unit), (want, unit), "{m}");
    }
    // The controller for power is not the chip.
    let m = "xe 0000:a2:00.0: [drm] *ERROR* Tile0: GT0: GuC PC reset failed: -ETIMEDOUT";
    assert_ne!(other(m).map(|k| k.0), Some(Class::GpuReset));
}

#[test]
fn a_wedged_card_is_read_by_its_words_and_then_by_its_number() {
    for (m, want) in [
        ("device wedged, but recovered through reset", Some(true)),
        ("device wedged, needs recovery", Some(false)),
        (
            "device wedged with method 0x1, no recovery needed",
            Some(true),
        ),
        ("device wedged with method 0x6, needs recovery", Some(false)),
        ("device wedged with method 0x1", Some(true)),
        ("device wedged with method 0x4", Some(false)),
        // Nothing known is left to go by.
        ("device wedged in a way not seen before", None),
        ("device wedged with method 0x0", None),
    ] {
        let want = want.map(|recovered| Wedged { recovered });
        for driver in ["amdgpu", "xe", "i915", "nouveau", "nvidia"] {
            let m = format!("{driver} 0000:a3:00.0: [drm] {m}");
            assert_eq!(signal(driver, &m), want, "{m}");
        }
    }
}

#[test]
fn a_number_nobody_explained_gets_no_meaning() {
    let xid = |n: u32| format!("NVRM: Xid (PCI:0000:a4:00): {n}, pid=41060, name=demo, x");
    for (n, want) in [
        (8, Timeout),
        (109, Timeout),
        (31, Program),
        (45, Note),
        (48, Trouble),
        (79, Lost),
    ] {
        assert_eq!(signal("NVRM", &xid(n)), Some(want), "{n}");
        assert!(!unknown_code(&xid(n)), "{n}");
    }
    for n in [1, 80, 999, 1090] {
        assert_eq!(signal("NVRM", &xid(n)), None, "{n}");
        assert!(unknown_code(&xid(n)), "{n}");
    }
    let action = |to: &str| {
        format!(
            "NVRM: Xid (PCI:0000:a4:00): 154, GPU recovery action changed from 0x0 (None) to {to}"
        )
    };
    assert_eq!(signal("NVRM", &action("0x7 (System Reboot)")), Some(Needs));
    assert!(unknown_code(&action("0x9 (Something New)")));
    // The address may name a part of the card, the program may be unknown.
    let m = "NVRM: Xid (PCI:0000:a4:00 GPU-I:01 GPU-CI:00): 109, pid=41060, name=demo, x";
    let s = read("NVRM", m).unwrap();
    assert_eq!((s.signal, s.program), (Timeout, Some(("demo", 41060))));
    let m = "NVRM: Xid (PCI:0000:a4:00): 109, pid='<unknown>', name=<unknown>, x";
    assert_eq!(read("NVRM", m).unwrap().program, None);
}

#[test]
fn no_maker_answers_for_another() {
    let amd = "amdgpu 0000:a3:00.0: ring gfx_0.0.0 timeout, signaled seq=1, emitted seq=2";
    let nvidia = "NVRM: Xid (PCI:0000:a4:00): 109, pid=1, name=x, y";
    let intel = "xe 0000:a2:00.0: [drm] Tile0: GT0: Timedout job: seqno=1 in demo [1]";
    for (own, m) in [("amdgpu", amd), ("NVRM", nvidia), ("xe", intel)] {
        for driver in ["amdgpu", "i915", "xe", "NVRM", "nouveau", "snd_hda_intel"] {
            assert_eq!(read(driver, m).is_some(), driver == own, "{driver}: {m}");
        }
    }
}

fn told(all: &[(f64, &str)]) -> Vec<Event> {
    let marks: Vec<Mark> = (all.iter().enumerate())
        .map(|(record, &(up, m))| Mark {
            record,
            up,
            sign: read("amdgpu", m).unwrap_or_else(|| panic!("{m}")),
        })
        .collect();
    events(&marks)
}

#[test]
fn a_ring_that_works_does_not_make_good_another_that_failed() {
    use super::super::Outcome;
    let (a, b) = (
        "amdgpu: ring gfx timeout, x",
        "amdgpu: ring sdma0 timeout, x",
    );
    let failed = "amdgpu: Ring gfx reset failed";
    let worked = "amdgpu: Ring sdma0 reset succeeded";
    let e = told(&[(1.0, a), (1.0, b), (2.0, failed), (3.0, worked)]);
    assert_eq!((e.len(), e[0].outcome, e[0].told), (1, Outcome::Failed, 2));
    // The reset of the chip answers both.
    let whole = "amdgpu: GPU reset(1) succeeded!";
    let e = told(&[
        (1.0, a),
        (1.0, b),
        (2.0, failed),
        (3.0, worked),
        (4.0, whole),
    ]);
    assert_eq!((e[0].outcome, e[0].told), (Outcome::Recovered, 4));
    assert_eq!((e[0].means, e[0].engine_first), (Some(Means::Full), true));
    // Once begun, it is the reset of the chip that matters, and it is open.
    let begun = "amdgpu: GPU reset begin!";
    let e = told(&[(1.0, a), (2.0, failed), (3.0, begun)]);
    assert_eq!((e[0].outcome, e[0].means), (Outcome::Unknown, None));
    assert_eq!((e[0].engine.failed, e[0].full.open), (1, 1));
    // A success hours later belongs to another event.
    let e = told(&[(1.0, a), (2.0, failed), (9000.0, whole)]);
    assert_eq!((e.len(), e[0].outcome), (2, Outcome::Failed));
    assert!(e[1].hang.is_none());
}

#[test]
fn several_words_about_one_reset_are_one_reset() {
    let e = told(&[
        (1.0, "amdgpu: GPU reset begin!"),
        (1.1, "amdgpu: MODE1 reset"),
        (2.0, "amdgpu: GPU reset succeeded, trying to resume"),
        (3.0, "amdgpu: GPU reset(1) failed with error -110"),
        (3.0, "amdgpu: GPU reset end with ret = -110"),
        (4.0, "amdgpu: GPU reset begin!"),
        (5.0, "amdgpu: GPU reset(2) succeeded!"),
    ]);
    let full = Resets {
        worked: 1,
        failed: 1,
        open: 0,
    };
    assert_eq!(
        (e.len(), e[0].full, e[0].engine),
        (1, full, Resets::default())
    );
}
