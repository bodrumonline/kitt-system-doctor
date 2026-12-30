//! Faults of the graphics in words all drivers share. Each maker's module reads
//! the messages of its own drivers and knows nothing of the others; what
//! follows from them is worked out in `course` without asking who made the card.
//!
//! A new driver needs a module with a `read` and a line in [`read`] below.
//! Words nobody knows stay unknown: no module may guess what a number means.

mod amd;
mod course;
mod drm;
mod intel;
mod nvidia;

use super::line::Known;
use super::{Class, Level, Step};

pub use course::{Act, Course, Deed, Means, Resets};
pub(super) use course::{Event, Mark, events};

/// What a driver writes about one attempt to bring the card back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Begun,
    /// Belongs to an attempt, says neither that it began nor how it ended.
    Going,
    /// The chip answers again, but the driver is not done with it.
    Resuming,
    Worked,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    /// Work did not end in time.
    Timeout,
    /// The same, but the work ended after all and nothing was reset.
    Late,
    /// The card is gone.
    Lost,
    /// One ring or engine is reset; the rest of the chip goes on.
    Engine(Stage),
    /// The whole chip is reset.
    Full(Stage),
    /// The kernel's common word for a card that needed help. It does not say
    /// of what kind the help was.
    Wedged { recovered: bool },
    /// The driver says that the card works again only after a reset or restart.
    Needs,
    /// An error of the card itself, not of the work it was given.
    Trouble,
    /// An error of the work a program gave the card.
    Program,
    /// Work thrown away by a reset. Without one before it nobody knows why.
    After,
    /// Tells of an error reported before, and is a record of its own.
    Note,
    /// Belongs to a hang and adds nothing but names.
    Detail,
}

impl Signal {
    /// The card stood still.
    pub fn hangs(self) -> bool {
        matches!(self, Signal::Timeout | Signal::Late | Signal::Lost)
    }
}

/// One message of a driver.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sign<'a> {
    pub signal: Signal,
    /// The kind of fault a hang of this driver is.
    pub class: Class,
    /// Ring, engine or part of the chip; resets answer hangs of the same one.
    pub unit: &'a str,
    /// The same for the reader, where the driver names one worth showing.
    pub part: &'a str,
    /// Name and number of the program whose work it was.
    pub program: Option<(&'a str, u32)>,
}

impl<'a> Sign<'a> {
    fn new(signal: Signal, class: Class) -> Self {
        Self {
            signal,
            class,
            unit: "",
            part: "",
            program: None,
        }
    }

    fn unit(self, unit: &'a str) -> Self {
        Self { unit, ..self }
    }

    fn part(self, part: &'a str) -> Self {
        Self { part, ..self }
    }

    fn by(self, program: Option<(&'a str, u32)>) -> Self {
        Self { program, ..self }
    }

    /// The message by itself. `None`: only what came before it gives it a
    /// meaning.
    pub(super) fn known(&self) -> Option<Known<'a>> {
        use Level::*;
        let (class, level, step) = match self.signal {
            Signal::Timeout => (self.class, Serious, Step::Seen),
            Signal::Late => (self.class, Serious, Step::Recovered),
            Signal::Lost | Signal::Needs => (self.class, Serious, Step::Failed),
            Signal::Engine(s) => match s {
                Stage::Begun | Stage::Going => (self.class, Serious, Step::Detail),
                Stage::Resuming | Stage::Worked => (self.class, Serious, Step::Recovered),
                Stage::Failed => (self.class, Serious, Step::Failed),
            },
            Signal::Full(s) => match s {
                Stage::Begun | Stage::Going => (Class::GpuReset, Serious, Step::Seen),
                Stage::Resuming | Stage::Worked => (Class::GpuReset, Serious, Step::Recovered),
                Stage::Failed => (Class::GpuReset, Critical, Step::Failed),
            },
            Signal::Wedged { recovered: true } => (Class::GpuReset, Serious, Step::Recovered),
            Signal::Wedged { recovered: false } => (Class::GpuReset, Critical, Step::Failed),
            Signal::Trouble => (self.class, Serious, Step::Seen),
            Signal::Program => (self.class, Warning, Step::Seen),
            Signal::Note => (self.class, Warning, Step::Detail),
            Signal::After | Signal::Detail => return None,
        };
        Some((class, level, step, self.part))
    }
}

/// What `driver` says with `m` about a hang or a reset.
pub fn read<'a>(driver: &str, m: &'a str) -> Option<Sign<'a>> {
    let own = match driver {
        "amdgpu" | "radeon" => amd::read(driver, m),
        "i915" | "xe" => intel::read(driver, m),
        "nvidia" | "NVRM" | "nvidia-modeset" => nvidia::closed(m),
        "nouveau" => nvidia::nouveau(m),
        // Older kernels leave driver and address out here.
        "" => return intel::nameless(m),
        _ => None,
    };
    own.or_else(|| drm::read(m))
}

/// Maker of the cards a driver is for, as PCI numbers it.
pub fn vendor(driver: &str) -> Option<u16> {
    Some(match driver {
        "amdgpu" | "radeon" => 0x1002,
        "" | "i915" | "xe" => 0x8086,
        "nvidia" | "NVRM" | "nvidia-modeset" | "nouveau" => 0x10de,
        _ => return None,
    })
}

/// The message has a number of the driver this program has no meaning for.
pub fn unknown_code(m: &str) -> bool {
    nvidia::unknown_code(m)
}

/// Every other fault of the graphics: the drivers write these alike.
pub(super) fn other(m: &str) -> Option<Known<'_>> {
    drm::other(m)
}

/// `NAME[PID]` or `NAME [PID]` at the end of `m`.
fn named(m: &str) -> Option<(&str, u32)> {
    let (name, rest) = m.rsplit_once('[')?;
    program(name, rest.split_once(']')?.0)
}

fn program<'a>(name: &'a str, pid: &str) -> Option<(&'a str, u32)> {
    let name = name.trim();
    let pid = pid.trim().parse().ok().filter(|p| *p > 0)?;
    (!name.is_empty() && !name.starts_with('<')).then_some((name, pid))
}

#[cfg(test)]
#[path = "read_tests.rs"]
mod tests;
