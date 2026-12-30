//! `amdgpu` and `radeon`. Checked against kernels 5.15 to 7.0.

use super::super::line::after;
use super::{Class, Sign, Signal, Stage, drm, program};

pub(super) fn read<'a>(driver: &str, m: &'a str) -> Option<Sign<'a>> {
    use Signal::*;
    let sign = |s| Sign::new(s, Class::GpuRing);
    let ring = |s, r: &'a str| Some(sign(s).unit(r).part(r));
    if drm::fence(m).is_some() || m.contains("VRAM is lost") {
        return None;
    }
    if m.contains("ring ") && m.contains("timeout") {
        let late = m.contains("soft recovered");
        return ring(if late { Late } else { Timeout }, after(m, "ring "));
    }
    // `radeon`: `GPU lockup (current fence id 0x… last fence id 0x… on ring 0)`
    if m.contains("GPU lockup (") {
        return ring(Timeout, after(m, "on ring "));
    }
    // One ring alone, from kernel 6.13 on.
    if let Some((head, _)) = m.split_once(" ring reset") {
        return ring(Engine(Stage::Begun), head.rsplit(' ').next().unwrap_or(""));
    }
    if m.contains("Ring ") && m.contains(" reset ") {
        let worked = m.contains("succeeded");
        let stage = if worked { Stage::Worked } else { Stage::Failed };
        return ring(Engine(stage), after(m, "Ring "));
    }
    // Since 6.11 `Process NAME pid N thread …`, before that
    // `Process information: process NAME pid N thread …`.
    if let Some((_, rest)) = m
        .split_once("rocess information: process ")
        .or_else(|| m.split_once(" Process "))
        && let Some((name, rest)) = rest.split_once(" pid ")
    {
        let pid = rest.split(' ').next().unwrap_or("");
        return program(name, pid).map(|p| sign(Detail).by(Some(p)));
    }
    if m.contains("Failed to initialize parser") {
        return Some(sign(After));
    }
    full(driver, m).map(|s| sign(Full(s)))
}

fn full(driver: &str, m: &str) -> Option<Stage> {
    if m.contains("trying to resume") {
        // `radeon` writes nothing more when it works, and a failure when not.
        let last = driver == "radeon";
        return Some(if last { Stage::Worked } else { Stage::Resuming });
    }
    if let Some((_, ret)) = m.split_once("GPU reset end with ret = ") {
        let failed = ret.starts_with('-');
        return Some(if failed { Stage::Failed } else { Stage::Going });
    }
    None
}
