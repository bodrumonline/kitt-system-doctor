use super::*;
use std::io::Read;
use std::os::unix::process::ExitStatusExt;
use std::process::{Child, Command, Stdio};

fn child() -> (Child, ProcId) {
    let c = Command::new("sleep").arg("30").spawn().unwrap();
    let id = ProcId {
        pid: c.id(),
        start_ticks: start_ticks(c.id()).unwrap(),
    };
    (c, id)
}

#[test]
fn signals_the_intended_process() {
    let (mut c, id) = child();
    signal(id, Signal::Suspend).unwrap();
    signal(id, Signal::Resume).unwrap();
    signal(id, Signal::Terminate).unwrap();
    assert_eq!(c.wait().unwrap().signal(), Some(libc::SIGTERM));
}

#[test]
fn a_reused_pid_is_left_alone() {
    let (mut c, id) = child();
    let stale = ProcId {
        start_ticks: id.start_ticks - 1,
        ..id
    };
    let e = signal(stale, Signal::Kill).unwrap_err();
    assert_eq!(e.raw_os_error(), Some(libc::ESRCH));
    assert!(c.try_wait().unwrap().is_none(), "process must survive");
    signal(id, Signal::Kill).unwrap();
    c.wait().unwrap();
}

#[test]
fn an_ended_process_is_reported() {
    let (mut c, id) = child();
    signal(id, Signal::Kill).unwrap();
    c.wait().unwrap();
    assert!(signal(id, Signal::Terminate).is_err());
}

#[test]
fn a_process_that_ignores_the_request_is_named() {
    let mut deaf = Command::new("sh")
        .args([
            "-c",
            "trap '' TERM; echo ready; while :; do sleep 0.05; done",
        ])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut ready = [0];
    deaf.stdout
        .as_mut()
        .unwrap()
        .read_exact(&mut ready)
        .unwrap();
    let deaf_id = ProcId {
        pid: deaf.id(),
        start_ticks: start_ticks(deaf.id()).unwrap(),
    };
    let (mut c, id) = child();
    for t in [deaf_id, id] {
        signal(t, Signal::Terminate).unwrap();
    }
    let patience = Duration::from_millis(300);
    // The ended child is not reaped yet: a zombie does not run any more.
    assert_eq!(still_running(&[id, deaf_id], patience).unwrap(), [deaf_id]);
    signal(deaf_id, Signal::Kill).unwrap();
    assert!(still_running(&[deaf_id], patience).unwrap().is_empty());
    deaf.wait().unwrap();
    c.wait().unwrap();
    assert!(still_running(&[id], patience).unwrap().is_empty());
}
