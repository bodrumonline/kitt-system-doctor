use std::fs;
use std::path::{Path, PathBuf};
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
    let c = desktop_change(entry, enabled)?;
    if let Some(dir) = c.path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(&c.path, c.after)
}

/// A file of the user before and after a change.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub path: PathBuf,
    /// `None` when there is no file yet.
    pub before: Option<String>,
    pub after: String,
}

/// What switching an application on or off would write. Entries of the system
/// are not touched: a file of the user takes their place.
pub fn desktop_change(entry: &StartupEntry, enabled: bool) -> std::io::Result<Change> {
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
        // Spaces around the sign are allowed.
        let key = trimmed.split_once('=').map(|(k, _)| k.trim_end());
        if in_main && key == Some("Hidden") {
            new_lines.push(format!("Hidden={}", !enabled));
            wrote_hidden = true;
        } else if in_main && key == Some("X-GNOME-Autostart-enabled") {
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
        user_dir.join(
            entry
                .path
                .file_name()
                .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "no name"))?,
        )
    } else {
        entry.path.clone()
    };
    let mut after = new_lines.join("\n");
    if content.ends_with('\n') {
        after.push('\n');
    }
    let before = match fs::read_to_string(&target) {
        Ok(s) => Some(s),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    Ok(Change {
        path: target,
        before,
        after,
    })
}

/// Replaces the file in one step, or removes it, if it still holds `from`.
pub fn swap(path: &Path, from: Option<&str>, to: Option<&str>) -> std::io::Result<()> {
    let changed = || std::io::Error::other("the file was changed meanwhile");
    if fs::symlink_metadata(path).is_ok_and(|m| !m.is_file()) {
        return Err(std::io::Error::other("not a plain file"));
    }
    let now = match fs::read_to_string(path) {
        Ok(s) => Some(s),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    if now.as_deref() != from {
        return Err(changed());
    }
    let Some(to) = to else {
        return fs::remove_file(path);
    };
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let part = path.with_extension("ksd-part");
    fs::write(&part, to)?;
    if let Ok(m) = fs::metadata(path) {
        fs::set_permissions(&part, m.permissions())?;
    }
    fs::rename(&part, path).inspect_err(|_| {
        let _ = fs::remove_file(&part);
    })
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

#[cfg(test)]
#[path = "startup_tests.rs"]
mod tests;
