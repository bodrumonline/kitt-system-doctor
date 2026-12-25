use std::io;
use std::path::PathBuf;

const APP_DIR: &str = "kitt-system-doctor";

pub fn config_dir() -> io::Result<PathBuf> {
    app_dir("XDG_CONFIG_HOME", ".config")
}

pub fn cache_dir() -> io::Result<PathBuf> {
    app_dir("XDG_CACHE_HOME", ".cache")
}

fn app_dir(xdg_var: &str, home_fallback: &str) -> io::Result<PathBuf> {
    let base = std::env::var_os(xdg_var)
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(home_fallback)))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("no HOME or {xdg_var}")))?;
    let dir = base.join(APP_DIR);
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}
