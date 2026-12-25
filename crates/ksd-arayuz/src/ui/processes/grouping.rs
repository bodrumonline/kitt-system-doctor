use std::collections::{BTreeMap, HashSet};

use crate::monitor::processes::ProcInfo;
use crate::monitor::reading::Total;

use super::sort::SortKey;

pub(super) struct Group<'a> {
    pub(super) name: &'a str,
    pub(super) procs: Vec<&'a ProcInfo>,
    pub(super) cpu: Total,
    pub(super) mem_bytes: u64,
    pub(super) disk: Total,
    pub(super) net: Total,
}

fn cpu_total(p: &ProcInfo) -> Option<f64> {
    p.cpu_pct.get().map(f64::from)
}

pub(super) fn disk_total(p: &ProcInfo) -> Total {
    Total::of([p.disk_read_bps.get(), p.disk_write_bps.get()])
}

pub(super) fn net_total(p: &ProcInfo) -> Total {
    let t = Total::of([p.net_rx_bps.get(), p.net_tx_bps.get()]);
    Total {
        partial: t.partial || p.net_partial,
        ..t
    }
}

/// Group processes by name and roll up CPU / memory / disk totals. Keying on
/// `&str` (borrowed from `procs`) skips ~N `String` allocations per frame,
/// where N is the number of processes. The `matches` predicate filters before
/// grouping so empty groups don't appear in the result.
pub(super) fn build_groups<'a>(
    procs: &'a [ProcInfo],
    matches: &dyn Fn(&ProcInfo) -> bool,
) -> Vec<Group<'a>> {
    let mut by_name: BTreeMap<&str, Vec<&ProcInfo>> = BTreeMap::new();
    for p in procs {
        if matches(p) {
            by_name.entry(p.name.as_str()).or_default().push(p);
        }
    }
    by_name
        .into_iter()
        .map(|(name, procs)| {
            let cpu = Total::of(procs.iter().map(|p| cpu_total(p)));
            let mem_bytes = procs.iter().map(|p| p.mem_bytes).sum();
            let disk = procs.iter().map(|p| disk_total(p)).sum();
            let net = procs.iter().map(|p| net_total(p)).sum();
            Group {
                name,
                procs,
                cpu,
                mem_bytes,
                disk,
                net,
            }
        })
        .collect()
}

#[derive(Clone, Copy)]
pub(super) enum Row<'a> {
    SectionHeader(&'static str),
    GroupHeader { g: &'a Group<'a>, expanded: bool },
    Single(&'a ProcInfo),
    Child(&'a ProcInfo),
}

/// Append a section (its header plus group/process rows) to `visible`. The
/// caller partitions groups into "Apps" (launched applications, by systemd
/// cgroup or `.desktop` match) and the background section (daemons, kernel
/// threads, helpers), and sorts each independently so background processes can
/// never rank above apps.
pub(super) fn append_section<'a>(
    visible: &mut Vec<Row<'a>>,
    title: &'static str,
    groups: &'a [Group<'a>],
    filter_active: bool,
    expanded_set: &HashSet<String>,
) {
    if groups.is_empty() {
        return;
    }
    visible.push(Row::SectionHeader(title));
    for g in groups {
        if g.procs.len() == 1 {
            visible.push(Row::Single(g.procs[0]));
        } else {
            let expanded = filter_active || expanded_set.contains(g.name);
            visible.push(Row::GroupHeader { g, expanded });
            if expanded {
                for p in &g.procs {
                    visible.push(Row::Child(p));
                }
            }
        }
    }
}

fn by_total(a: Total, b: Total) -> std::cmp::Ordering {
    a.sort_key().total_cmp(&b.sort_key())
}

pub(super) fn sort_groups(groups: &mut [Group], key: SortKey, desc: bool) {
    groups.sort_by(|a, b| {
        let ord = match key {
            SortKey::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            SortKey::Pid => a
                .procs
                .iter()
                .map(|p| p.pid)
                .min()
                .cmp(&b.procs.iter().map(|p| p.pid).min()),
            SortKey::User => a
                .procs
                .first()
                .map(|p| p.user.as_str())
                .cmp(&b.procs.first().map(|p| p.user.as_str())),
            SortKey::Cpu => by_total(a.cpu, b.cpu),
            SortKey::Mem => a.mem_bytes.cmp(&b.mem_bytes),
            SortKey::Disk => by_total(a.disk, b.disk),
            SortKey::Net => by_total(a.net, b.net),
            SortKey::Status => a
                .procs
                .first()
                .map(|p| p.status.as_str())
                .cmp(&b.procs.first().map(|p| p.status.as_str())),
        };
        if desc { ord.reverse() } else { ord }
    });
}

pub(super) fn sort_children(rows: &mut [&ProcInfo], key: SortKey, desc: bool) {
    rows.sort_by(|a, b| compare(a, b, key, desc));
}

pub(super) fn compare(a: &ProcInfo, b: &ProcInfo, key: SortKey, desc: bool) -> std::cmp::Ordering {
    let ord = match key {
        SortKey::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        SortKey::Pid => a.pid.cmp(&b.pid),
        SortKey::User => a.user.cmp(&b.user),
        SortKey::Cpu => {
            let total = |p| Total::of([cpu_total(p)]);
            by_total(total(a), total(b))
        }
        SortKey::Mem => a.mem_bytes.cmp(&b.mem_bytes),
        SortKey::Disk => by_total(disk_total(a), disk_total(b)),
        SortKey::Net => by_total(net_total(a), net_total(b)),
        SortKey::Status => a.status.cmp(&b.status),
    };
    if desc { ord.reverse() } else { ord }
}

#[cfg(test)]
#[path = "grouping_tests.rs"]
mod tests;
