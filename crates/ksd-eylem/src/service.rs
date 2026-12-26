//! Changes to one systemd unit. A [`Request`] can be shown in full before it
//! is run, so the user approves exactly the command that will be executed.

use std::sync::atomic::AtomicBool;

use ksd_olcum::services::ServiceScope;
pub use ksd_olcum::services::critical;

use crate::admin::{self, Failure};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Start,
    Stop,
    Restart,
    /// Only for the next login or boot; nothing is started or stopped now.
    Enable,
    Disable,
    /// Until the next restart of the machine. `MemoryHigh` slows a program
    /// down at the limit instead of ending it.
    Limit {
        cpu_pct: Option<u32>,
        memory_high: Option<u64>,
    },
    Unlimit,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub name: String,
    pub scope: ServiceScope,
    pub action: Action,
}

impl Request {
    fn args(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut add = |s: &str| out.push(s.to_string());
        if self.scope == ServiceScope::User {
            add("--user");
        }
        let verb = match self.action {
            Action::Start => "start",
            Action::Stop => "stop",
            Action::Restart => "restart",
            Action::Enable => "enable",
            Action::Disable => "disable",
            Action::Limit { .. } | Action::Unlimit => "set-property",
        };
        add(verb);
        if verb == "set-property" {
            add("--runtime");
        }
        add("--");
        add(&self.name);
        match self.action {
            Action::Limit {
                cpu_pct,
                memory_high,
            } => {
                if let Some(p) = cpu_pct {
                    add(&format!("CPUQuota={p}%"));
                }
                if let Some(m) = memory_high {
                    add(&format!("MemoryHigh={m}"));
                }
            }
            Action::Unlimit => {
                add("CPUQuota=");
                add("MemoryHigh=infinity");
            }
            _ => {}
        }
        out
    }

    /// The command as the user could type it.
    pub fn command_line(&self) -> String {
        admin::shown("systemctl", &self.args())
    }

    /// Blocks until systemd has finished, and for units of the system also
    /// while the desktop asks for the administrator's password.
    pub fn run(&self) -> Result<(), String> {
        let never = AtomicBool::new(false);
        systemctl(&self.args(), &never).map_err(|f| match f {
            Failure::Declined | Failure::Cancelled => "Access denied".into(),
            Failure::Late => "Method call timed out".into(),
            Failure::Missing => "systemctl: not found".into(),
            Failure::Other(why) => why,
        })
    }

    /// The same, but tells a refused password apart and can be stopped while
    /// it is asked for.
    pub fn run_until(&self, stop: &AtomicBool) -> Result<(), Failure> {
        systemctl(&self.args(), stop)
    }
}

/// Settings of a unit until the computer restarts, each with the value systemd
/// takes; an empty one means the default.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub name: String,
    pub scope: ServiceScope,
    pub values: Vec<(Property, String)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Property {
    CpuWeight,
    CpuQuota,
    MemoryHigh,
}

impl Property {
    pub const ALL: [Property; 3] = [
        Property::CpuWeight,
        Property::CpuQuota,
        Property::MemoryHigh,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Property::CpuWeight => "CPUWeight",
            Property::CpuQuota => "CPUQuota",
            Property::MemoryHigh => "MemoryHigh",
        }
    }
}

impl Settings {
    fn args(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.scope == ServiceScope::User {
            out.push("--user".to_string());
        }
        out.extend(["set-property", "--runtime", "--"].map(String::from));
        out.push(self.name.clone());
        let values = self.values.iter().map(|(p, v)| format!("{}={v}", p.id()));
        out.extend(values);
        out
    }

    pub fn command_line(&self) -> String {
        admin::shown("systemctl", &self.args())
    }

    pub fn run_until(&self, stop: &AtomicBool) -> Result<(), Failure> {
        systemctl(&self.args(), stop)
    }
}

/// Takes back an order systemd has not carried out yet. Asks for no password.
pub fn cancel(job: &str, scope: &ServiceScope) {
    let mut args = vec!["--no-ask-password", "cancel", "--", job];
    if *scope == ServiceScope::User {
        args.insert(0, "--user");
    }
    let args: Vec<String> = args.into_iter().map(String::from).collect();
    let _ = systemctl(&args, &AtomicBool::new(false));
}

fn systemctl(args: &[String], stop: &AtomicBool) -> Result<(), Failure> {
    let done = admin::wait_for("systemctl", args, stop)?;
    match done.code {
        Some(0) => Ok(()),
        _ => Err(why(done.err)),
    }
}

fn why(err: String) -> Failure {
    let refused = [
        "Access denied",
        "Interactive authentication required",
        "Not authorized",
        "Permission denied",
    ];
    if refused.iter().any(|r| err.contains(r)) {
        Failure::Declined
    } else if err.contains("Method call timed out") {
        Failure::Late
    } else {
        Failure::Other(err)
    }
}

#[cfg(test)]
#[path = "service_tests.rs"]
mod tests;
