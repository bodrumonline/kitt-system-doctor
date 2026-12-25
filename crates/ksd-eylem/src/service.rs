//! Changes to one systemd unit. A [`Request`] can be shown in full before it
//! is run, so the user approves exactly the command that will be executed.

use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};

use ksd_olcum::services::ServiceScope;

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
        let quoted = self.args().into_iter().map(|a| {
            let plain = a
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.@:=%/".contains(c));
            if plain {
                a
            } else {
                format!("'{}'", a.replace('\'', "'\\''"))
            }
        });
        format!("systemctl {}", quoted.collect::<Vec<_>>().join(" "))
    }

    /// Blocks until systemd has finished, and for units of the system also
    /// while the desktop asks for the administrator's password.
    pub fn run(&self) -> Result<(), String> {
        let mut cmd = Command::new("systemctl");
        cmd.args(self.args()).stdin(Stdio::null());
        // Without the window nobody can answer a pending password question.
        // SAFETY: prctl is async-signal-safe and takes no pointers here.
        unsafe {
            cmd.pre_exec(|| {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                Ok(())
            });
        }
        match cmd.output() {
            Ok(o) if o.status.success() => Ok(()),
            Ok(o) => Err(String::from_utf8_lossy(&o.stderr).trim().to_string()),
            Err(e) => Err(e.to_string()),
        }
    }
}

/// Units the desktop, the login or the network depends on. Stopping one can
/// end the session or cut the connection.
pub fn critical(name: &str) -> bool {
    const NAMES: [&str; 14] = [
        "dbus",
        "dbus-broker",
        "gdm",
        "gdm3",
        "sddm",
        "lightdm",
        "display-manager",
        "NetworkManager",
        "wpa_supplicant",
        "polkit",
        "pipewire",
        "wireplumber",
        "gnome-session-manager",
        "tailscaled",
    ];
    let base = name.rsplit_once('.').map_or(name, |(b, _)| b);
    let base = base.split('@').next().unwrap_or(base);
    NAMES.contains(&base)
        || base == "user"
        || base == "init"
        || ["systemd-", "org.gnome.Shell", "session-"]
            .iter()
            .any(|p| base.starts_with(p))
}

#[cfg(test)]
#[path = "service_tests.rs"]
mod tests;
