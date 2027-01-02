//! Whether a warning of a driver did any harm. Judged by what the same start
//! wrote about the device beside it, never by the words of the warning. Where
//! that leaves a doubt, the answer is "unclear".

use super::limits::{OFTEN, PLUGGED, RELATED, SETUP};
use super::{Boot, Class, Fault, Hardware, Host, Level, Moment, Step, line, remark};

/// What was looked at. Everything here is read, nothing is concluded from the
/// kind of the message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Harm {
    /// The device took up its work in that start, as its own record says.
    pub worked: bool,
    /// One function of the device was left without a driver.
    pub partly: bool,
    /// It came only while the device was being set up.
    pub at_setup: bool,
    /// A reset, a timeout or a lost connection of the same device followed.
    pub trouble: bool,
    /// Errors the kernel counted on its link since the start. Known only for
    /// the present start.
    pub counter: Option<u64>,
}

impl Harm {
    /// All that could speak against it was looked at and does not.
    pub fn none(&self) -> bool {
        self.worked
            && !self.partly
            && self.at_setup
            && !self.trouble
            && self.counter.unwrap_or(0) == 0
    }
}

/// Classes whose words alone do not tell.
pub fn weighed(c: Class) -> bool {
    matches!(
        c,
        Class::Hid | Class::UsbSetup | Class::NvmeIdentity | Class::Display | Class::DisplayLink
    )
}

pub(super) fn weigh(all: &mut [Fault], boots: &[Boot], host: &Host) {
    let found: Vec<Option<Harm>> = (all.iter())
        .map(|f| {
            let b = boots.iter().find(|b| b.id == f.boot)?;
            (weighed(f.class) && f.peak < Level::Serious).then(|| of(f, all, b, host))
        })
        .collect();
    for (f, harm) in all.iter_mut().zip(found) {
        let Some(h) = harm else { continue };
        f.level = match f.class {
            _ if h.none() => Level::Note,
            Class::Hid if !h.worked => Level::Warning,
            // One exchange that failed can be a plug on its way in.
            Class::UsbSetup if !h.worked || f.times >= OFTEN => Level::Warning,
            Class::Hid | Class::UsbSetup | Class::NvmeIdentity => Level::Note,
            _ => f.level,
        };
        f.harm = Some(h);
    }
}

fn of(f: &Fault, all: &[Fault], b: &Boot, host: &Host) -> Harm {
    let bdf = f.hardware.as_ref().filter(|h| h.pci()).map(|h| &h.address);
    let part = f.parts.first().map_or("", String::as_str);
    let every = |ok: &dyn Fn(&Moment) -> bool| f.moments.iter().all(ok);
    let early = |m: &Moment| b.up_known() && m.up.1 <= SETUP;
    let model = remark::model(part);
    let near = |a: f64, m: &Moment| m.up.0 - PLUGGED <= a && a <= m.up.1 + PLUGGED;
    let (worked, at_setup) = match f.class {
        Class::Hid => (
            every(&|m| (b.inputs.iter()).any(|(at, id)| Some(*id) == model && near(*at, m))),
            every(&|m| {
                let plugged =
                    |s: &super::usb::Stay| Some((s.vendor, s.product)) == model && near(s.from, m);
                early(m) || b.usb.0.iter().any(plugged)
            }),
        ),
        Class::UsbSetup => (
            every(&|m| (b.usb.after(part, m.up.0)).is_some_and(|s| s.from <= m.up.1 + RELATED)),
            // An exchange that failed is a fault of the connection, however it
            // went on.
            false,
        ),
        Class::NvmeIdentity => (b.nodes.ready.contains(part), every(&early)),
        _ => (
            bdf.is_some_and(|a| b.nodes.shown.contains(a)),
            every(&early),
        ),
    };
    let same = |x: &Fault| match (&x.hardware, &f.hardware) {
        (Some(a), Some(b)) => a.address == b.address,
        _ => false,
    };
    let follows = |x: &Fault| {
        // A disk is not vouched for while the same start saw it fail at all.
        let long = f.class == Class::NvmeIdentity;
        let after =
            |m: &Moment, n: &Moment| n.up.1 >= m.up.0 && (long || n.up.0 <= m.up.1 + RELATED);
        f.moments
            .iter()
            .any(|m| x.moments.iter().any(|n| after(m, n)))
    };
    Harm {
        worked,
        partly: f.class == Class::Hid && f.raw.iter().any(|(_, m)| failed(m)),
        at_setup,
        trouble: (all.iter()).any(|x| {
            x.boot == f.boot && x.id != f.id && x.peak > Level::Note && same(x) && follows(x)
        }),
        counter: (bdf.filter(|_| b.id == host.boot)).and_then(|a| (host.errors)(a)),
    }
}

fn failed(m: &str) -> bool {
    let l = line::line(m).or_else(|| remark::read(m));
    l.is_some_and(|l| l.step == Step::Undone)
}

impl Hardware {
    pub fn pci(&self) -> bool {
        self.bus == super::Bus::Pci
    }
}

#[cfg(test)]
#[path = "harm_tests.rs"]
mod tests;
