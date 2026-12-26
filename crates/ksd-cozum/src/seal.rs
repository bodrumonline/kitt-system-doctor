//! Marks that tie a report to one computer without telling which one it is.
//!
//! Every mark is an HMAC keyed with a secret of the computer over a random
//! number of the report. Only that computer can recognise it, and the marks of
//! two reports have nothing in common, so nobody can tell from them that two
//! reports come from the same place.

use crate::json::{Value, map};
use crate::sha::{hex, hmac};

/// What the marks are made with; never written to a file.
#[derive(Clone, Default)]
pub struct Secrets {
    /// Stays the same as long as the system is installed.
    pub computer: String,
    /// New after every start of the computer.
    pub boot: String,
}

/// Where and when a report was made. A plan repeats it word by word.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Origin {
    /// Random, new for every report.
    pub report: String,
    pub created: u64,
    pub computer: String,
    pub boot: String,
}

impl Origin {
    pub fn new(secrets: &Secrets, random: [u8; 16], created: u64) -> Self {
        let mut o = Self {
            report: hex(&random),
            created,
            ..Self::default()
        };
        o.computer = o.mark(secrets, "computer", "", 16);
        o.boot = o.mark(secrets, "boot", &secrets.boot, 16);
        o
    }

    fn mark(&self, secrets: &Secrets, what: &str, text: &str, bytes: usize) -> String {
        // The parts cannot run into each other: none of the first three holds
        // the separator.
        let all = format!("{what}\n{}\n{}\n{text}", self.report, self.created);
        hex(&hmac(secrets.computer.as_bytes(), all.as_bytes())[..bytes])
    }

    /// The report was made here, and neither its number nor its time were
    /// changed since.
    pub fn is_here(&self, secrets: &Secrets) -> bool {
        !secrets.computer.is_empty() && self.computer == self.mark(secrets, "computer", "", 16)
    }

    pub fn is_same_boot(&self, secrets: &Secrets) -> bool {
        self.boot == self.mark(secrets, "boot", &secrets.boot, 16)
    }

    /// Name of a target in this report. `what` has everything that makes it
    /// that very target, for a process also when it was started.
    pub fn target(&self, secrets: &Secrets, kind: Kind, what: &str) -> String {
        let what = match kind {
            // Addresses are handed out anew at every start, like numbers of processes.
            Kind::Process | Kind::Pci => format!("{}\n{what}", secrets.boot),
            _ => what.to_string(),
        };
        format!("{}-{}", kind.id(), self.mark(secrets, kind.id(), &what, 8))
    }

    pub fn value(&self) -> Value {
        map([
            ("report", self.report.as_str().into()),
            ("created_unix", (self.created as f64).into()),
            ("computer", self.computer.as_str().into()),
            ("boot", self.boot.as_str().into()),
        ])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Process,
    Service,
    /// A program started at login that is no service.
    Startup,
    Wifi,
    /// A device on the PCI bus, at its address since this start.
    Pci,
}

impl Kind {
    pub const ALL: [Kind; 5] = [
        Kind::Process,
        Kind::Service,
        Kind::Startup,
        Kind::Wifi,
        Kind::Pci,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Kind::Process => "process",
            Kind::Service => "service",
            Kind::Startup => "startup",
            Kind::Wifi => "wifi",
            Kind::Pci => "pci",
        }
    }

    /// Kind of the target with this name.
    pub fn of(target: &str) -> Option<Self> {
        let (kind, mark) = target.rsplit_once('-')?;
        let sane = mark.len() == 16 && mark.bytes().all(|b| b"0123456789abcdef".contains(&b));
        Self::ALL.into_iter().find(|k| sane && k.id() == kind)
    }
}

/// Something a plan may name, as a report lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub id: String,
    pub kind: Kind,
    pub name: String,
    pub detail: String,
    pub pid: Option<u32>,
    /// Actions of the catalog that can be asked for here.
    pub actions: Vec<&'static str>,
}

#[cfg(test)]
#[path = "seal_tests.rs"]
mod tests;
