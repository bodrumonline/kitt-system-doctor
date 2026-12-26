use std::process::Command;

use super::*;

fn shown(scope: ServiceScope, action: Action) -> String {
    Request {
        name: "a.service".into(),
        scope,
        action,
    }
    .command_line()
}

#[test]
fn the_shown_command_is_the_executed_one() {
    let (user, system) = (ServiceScope::User, ServiceScope::System);
    assert_eq!(
        shown(user, Action::Stop),
        "systemctl --user stop -- a.service"
    );
    assert_eq!(
        shown(system.clone(), Action::Disable),
        "systemctl disable -- a.service"
    );
    let limit = Action::Limit {
        cpu_pct: Some(50),
        memory_high: Some(1 << 30),
    };
    assert_eq!(
        shown(system.clone(), limit),
        "systemctl set-property --runtime -- a.service CPUQuota=50% MemoryHigh=1073741824"
    );
    assert_eq!(
        shown(system, Action::Unlimit),
        "systemctl set-property --runtime -- a.service CPUQuota= MemoryHigh=infinity"
    );
}

#[test]
fn unusual_names_are_quoted_and_never_become_options() {
    let r = Request {
        name: "--now x\\x2d.service".into(),
        scope: ServiceScope::System,
        action: Action::Stop,
    };
    assert_eq!(r.command_line(), "systemctl stop -- '--now x\\x2d.service'");
}

#[test]
fn units_the_session_needs_are_known() {
    for n in [
        "dbus.service",
        "user@1000.service",
        "NetworkManager.service",
        "systemd-logind.service",
        "org.gnome.Shell@wayland.service",
        "plasma-kwin_wayland.service",
        "greetd.service",
        "iwd.service",
        "connman.service",
        "networking.service",
        "graphical-session.target",
    ] {
        assert!(critical(n), "{n}");
    }
    for n in [
        "cups.service",
        "backup.timer",
        "docker.service",
        "user-dirs.service",
        "networkd-dispatcher.service",
        "nginx.service",
    ] {
        assert!(!critical(n), "{n}");
    }
}

/// Runs against the user's own service manager with a unit made for this test.
#[test]
#[ignore = "needs a running user service manager; run with --ignored"]
fn a_temporary_unit_is_limited_and_stopped() {
    let name = "ksd-test-eylem.service";
    let start = [
        "--user",
        "--quiet",
        "--collect",
        "--unit",
        name,
        "-p",
        "RuntimeMaxSec=30",
        "sleep",
        "30",
    ];
    assert!(
        Command::new("systemd-run")
            .args(start)
            .status()
            .unwrap()
            .success()
    );
    let run = |action| {
        Request {
            name: name.into(),
            scope: ServiceScope::User,
            action,
        }
        .run()
    };
    let detail = || ksd_olcum::service_detail::read(name, &ServiceScope::User).unwrap();
    run(Action::Limit {
        cpu_pct: Some(50),
        memory_high: Some(200 << 20),
    })
    .unwrap();
    assert_eq!(
        (detail().cpu_quota_pct, detail().memory_high),
        (Some(50.0), Some(200 << 20))
    );
    run(Action::Unlimit).unwrap();
    assert_eq!((detail().cpu_quota_pct, detail().memory_high), (None, None));
    run(Action::Stop).unwrap();
    let unit = [name.to_string()];
    assert!(ksd_olcum::service_detail::active(&unit, &ServiceScope::User).is_empty());
    assert!(
        run(Action::Start).is_err(),
        "a finished temporary unit is gone"
    );
}

/// The unit file lives in the runtime directory, so a crash of this test
/// leaves nothing that survives a restart.
#[test]
#[ignore = "needs a running user service manager; run with --ignored"]
fn a_unit_with_a_file_is_enabled_restarted_and_disabled() {
    let name = "ksd-test-acilis.service";
    let dir =
        std::path::PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap()).join("systemd/user");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(name);
    let text = "[Service]\nExecStart=/usr/bin/sleep 60\nRuntimeMaxSec=60\n[Install]\nWantedBy=default.target\n";
    std::fs::write(&file, text).unwrap();
    let run = |action| {
        Request {
            name: name.into(),
            scope: ServiceScope::User,
            action,
        }
        .run()
    };
    let show = |key: &str| {
        let out = Command::new("systemctl")
            .args(["--user", "show", "-P", key, name])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    let mut seen = Vec::new();
    for action in [
        Action::Enable,
        Action::Start,
        Action::Restart,
        Action::Disable,
        Action::Stop,
    ] {
        let done = run(action);
        seen.push((
            done,
            show("UnitFileState"),
            show("ActiveState"),
            show("MainPID"),
        ));
    }
    let _ = run(Action::Disable);
    std::fs::remove_file(&file).unwrap();
    let states: Vec<_> = seen
        .iter()
        .map(|(r, f, a, _)| (r.is_ok(), f.as_str(), a.as_str()))
        .collect();
    assert_eq!(
        states,
        [
            (true, "enabled", "inactive"),
            (true, "enabled", "active"),
            (true, "enabled", "active"),
            (true, "disabled", "active"),
            (true, "disabled", "inactive"),
        ]
    );
    assert_ne!(seen[1].3, seen[2].3, "a restart gives a new process");
}

#[test]
fn a_password_that_came_too_late_is_no_failed_job() {
    let late = "Failed to restart x.service: Method call timed out\nSee system logs";
    assert_eq!(why(late.into()), Failure::Late);
    let refused = "Failed to stop x.service: Access denied";
    assert_eq!(why(refused.into()), Failure::Declined);
    let job = "Job for x.service failed because a timeout was exceeded.";
    assert_eq!(why(job.into()), Failure::Other(job.into()));
}
