//! The open file formats of KITT System Doctor and the engine behind the
//! Repair Center. A diagnosis (`.ksdreport`) goes out, a plan (`.ksdrepair`)
//! comes back from a person or an assistant, and what was done is written down
//! (`.ksdresult`).
//!
//! Nothing in this crate knows an operating system. What a step does is behind
//! [`engine::Machine`]; for Linux that is the crate `ksd-cozum-linux`.
//!
//! A plan is data from a stranger. It can only name actions of [`catalog`] and
//! targets a report of this computer listed, and its own words about risk are
//! shown but never believed.

#[cfg(test)]
extern crate self as ksd_cozum;

pub mod catalog;
pub mod engine;
pub mod json;
pub mod plan;
pub mod result;
pub mod schema;
#[cfg(test)]
mod schema_check;
pub mod seal;
pub mod sha;

/// Raised when a program that knows the older one would misunderstand a file.
pub const FORMAT: u32 = 1;

pub const REPORT: &str = "kitt-system-doctor-report";
pub const REPAIR: &str = "kitt-system-doctor-repair";
pub const RESULT: &str = "kitt-system-doctor-result";

/// A sentence in both languages.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Say {
    pub tr: String,
    pub en: String,
}

impl Say {
    pub fn new(tr: impl Into<String>, en: impl Into<String>) -> Self {
        Self {
            tr: tr.into(),
            en: en.into(),
        }
    }

    /// A name or a number, the same in every language.
    pub fn same(s: impl Into<String>) -> Self {
        let s = s.into();
        Self {
            tr: s.clone(),
            en: s,
        }
    }

    pub fn get(&self, turkish: bool) -> &str {
        if turkish { &self.tr } else { &self.en }
    }
}
