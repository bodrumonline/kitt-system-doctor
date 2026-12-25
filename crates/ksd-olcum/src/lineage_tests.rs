use super::*;

fn p(pid: u32, parent: u32, mem: u64) -> ProcInfo {
    ProcInfo {
        pid,
        parent: (parent > 0).then_some(parent),
        mem_bytes: mem,
        ..ProcInfo::default()
    }
}

fn shape(procs: &[ProcInfo]) -> Vec<(u32, usize)> {
    tree(procs, |a, b| a.mem_bytes.cmp(&b.mem_bytes))
        .into_iter()
        .map(|(i, d)| (procs[i].pid, d))
        .collect()
}

#[test]
fn children_follow_their_parent_in_the_given_order() {
    let procs = [p(1, 0, 5), p(3, 1, 9), p(2, 1, 1), p(4, 2, 1), p(5, 0, 1)];
    assert_eq!(shape(&procs), [(5, 0), (1, 0), (2, 1), (4, 2), (3, 1)]);
}

#[test]
fn a_process_without_a_visible_parent_is_a_root() {
    assert_eq!(shape(&[p(7, 99, 1), p(8, 7, 1)]), [(7, 0), (8, 1)]);
}

#[test]
fn ancestors_start_at_the_top_and_survive_a_loop() {
    let pids = |v: Vec<&ProcInfo>| v.iter().map(|p| p.pid).collect::<Vec<_>>();
    assert_eq!(
        pids(ancestors(&[p(1, 0, 0), p(2, 1, 0), p(3, 2, 0)], 3)),
        [1, 2, 3]
    );
    assert_eq!(pids(ancestors(&[p(1, 2, 0), p(2, 1, 0)], 1)), [2, 1]);
}

#[test]
fn the_innermost_unit_and_its_manager_are_found() {
    let user = "0::/user.slice/user-1000.slice/user@1000.service/app.slice/app-gnome-foo-12.scope";
    assert_eq!(unit_in(user), Some(("app-gnome-foo-12.scope".into(), true)));
    assert_eq!(
        unit_in("0::/system.slice/cron.service"),
        Some(("cron.service".into(), false))
    );
    // A login session is kept by the system manager.
    assert_eq!(
        unit_in("0::/user.slice/user-1000.slice/session-2.scope"),
        Some(("session-2.scope".into(), false))
    );
    assert_eq!(
        unit_in("0::/user.slice/user-1000.slice/user@1000.service/init.scope"),
        Some(("init.scope".into(), true))
    );
    assert_eq!(unit_in("0::/"), None);
}

#[test]
fn a_parent_counts_what_its_children_use() {
    let s = sums(&[p(1, 0, 1), p(2, 1, 10), p(3, 2, 100), p(4, 0, 5)], |p| {
        p.mem_bytes as f64
    });
    assert_eq!([s[&1], s[&2], s[&3], s[&4]], [111.0, 110.0, 100.0, 5.0]);
}
