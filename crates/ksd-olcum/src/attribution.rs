//! Optional per-process attribution for the Performance graphs.
//!
//! When enabled, the sampler captures — for each history sample — the few
//! heaviest processes per resource (CPU / RAM / disk), so hovering a point on a
//! graph can answer "who was responsible at that moment". This is deliberately
//! self-contained and gated behind a setting: when the feature is off, none of
//! this runs and the core sampler keeps its lean per-tick cost.
//!
//! This lives only in the in-memory history; nothing is written to disk.

use crate::processes::ProcInfo;

/// How many heaviest processes we keep per resource, per sample.
pub const TOP_N: usize = 5;

/// One process's share of a single resource at one sample. `value` is the
/// quantity we rank by, its unit depending on the list: CPU and RAM are
/// percentages, disk is bytes/sec. `bytes` carries the absolute size when one
/// is meaningful (RAM: resident memory) so the UI can show e.g. "1.2 GB (5%)";
/// it is 0 for CPU and disk where no absolute size applies.
#[derive(Clone)]
pub struct ProcShare {
    pub pid: u32,
    pub name: String,
    pub value: f32,
    pub bytes: u64,
}

/// Top-N heaviest processes per resource captured for one history sample.
/// An empty vector means nothing was using that resource at the time (or that
/// attribution was off when the sample was taken).
#[derive(Clone, Default)]
pub struct Attribution {
    pub cpu: Vec<ProcShare>,
    pub ram: Vec<ProcShare>,
    pub disk: Vec<ProcShare>,
    /// TCP bytes/sec on the link (receive + send); see [`super::network`].
    pub net: Vec<ProcShare>,
    /// Per-process GPU utilization (%). Filled separately by
    /// [`super::gpu_attribution`] since it needs vendor-specific, stateful
    /// sources; empty when no GPU source is available.
    pub gpu: Vec<ProcShare>,
    /// Estimated per-process battery drain (W). Linux has no per-process
    /// energy accounting, so this scales the measured discharge rate by each
    /// process's CPU share (see [`estimate_battery`]). Empty unless the
    /// battery was discharging when the sample was taken.
    pub battery: Vec<ProcShare>,
}

/// Top-N per resource from a process scan. Names are captured here, so a
/// process that later exits still shows up in the sample that recorded it.
/// Processes whose usage could not be measured are left out, not ranked as 0.
pub fn collect(procs: &[ProcInfo], ram_total: u64) -> Attribution {
    let share = |p: &ProcInfo, value: f32, bytes: u64| ProcShare {
        pid: p.pid,
        name: p.name.clone(),
        value,
        bytes,
    };
    let ram_pct = |bytes: u64| match ram_total {
        0 => 0.0,
        t => bytes as f32 / t as f32 * 100.0,
    };
    Attribution {
        cpu: top_n(
            procs
                .iter()
                .filter_map(|p| Some(share(p, p.cpu_pct.get()?, 0)))
                .collect(),
        ),
        ram: top_n(
            procs
                .iter()
                .map(|p| share(p, ram_pct(p.mem_bytes), p.mem_bytes))
                .collect(),
        ),
        disk: top_n(
            procs
                .iter()
                .filter_map(|p| {
                    let bps = p.disk_read_bps.get()? + p.disk_write_bps.get()?;
                    Some(share(p, bps as f32, 0))
                })
                .collect(),
        ),
        net: top_n(
            procs
                .iter()
                .filter_map(|p| {
                    let bps = p.net_rx_bps.get()? + p.net_tx_bps.get()?;
                    Some(share(p, bps as f32, 0))
                })
                .collect(),
        ),
        // GPU and battery need other sources; the sampler fills them.
        gpu: Vec::new(),
        battery: Vec::new(),
    }
}

/// Estimate per-process battery drain by scaling the measured discharge rate
/// by each process's CPU share. A deliberate approximation: it spreads the
/// whole system draw (display, radios, idle floor) proportionally to CPU
/// activity, the same heuristic Windows' task manager uses. The CPU list is
/// already top-N sorted, and watts scale monotonically with CPU share, so the
/// ranking carries over as-is.
pub fn estimate_battery(cpu: &[ProcShare], drain_w: f32) -> Vec<ProcShare> {
    if drain_w <= 0.0 {
        return Vec::new();
    }
    cpu.iter()
        .map(|s| ProcShare {
            pid: s.pid,
            name: s.name.clone(),
            value: drain_w * s.value / 100.0,
            bytes: 0,
        })
        .collect()
}

/// Keep the `TOP_N` highest-value shares, descending. Every process is a
/// candidate, so on any real system this always yields a full `TOP_N` rows
/// (a future threshold setting could prune low contributors here instead).
fn top_n(mut v: Vec<ProcShare>) -> Vec<ProcShare> {
    v.sort_unstable_by(|a, b| {
        b.value
            .partial_cmp(&a.value)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    v.truncate(TOP_N);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn share(pid: u32, value: f32) -> ProcShare {
        ProcShare {
            pid,
            name: format!("p{pid}"),
            value,
            bytes: 0,
        }
    }

    #[test]
    fn top_n_keeps_highest_descending() {
        let v = vec![
            share(1, 3.0),
            share(2, 10.0),
            share(3, 1.0),
            share(4, 7.0),
            share(5, 5.0),
            share(6, 9.0),
        ];
        let out = top_n(v);
        assert_eq!(out.len(), TOP_N);
        let values: Vec<f32> = out.iter().map(|s| s.value).collect();
        assert_eq!(values, vec![10.0, 9.0, 7.0, 5.0, 3.0]);
    }

    #[test]
    fn top_n_shorter_than_cap_is_left_sorted() {
        let out = top_n(vec![share(1, 2.0), share(2, 8.0)]);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].value, 8.0);
        assert_eq!(out[1].value, 2.0);
    }

    #[test]
    fn estimate_battery_scales_cpu_shares_by_drain() {
        let cpu = vec![share(1, 50.0), share(2, 10.0)];
        let out = estimate_battery(&cpu, 8.0);
        assert_eq!(out.len(), 2);
        assert!((out[0].value - 4.0).abs() < 1e-6);
        assert!((out[1].value - 0.8).abs() < 1e-6);
        assert!(estimate_battery(&cpu, 0.0).is_empty());
    }

    #[test]
    fn top_n_handles_nan_without_panicking() {
        // partial_cmp returns None for NaN; the fallback ordering must keep
        // sort_unstable_by from panicking on a bad comparator.
        let out = top_n(vec![share(1, f32::NAN), share(2, 4.0), share(3, 1.0)]);
        assert_eq!(out.len(), 3);
    }
}
