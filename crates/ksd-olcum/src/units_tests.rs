use super::*;

#[test]
fn reads_exact_keys() {
    let stat = "anon 96260096\nanon_thp 5\nshmem 4096\n";
    assert_eq!(field(stat, "anon"), Some(96_260_096));
    assert_eq!(field(stat, "kernel"), None);
}

#[test]
fn finds_the_program_a_scope_was_started_for() {
    let unit = |n: &str| Unit {
        name: n.into(),
        ..Default::default()
    };
    assert_eq!(
        unit("app-gnome-google\\x2dchrome-6345.scope").launched_pid(),
        Some(6345)
    );
    assert_eq!(
        unit("ptyxis-spawn-40d5dbbf-0107-4ec6-b419-814839adde14.scope").launched_pid(),
        None
    );
    assert_eq!(unit("ssh.service").launched_pid(), None);
}

#[test]
fn reads_unit_details() {
    let d = parse_details(
        "Id=yedek.service\nDescription=Artimli yedek\nTriggeredBy=yedek.timer\nUnitFileState=static\n\
         ActiveEnterTimestampMonotonic=0\nExecMainStartTimestampMonotonic=99\n\n\
         Id=ssh.service\nDescription=SSH\nTriggeredBy=\nUnitFileState=enabled\nActiveEnterTimestampMonotonic=7\n",
    );
    assert_eq!(d[0].1.triggered_by, ["yedek.timer"]);
    assert_eq!((d[0].1.enabled, d[0].1.active_since_us), (false, Some(99)));
    assert_eq!((d[1].1.enabled, d[1].1.active_since_us), (true, Some(7)));
}

#[test]
fn sees_this_process_in_a_unit() {
    let me = std::process::id();
    let units = scan();
    // Outside systemd (containers, build sandboxes) there may be no units.
    if units.iter().any(|u| u.memory.is_some()) && Path::new("/run/systemd/system").exists() {
        assert!(units.iter().any(|u| u.pids.contains(&me)));
    }
}

#[test]
fn processes_outside_the_sandbox_are_not_process_zero() {
    let mut pids = vec![0, 12, 0];
    assert!(drop_unseen(&mut pids));
    assert_eq!(pids, [12]);
    assert!(!drop_unseen(&mut pids));
}
