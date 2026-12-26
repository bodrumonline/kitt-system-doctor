//! Who started whom.

use std::collections::{HashMap, HashSet};

use crate::cgroup;
use crate::processes::ProcInfo;

/// Indexes into `procs` with their depth, every parent before its children.
/// `order` decides between siblings.
pub fn tree(
    procs: &[ProcInfo],
    order: impl Fn(&ProcInfo, &ProcInfo) -> std::cmp::Ordering,
) -> Vec<(usize, usize)> {
    let known: HashSet<u32> = procs.iter().map(|p| p.pid).collect();
    let mut children: HashMap<u32, Vec<usize>> = HashMap::new();
    let mut open = Vec::new();
    for (i, p) in procs.iter().enumerate() {
        // The parent may have ended between two reads of the table.
        match p.parent.filter(|q| known.contains(q) && *q != p.pid) {
            Some(q) => children.entry(q).or_default().push(i),
            None => open.push(i),
        }
    }
    let sort = |v: &mut Vec<usize>| v.sort_by(|a, b| order(&procs[*b], &procs[*a]));
    sort(&mut open);
    let mut stack: Vec<(usize, usize)> = open.into_iter().map(|i| (i, 0)).collect();
    let mut out = Vec::with_capacity(procs.len());
    while let Some((i, depth)) = stack.pop() {
        out.push((i, depth));
        if let Some(mut c) = children.remove(&procs[i].pid) {
            sort(&mut c);
            stack.extend(c.into_iter().map(|i| (i, depth + 1)));
        }
    }
    out
}

/// `value` of every process plus everything below it, by PID.
pub fn sums(procs: &[ProcInfo], value: impl Fn(&ProcInfo) -> f64) -> HashMap<u32, f64> {
    let parents: HashMap<u32, Option<u32>> = procs.iter().map(|p| (p.pid, p.parent)).collect();
    let mut out = HashMap::with_capacity(procs.len());
    for p in procs {
        let (v, mut at, mut steps) = (value(p), Some(p.pid), 0);
        // The table is not read at one instant, so a loop is possible.
        while let Some(pid) = at.filter(|_| steps < 64)
            && let Some(parent) = parents.get(&pid)
        {
            *out.entry(pid).or_insert(0.0) += v;
            at = *parent;
            steps += 1;
        }
    }
    out
}

/// The process and everything above it, oldest ancestor first.
pub fn ancestors(procs: &[ProcInfo], pid: u32) -> Vec<&ProcInfo> {
    let mut out: Vec<&ProcInfo> = Vec::new();
    let mut at = Some(pid);
    while let Some(pid) = at
        && let Some(p) = procs.iter().find(|p| p.pid == pid)
        && !out.iter().any(|q| q.pid == pid)
    {
        out.push(p);
        at = p.parent;
    }
    out.reverse();
    out
}

/// The systemd unit a process runs in, and whether it belongs to the user's
/// own service manager.
pub fn unit_of(pid: u32) -> Option<(String, bool)> {
    unit_in(&cgroup_of(pid)?)
}

/// Where the kernel keeps account of a process.
pub fn cgroup_of(pid: u32) -> Option<String> {
    let text = std::fs::read_to_string(format!("/proc/{pid}/cgroup")).ok()?;
    let line = text.lines().next()?;
    Some(line[line.find('/')?..].to_string())
}

fn unit_in(line: &str) -> Option<(String, bool)> {
    let path = &line[line.find('/')?..];
    let unit = cgroup::unit(path).filter(|u| !u.starts_with("user@"))?;
    Some((unit.to_string(), path.contains("/user@")))
}

#[cfg(test)]
#[path = "lineage_tests.rs"]
mod tests;
