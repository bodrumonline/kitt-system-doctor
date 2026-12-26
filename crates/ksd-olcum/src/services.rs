use std::collections::HashMap;
use std::process::Command;
use std::time::Duration;

#[derive(Clone, Default, PartialEq, Debug)]
pub enum ServiceScope {
    #[default]
    System,
    User,
}

#[derive(Clone, Default)]
pub struct ServiceInfo {
    pub name: String,
    pub load: String,
    pub active: String,
    pub sub: String,
    pub description: String,
    pub scope: ServiceScope,
}

pub fn list() -> Vec<ServiceInfo> {
    let mut v = list_scope(ServiceScope::System);
    v.extend(list_scope(ServiceScope::User));
    v.sort_by(|a, b| a.name.cmp(&b.name));
    v
}

fn list_scope(scope: ServiceScope) -> Vec<ServiceInfo> {
    let mut cmd = Command::new("systemctl");
    if scope == ServiceScope::User {
        cmd.arg("--user");
    }
    cmd.args([
        "list-units",
        "--type=service",
        "--all",
        "--no-legend",
        "--plain",
        "--full",
        "--no-pager",
    ]);
    let out = match cmd.output() {
        Ok(o) if o.status.success() => o.stdout,
        _ => return Vec::new(),
    };
    let s = String::from_utf8_lossy(&out);
    let mut v = Vec::new();
    for line in s.lines() {
        let mut parts = line.split_whitespace();
        let name = parts.next().unwrap_or("").to_string();
        let load = parts.next().unwrap_or("").to_string();
        let active = parts.next().unwrap_or("").to_string();
        let sub = parts.next().unwrap_or("").to_string();
        let description = parts.collect::<Vec<_>>().join(" ");
        if name.is_empty() {
            continue;
        }
        v.push(ServiceInfo {
            name,
            load,
            active,
            sub,
            description,
            scope: scope.clone(),
        });
    }
    v
}

#[derive(Default, Clone)]
pub struct ServiceProperties {
    pub description: String,
    pub load_state: String,
    pub active_state: String,
    pub sub_state: String,
    pub fragment_path: String,
    pub drop_in_paths: Vec<String>,
    pub exec_start: String,
    pub main_pid: String,
    pub user: String,
    pub working_directory: String,
    pub unit_file_state: String,
    pub memory_current: String,
    pub tasks_current: String,
}

const SHOW_PROPERTY_NAMES: &[&str] = &[
    "Description",
    "LoadState",
    "ActiveState",
    "SubState",
    "FragmentPath",
    "DropInPaths",
    "ExecStart",
    "MainPID",
    "User",
    "WorkingDirectory",
    "UnitFileState",
    "MemoryCurrent",
    "TasksCurrent",
];

/// Fetch detailed properties for a unit via `systemctl show`. Properties not
/// reported (or set to placeholders like "[not set]") collapse to empty strings.
pub fn show_properties(name: &str, scope: &ServiceScope) -> ServiceProperties {
    let mut cmd = Command::new("systemctl");
    if scope == &ServiceScope::User {
        cmd.arg("--user");
    }
    cmd.arg("show");
    cmd.arg(name);
    for p in SHOW_PROPERTY_NAMES {
        cmd.arg(format!("--property={p}"));
    }
    let Ok(o) = cmd.output() else {
        return ServiceProperties::default();
    };
    if !o.status.success() {
        return ServiceProperties::default();
    }
    let text = String::from_utf8_lossy(&o.stdout);
    parse_show_output(&text)
}

/// Parse the `Key=Value` output of `systemctl show`. Extracted from
/// `show_properties` so the parsing logic is testable without spawning
/// `systemctl`. Unknown keys are ignored; lines without `=` are skipped.
fn parse_show_output(text: &str) -> ServiceProperties {
    let mut out = ServiceProperties::default();
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let v = v.trim().to_string();
        match k.trim() {
            "Description" => out.description = v,
            "LoadState" => out.load_state = v,
            "ActiveState" => out.active_state = v,
            "SubState" => out.sub_state = v,
            "FragmentPath" => out.fragment_path = v,
            "DropInPaths" => {
                // Space-separated list of paths.
                out.drop_in_paths = v.split_whitespace().map(str::to_string).collect();
            }
            "ExecStart" => out.exec_start = v,
            "MainPID" => out.main_pid = v,
            "User" => out.user = v,
            "WorkingDirectory" => out.working_directory = v,
            "UnitFileState" => out.unit_file_state = v,
            "MemoryCurrent" => out.memory_current = v,
            "TasksCurrent" => out.tasks_current = v,
            _ => {}
        }
    }
    out
}

/// Units the desktop, the login or the network depends on. Stopping one can
/// end the session or cut the connection.
pub fn critical(name: &str) -> bool {
    const NAMES: [&str; 45] = [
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
        // Other ways to log in, to connect and to draw the desktop.
        "greetd",
        "lxdm",
        "ly",
        "xdm",
        "emptty",
        "seatd",
        "elogind",
        "iwd",
        "connman",
        "dhcpcd",
        "networking",
        "network",
        "network-online",
        "netctl-auto",
        "ModemManager",
        "pipewire-pulse",
        "pulseaudio",
        "graphical-session",
        "graphical",
        "multi-user",
        "default",
        "basic",
        "sysinit",
        "sockets",
        "local-fs",
        "remote-fs",
        "xfce4-session",
        "cinnamon-session",
        "mate-session",
        "sway",
        "hyprland",
    ];
    let base = name.rsplit_once('.').map_or(name, |(b, _)| b);
    let base = base.split('@').next().unwrap_or(base);
    NAMES.contains(&base)
        || base == "user"
        || base == "init"
        || [
            "systemd-",
            "org.gnome.Shell",
            "session-",
            "gnome-session",
            "plasma-",
            "wayland-wm",
        ]
        .iter()
        .any(|p| base.starts_with(p))
}

/// Services that guard the computer or the privacy of the connection. A plan
/// from somewhere else must not weaken them.
pub fn protective(name: &str) -> bool {
    const PARTS: [&str; 32] = [
        "apparmor",
        "selinux",
        "audit",
        "ufw",
        "firewall",
        "nftables",
        "iptables",
        "ip6tables",
        "shorewall",
        "fail2ban",
        "crowdsec",
        "sshguard",
        "clam",
        "antivirus",
        "sophos",
        "falcon",
        "mdatp",
        "wazuh",
        "ossec",
        "usbguard",
        "aide",
        "rkhunter",
        "unattended-upgrades",
        "apt-daily",
        "dnf-automatic",
        "fwupd",
        "opensnitch",
        "portmaster",
        "mullvad",
        "openvpn",
        "wg-quick",
        "nordvpn",
    ];
    let name = name.to_ascii_lowercase();
    PARTS.iter().any(|p| name.contains(p))
}

/// `enabled`, `disabled`, `static` and so on by unit, for every unit file.
pub fn file_states(scope: &ServiceScope) -> HashMap<String, String> {
    let mut args = vec![
        "list-unit-files",
        "--type=service",
        "--no-legend",
        "--no-pager",
        "--plain",
    ];
    if *scope == ServiceScope::User {
        args.insert(0, "--user");
    }
    let text = crate::run::output("systemctl", &args, Duration::from_secs(5)).unwrap_or_default();
    let pair = |l: &str| {
        let mut w = l.split_whitespace();
        Some((w.next()?.to_string(), w.next()?.to_string()))
    };
    text.lines().filter_map(pair).collect()
}

#[cfg(test)]
#[path = "services_tests.rs"]
mod tests;
