//! Explains why the machine is slow. [`observe::observe`] collects evidence
//! for a few seconds, [`diagnose`] applies rules to it. No model, no network
//! service, and nothing here changes the system.

pub mod chain;
pub mod crash;
pub mod evidence;
pub mod faults;
pub mod finding;
pub mod incidents;
pub mod observe;
pub mod remedy;
mod rules;
pub mod setup;
pub mod text;

pub use evidence::{Evidence, SpeedTest, Symptom};
pub use finding::{Certainty, Finding, Report, Severity};
pub use observe::{Options, observe};
pub use rules::diagnose;

#[cfg(test)]
#[path = "cases_tests.rs"]
mod cases_tests;
