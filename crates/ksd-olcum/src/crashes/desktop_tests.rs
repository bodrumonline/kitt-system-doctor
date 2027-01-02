use super::*;
use crate::crashes::Process;

const BOOT: &str = "0123456789abcdef0123456789abcdef";
const AT: f64 = 1000.0;

fn crash(program: &str) -> Record {
    Record {
        at: AT,
        boot: BOOT.into(),
        program: program.into(),
        note: Some(Note::Crashed("SIGABRT".into())),
        process: Some(Process {
            pid: 41001,
            ..Process::default()
        }),
        ..Record::default()
    }
}

fn unit(at: f64, name: &str, uid: u32) -> Record {
    Record {
        at,
        boot: BOOT.into(),
        program: "systemd".into(),
        unit: Some(name.into()),
        user: uid != 0,
        uid: Some(uid),
        note: Some(Note::Failed("exit-code".into())),
        ..Record::default()
    }
}

fn line(at: f64, text: &str) -> Line {
    Line {
        boot: BOOT.into(),
        at,
        pid: 41001,
        uid: Some(1000),
        text: text.into(),
        ..Line::default()
    }
}

fn target(at: f64, uid: u32) -> Line {
    Line {
        id: STOPPED.into(),
        about: "graphical-session.target".into(),
        uid: Some(uid),
        ..line(at, "Stopped target graphical-session.target.")
    }
}

fn closed(at: f64, service: &str) -> Line {
    line(
        at,
        &format!("pam_unix({service}:session): session closed for user demo"),
    )
}

fn words(at: f64, unit: &str, text: &str) -> Line {
    Line {
        user_unit: unit.into(),
        ..line(at, text)
    }
}

fn run(program: &str, others: Vec<Record>, lines: Lines) -> Desktop {
    let mut records = vec![crash(program)];
    records.extend(others);
    put(&mut records, &lines);
    *records[0].process.clone().unwrap().desktop.unwrap()
}

#[test]
fn programs_of_every_desktop_have_their_role() {
    for (name, r) in [
        ("gnome-shell", Role::Screen),
        ("kwin_wayland", Role::Screen),
        (".sway-wrapped", Role::Screen),
        ("Hyprland", Role::Screen),
        ("Xorg", Role::Screen),
        ("kwin_x11", Role::Windows),
        ("xfwm4", Role::Windows),
        ("cinnamon", Role::Windows),
        ("plasmashell", Role::Shell),
        ("xfce4-session", Role::Shell),
        ("Xwayland", Role::Bridge),
        ("gdm3", Role::Login),
        ("sddm", Role::Login),
        ("lightdm", Role::Login),
    ] {
        assert_eq!(role(name), Some(r), "{name}");
    }
    for name in ["gnome-calculator", "swaybg", "kwin", "chrome", ""] {
        assert_eq!(role(name), None, "{name}");
    }
}

#[test]
fn what_each_compositor_writes_about_the_graphics_is_found() {
    for (text, card) in [
        (
            "Failed to reopen '/dev/dri/card1': GDBus.Error:System.Error.EBUSY: Device or resource busy",
            Some(1),
        ),
        (
            "kwin_wayland_drm: Pageflip timed out! This is a bug in the i915 kernel driver",
            None,
        ),
        (
            "[ERROR] [wlr] [backend/drm/atomic.c:80] connector DP-1: Atomic commit failed: Device or resource busy",
            None,
        ),
        ("(EE) modeset(0): drmModeSetCrtc failed", None),
    ] {
        assert_eq!(omen(text).map(|o| o.card), Some(card), "{text}");
    }
    for text in [
        "Added device '/dev/dri/card1' (amdgpu) using atomic mode setting.",
        "Failed to load extension: syntax error",
        "libmutter:ERROR:../src/drm.c:1:f: assertion failed: (drm)",
    ] {
        assert_eq!(omen(text), None, "{text}");
    }
}

#[test]
fn a_crash_alone_does_not_say_that_the_session_ended() {
    let d = run("gnome-shell", vec![], Lines::default());
    assert!(d.ended.is_empty() && !d.closing);
    // The greeter's own session, another user's target, one much later and
    // one of another start.
    let ends = vec![
        closed(AT + 2.0, "gdm-launch-environment"),
        closed(AT + 2.0, "sshd"),
        target(AT + 2.0, 60578),
        closed(AT + AFTERMATH + 1.0, "gdm-password"),
        Line {
            boot: "f".repeat(32),
            ..closed(AT + 2.0, "gdm-password")
        },
    ];
    let own = vec![line(AT - 500.0, "hello")];
    let d = run(
        "gnome-shell",
        vec![],
        Lines {
            own,
            ends,
            ..Lines::default()
        },
    );
    assert!(d.ended.is_empty());
}

