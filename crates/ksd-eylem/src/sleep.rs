//! Whether one PCI device may sleep while the computer runs. The kernel keeps
//! the setting until the computer restarts; nothing is written to a file that
//! would bring it back.

use std::path::Path;
use std::sync::atomic::AtomicBool;

use crate::admin::{self, Failure};

const SHELL: &str = "/bin/sh";

/// Runs as administrator, so it holds nothing but these fixed words. It enters
/// the folder of the device first: from there on another device that takes over
/// the address meanwhile cannot be meant.
const SCRIPT: &str = "cd \"$1\" && read -r v <vendor && read -r d <device || exit 1; \
[ \"$v $d\" = \"$2 $3\" ] || { echo \"another device is at this address now\" >&2; exit 1; }; \
echo \"$4\" >power/control";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    bdf: String,
    vendor: u16,
    device: u16,
    may_sleep: bool,
}

/// `0000:0f:00.0`
fn is_address(s: &str) -> bool {
    let shape = b"xxxx:xx:xx.x";
    s.len() == shape.len()
        && s.bytes().zip(shape).all(|(c, like)| match like {
            b'x' => c.is_ascii_digit() || (b'a'..=b'f').contains(&c),
            _ => c == *like,
        })
}

impl Request {
    /// `None` for anything that is not the plain address of a PCI device.
    pub fn new(bdf: &str, vendor: u16, device: u16, may_sleep: bool) -> Option<Self> {
        is_address(bdf).then(|| Self {
            bdf: bdf.into(),
            vendor,
            device,
            may_sleep,
        })
    }

    fn args(&self, bus: &Path) -> Vec<String> {
        vec![
            "-c".into(),
            SCRIPT.into(),
            "sh".into(),
            bus.join(&self.bdf).display().to_string(),
            format!("{:#06x}", self.vendor),
            format!("{:#06x}", self.device),
            word(self.may_sleep).into(),
        ]
    }

    /// As it will be run, for the user to read first.
    pub fn command_line(&self) -> String {
        format!("pkexec {}", admin::shown(SHELL, &self.args(bus())))
    }

    /// Blocks until the device answers; one that is woken by this may take long.
    pub fn run(&self, stop: &AtomicBool) -> Result<(), Failure> {
        admin::run(SHELL, &self.args(bus()), stop).map(|_| ())
    }
}

/// The kernel's own words.
pub fn word(may_sleep: bool) -> &'static str {
    if may_sleep { "auto" } else { "on" }
}

fn bus() -> &'static Path {
    Path::new("/sys/bus/pci/devices")
}

#[cfg(test)]
#[path = "sleep_tests.rs"]
mod tests;
