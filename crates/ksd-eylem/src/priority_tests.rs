use std::process::{Child, Command};

use ksd_olcum::processes::start_ticks;

use super::*;

struct Own(Child);

impl Drop for Own {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn sleeper() -> (Own, ProcId) {
    let child = Own(Command::new("sleep").arg("30").spawn().unwrap());
    let pid = child.0.id();
    let id = ProcId {
        pid,
        start_ticks: start_ticks(pid).unwrap(),
    };
    (child, id)
}

#[test]
fn a_process_is_changed_and_put_back() {
    let (_own, id) = sleeper();
    let before = read(id).unwrap();
    assert_eq!(before.len(), 1);
    for v in [LOW, IDLE] {
        change(id, |_| v).unwrap();
        assert!(read(id).unwrap().values().all(|x| *x == v));
    }
    change(id, |t| before[&t]).unwrap();
    assert_eq!(read(id).unwrap(), before);
}

#[test]
fn a_reused_pid_is_not_touched() {
    let (_own, id) = sleeper();
    let before = read(id).unwrap();
    let earlier = ProcId {
        start_ticks: id.start_ticks - 1,
        ..id
    };
    assert!(read(earlier).is_err());
    assert!(change(earlier, |_| IDLE).is_err());
    assert_eq!(read(id).unwrap(), before);
}