#[test]
fn the_end_of_the_session_is_proven_by_its_own_record() {
    for service in ["gdm-password", "gdm-autologin", "sddm", "lightdm", "greetd"] {
        let ends = vec![closed(AT + 9.0, service), target(AT + 8.0, 1000)];
        let own = vec![line(AT - 500.0, "hello")];
        let d = run(
            "kwin_wayland",
            vec![],
            Lines {
                own,
                ends,
                ..Lines::default()
            },
        );
        let by: Vec<Witness> = d.ended.iter().map(|e| e.by).collect();
        assert_eq!(by, [Witness::Target, Witness::Login], "{service}");
    }
    // Started from a console: only logind tells, and only of this session.
    let gone = |n| Line {
        id: SESSION_GONE.into(),
        ..line(AT + AFTERMATH, &format!("Removed session {n}."))
    };
    let own = || {
        vec![Line {
            unit: "session-7.scope".into(),
            ..line(AT - 5.0, "hello")
        }]
    };
    let d = run(
        "sway",
        vec![],
        Lines {
            own: own(),
            ends: vec![gone("7")],
            ..Lines::default()
        },
    );
    assert_eq!(d.ended[0].by, Witness::Seat);
    let d = run(
        "sway",
        vec![],
        Lines {
            own: own(),
            ends: vec![gone("8")],
            ..Lines::default()
        },
    );
    assert!(d.ended.is_empty());
}

#[test]
fn a_crash_while_logging_out_did_not_end_the_session() {
    let own = vec![line(AT - 500.0, "hello")];
    let ends = vec![target(AT - 3.0, 1000), closed(AT + 1.0, "gdm-password")];
    let d = run(
        "gnome-shell",
        vec![unit(AT + 1.0, "demo.service", 1000)],
        Lines {
            own,
            ends,
            ..Lines::default()
        },
    );
    assert!(d.closing && d.ended.is_empty() && d.units.is_empty());
}

#[test]
fn services_fall_with_the_screen_only_where_something_ties_them() {
    let failing = || {
        vec![
            unit(AT + 8.0, "portal.service", 1000),
            unit(AT + 8.1, "shell.service", 1000),
            unit(AT + 8.2, "other.service", 1000),
            unit(AT + 8.3, "backup.service", 0),
            unit(AT + 8.4, "greeter.service", 60578),
            unit(AT + AFTERMATH + 1.0, "late.service", 1000),
        ]
    };
    let own = || vec![words(AT - 500.0, "shell.service", "hello")];
    let told = || {
        vec![words(
            AT + 7.9,
            "portal.service",
            "Lost connection to Wayland compositor.",
        )]
    };
    let names = |d: &Desktop| -> Vec<(String, Tie)> {
        d.units.iter().map(|u| (u.unit.clone(), u.tie)).collect()
    };
    // The session did not end: nearness alone ties nothing.
    let d = run(
        "gnome-shell",
        failing(),
        Lines {
            own: own(),
            words: told(),
            ends: vec![],
        },
    );
    let sure = vec![
        ("portal.service".to_string(), Tie::Words),
        ("shell.service".to_string(), Tie::Own),
    ];
    assert_eq!(names(&d), sure);
    let d = run(
        "gnome-shell",
        failing(),
        Lines {
            own: own(),
            words: told(),
            ends: vec![target(AT + 8.0, 1000)],
        },
    );
    let mut all = sure.clone();
    all.push(("other.service".into(), Tie::Session));
    assert_eq!(names(&d), all);
    // A panel takes nothing with it.
    let d = run(
        "plasmashell",
        failing(),
        Lines {
            own: own(),
            words: told(),
            ends: vec![],
        },
    );
    assert!(d.units.is_empty());
}

#[test]
fn only_the_same_process_tells_what_came_before() {
    let busy = "Failed to reopen '/dev/dri/card1': EBUSY";
    let other = Line {
        pid: 41002,
        ..line(AT - 50.0, busy)
    };
    let d = run(
        "gnome-shell",
        vec![],
        Lines {
            own: vec![other],
            ..Lines::default()
        },
    );
    assert_eq!(d.omens, 0);
    let own = (0..5)
        .map(|i| line(AT - 500.0 + f64::from(i), busy))
        .collect();
    let d = run(
        "gnome-shell",
        vec![],
        Lines {
            own,
            ..Lines::default()
        },
    );
    assert_eq!((d.omens, d.before.len()), (5, OMENS));
    assert_eq!(d.before[0].card, Some(1));
}

#[test]
fn records_of_the_journal_are_read_with_their_fields() {
    let text = format!(
        "__REALTIME_TIMESTAMP=1000500000\n_BOOT_ID={BOOT}\n_PID=7\n_UID=1000\n_SYSTEMD_UNIT=user@1000.service\n_SYSTEMD_USER_UNIT=a.service\nMESSAGE=x\n\n"
    );
    let l = &parse(&text)[0];
    assert_eq!((l.at, l.pid, l.uid), (1000.5, 7, Some(1000)));
    assert_eq!((l.user_unit.as_str(), l.text.as_str()), ("a.service", "x"));
}
