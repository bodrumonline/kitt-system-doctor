use std::fs;
use std::path::PathBuf;
use std::process::Command;

use ksd_olcum::startup::{StartupEntry, StartupSource};

/// Toggle an autostart entry. Returns Err for critical systemd units (cannot be disabled).
pub fn set_enabled(entry: &StartupEntry, enabled: bool) -> Result<(), String> {
    if entry.critical {
        return Err(
            "This unit is managed by systemd dependencies (static/generated) and cannot be disabled directly."
                .into(),
        );
    }
    match entry.source {
        StartupSource::UserAutostart | StartupSource::SystemAutostart => {
            set_desktop_enabled(entry, enabled).map_err(|e| e.to_string())
        }
        StartupSource::SystemdSystem | StartupSource::SystemdUser => {
            set_unit_enabled(entry, enabled)
        }
    }
}

fn set_desktop_enabled(entry: &StartupEntry, enabled: bool) -> std::io::Result<()> {
    let content = fs::read_to_string(&entry.path)?;

    let mut new_lines: Vec<String> = Vec::new();
    let mut in_main = false;
    let mut wrote_hidden = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            if in_main && !wrote_hidden {
                new_lines.push(format!("Hidden={}", !enabled));
                wrote_hidden = true;
            }
            in_main = trimmed == "[Desktop Entry]";
            new_lines.push(line.to_string());
            continue;
        }
        if in_main && trimmed.starts_with("Hidden=") {
            new_lines.push(format!("Hidden={}", !enabled));
            wrote_hidden = true;
        } else if in_main && trimmed.starts_with("X-GNOME-Autostart-enabled=") {
            new_lines.push(format!("X-GNOME-Autostart-enabled={enabled}"));
        } else {
            new_lines.push(line.to_string());
        }
    }
    if in_main && !wrote_hidden {
        new_lines.push(format!("Hidden={}", !enabled));
    }

    let target = if entry.source == StartupSource::SystemAutostart {
        let home = std::env::var("HOME")
            .map_err(|_| std::io::Error::new(std::io::ErrorKind::NotFound, "no HOME"))?;
        let user_dir = PathBuf::from(format!("{home}/.config/autostart"));
        fs::create_dir_all(&user_dir)?;
        user_dir.join(
            entry
                .path
                .file_name()
                .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "no name"))?,
        )
    } else {
        entry.path.clone()
    };
    fs::write(&target, new_lines.join("\n"))
}

fn set_unit_enabled(entry: &StartupEntry, enabled: bool) -> Result<(), String> {
    let mut cmd = Command::new("systemctl");
    if entry.source == StartupSource::SystemdUser {
        cmd.arg("--user");
    }
    cmd.args([if enabled { "enable" } else { "disable" }, &entry.exec]);
    match cmd.output() {
        Ok(o) if o.status.success() => Ok(()),
        Ok(o) => Err(String::from_utf8_lossy(&o.stderr).trim().to_string()),
        Err(e) => Err(e.to_string()),
    }
}
