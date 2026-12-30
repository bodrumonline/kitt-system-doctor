use crate::monitor::sampler::{MAX_REFRESH_MS, MIN_REFRESH_MS};
use crate::theme;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Shared, lock-free settings handle. Cloning is cheap (just an Arc bump);
/// the sampler thread keeps one clone and reads it each tick, the UI thread
/// writes to it.
#[derive(Clone)]
pub struct Settings {
    refresh_ms: Arc<AtomicU64>,
    /// Whether the sampler captures per-process attribution for the Performance
    /// graphs (hover a point to see the heaviest processes). Off by default: it
    /// makes the sampler walk the full process table every tick, so the core
    /// stays lean until the user opts in. Read live by the sampler thread.
    attribution_enabled: Arc<AtomicBool>,
    /// Whether GPU monitoring runs. On NVIDIA, initializing NVML pulls in
    /// `libnvidia-ml`/`libcuda` (~20 MB resident), so this gates that init: when
    /// off at launch, NVML is never loaded and the GPU cards/graphs are hidden.
    /// Read live by the sampler thread (lazy-inits NVML when flipped on).
    gpu_enabled: Arc<AtomicBool>,
    /// Theme choice: 0 = Dark, 1 = Light, 2 = System (follows desktop colour
    /// scheme). Persisted so the choice survives restarts.
    theme: Arc<AtomicU8>,
    /// 0 = follow the system, 1 = Turkish, 2 = English.
    language: Arc<AtomicU8>,
    /// Interface scale as a percentage of the display's native scaling, applied
    /// on top of the windowing system's scale factor. Lets users enlarge the
    /// whole UI on high-DPI screens where the default feels too small.
    ui_scale_pct: Arc<AtomicU64>,
    internet: Arc<Mutex<Internet>>,
    /// Where changes are kept. `None` keeps them in memory only.
    file: Option<Arc<PathBuf>>,
}

/// What the internet line can do, in bytes per second.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Line {
    pub down: Option<f64>,
    pub up: Option<f64>,
    /// Unix time of the speed test; `None` for values the user typed.
    pub measured_at: Option<f64>,
}

#[derive(Default)]
struct Internet {
    line: Line,
    /// Another server for the speed test. Only the file can set it.
    server: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            refresh_ms: Arc::new(AtomicU64::new(DEFAULT_REFRESH_MS)),
            theme: Arc::new(AtomicU8::new(2)), // system
            language: Arc::new(AtomicU8::new(0)),
            attribution_enabled: Arc::new(AtomicBool::new(false)),
            gpu_enabled: Arc::new(AtomicBool::new(true)),
            ui_scale_pct: Arc::new(AtomicU64::new(DEFAULT_UI_SCALE_PCT)),
            internet: Arc::default(),
            file: None,
        }
    }
}

pub const DEFAULT_REFRESH_MS: u64 = 1000;

pub const DEFAULT_UI_SCALE_PCT: u64 = 100;
pub const MIN_UI_SCALE_PCT: u64 = 75;
pub const MAX_UI_SCALE_PCT: u64 = 250;

/// Curated presets surfaced as quick-pick buttons in the Settings page.
pub const REFRESH_PRESETS: &[u64] = &[250, 500, 1000, 2000, 5000, 10_000];

impl Settings {
    /// Load persisted settings from disk, falling back to defaults for any
    /// key that's missing or unparseable. Never fails: a missing or corrupt
    /// config just yields defaults.
    pub fn load() -> Self {
        match config_path() {
            Ok(path) => Self::load_from(path),
            Err(_) => Self::default(),
        }
    }

    fn load_from(path: PathBuf) -> Self {
        let mut settings = Self::default();
        if let Ok(text) = std::fs::read_to_string(&path) {
            settings.read(&text);
        }
        settings.file = Some(Arc::new(path));
        settings
    }

    fn read(&self, text: &str) {
        let settings = self;
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            match key.trim() {
                "attribution_enabled" => settings
                    .attribution_enabled
                    .store(matches!(value.trim(), "true" | "1"), Ordering::Relaxed),
                "gpu_enabled" => settings
                    .gpu_enabled
                    .store(matches!(value.trim(), "true" | "1"), Ordering::Relaxed),
                "theme" => {
                    if let Ok(n) = value.trim().parse::<u8>() {
                        settings.theme.store(n.clamp(0, 2), Ordering::Relaxed);
                    }
                }
                "language" => {
                    if let Ok(n) = value.trim().parse::<u8>() {
                        settings.language.store(n.clamp(0, 2), Ordering::Relaxed);
                    }
                }
                // Backward compat: migrate old `dark_mode` key to `theme`.
                "dark_mode" => {
                    let dark = matches!(value.trim(), "true" | "1");
                    if settings.theme.load(Ordering::Relaxed) == 2 {
                        settings
                            .theme
                            .store(if dark { 0 } else { 1 }, Ordering::Relaxed);
                    }
                }
                "refresh_ms" => {
                    if let Ok(ms) = value.trim().parse::<u64>() {
                        settings
                            .refresh_ms
                            .store(ms.clamp(MIN_REFRESH_MS, MAX_REFRESH_MS), Ordering::Relaxed);
                    }
                }
                "ui_scale_pct" => {
                    if let Ok(pct) = value.trim().parse::<u64>() {
                        settings.ui_scale_pct.store(
                            pct.clamp(MIN_UI_SCALE_PCT, MAX_UI_SCALE_PCT),
                            Ordering::Relaxed,
                        );
                    }
                }
                "line_down" => settings.internet().line.down = positive(value),
                "line_up" => settings.internet().line.up = positive(value),
                "line_measured_at" => settings.internet().line.measured_at = positive(value),
                "speed_server" => {
                    let v = value.trim();
                    settings.internet().server = (!v.is_empty()).then(|| v.to_string());
                }
                _ => {}
            }
        }
    }

    fn internet(&self) -> MutexGuard<'_, Internet> {
        // Plain values: nothing can be left half changed.
        self.internet.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn line(&self) -> Line {
        self.internet().line
    }

    pub fn set_line(&self, line: Line) {
        self.internet().line = line;
        self.save();
    }

    pub fn speed_server(&self) -> Option<String> {
        self.internet().server.clone()
    }

    pub fn refresh_ms(&self) -> u64 {
        self.refresh_ms.load(Ordering::Relaxed)
    }

    /// Set the time between two samples (clamped to a sane range) and persist it.
    pub fn set_refresh_ms(&self, ms: u64) {
        self.refresh_ms
            .store(ms.clamp(MIN_REFRESH_MS, MAX_REFRESH_MS), Ordering::Relaxed);
        self.save();
    }

    /// Get the underlying Arc so the sampler thread can read updates
    /// without going through the Settings wrapper.
    pub fn refresh_handle(&self) -> Arc<AtomicU64> {
        self.refresh_ms.clone()
    }

    /// Get the stored theme preference.
    pub fn theme(&self) -> theme::Theme {
        match self.theme.load(Ordering::Relaxed) {
            0 => theme::Theme::Dark,
            1 => theme::Theme::Light,
            _ => theme::Theme::System,
        }
    }

    /// Get the theme as its raw u8 value for passing to the Slint UI.
    pub fn theme_index(&self) -> u8 {
        self.theme.load(Ordering::Relaxed)
    }

    /// Store and apply a new theme choice. Resolves `Theme::System` via D-Bus /
    /// gsettings and updates the process-wide dark flag. Returns the resolved
    /// dark/light boolean so the caller can forward it to the Slint `Theme.dark`
    /// global.
    pub fn set_theme(&self, t: theme::Theme) -> bool {
        self.theme.store(t as u8, Ordering::Relaxed);
        let dark = theme::set_theme(t);
        self.save();
        dark
    }

    pub fn language_index(&self) -> u8 {
        self.language.load(Ordering::Relaxed)
    }

    pub fn set_language(&self, choice: u8) {
        self.language.store(choice.min(2), Ordering::Relaxed);
        self.save();
    }

    pub fn attribution_enabled(&self) -> bool {
        self.attribution_enabled.load(Ordering::Relaxed)
    }

    /// Flip the graph-attribution toggle and persist it. The sampler thread
    /// reads the same atomic each tick, so the change takes effect live.
    pub fn set_attribution_enabled(&self, enabled: bool) {
        self.attribution_enabled.store(enabled, Ordering::Relaxed);
        self.save();
    }

    /// Shared handle for the sampler thread to read the toggle without going
    /// through the Settings wrapper.
    pub fn attribution_handle(&self) -> Arc<AtomicBool> {
        self.attribution_enabled.clone()
    }

    pub fn gpu_enabled(&self) -> bool {
        self.gpu_enabled.load(Ordering::Relaxed)
    }

    pub fn set_gpu_enabled(&self, enabled: bool) {
        self.gpu_enabled.store(enabled, Ordering::Relaxed);
        self.save();
    }

    /// Shared handle so the sampler thread can read the GPU toggle each tick and
    /// lazily initialize NVML the first time it's turned on.
    pub fn gpu_handle(&self) -> Arc<AtomicBool> {
        self.gpu_enabled.clone()
    }

    pub fn ui_scale_pct(&self) -> u64 {
        self.ui_scale_pct.load(Ordering::Relaxed)
    }

    /// Set the interface scale (clamped to a sane range) and persist it.
    pub fn set_ui_scale_pct(&self, pct: u64) {
        self.ui_scale_pct.store(
            pct.clamp(MIN_UI_SCALE_PCT, MAX_UI_SCALE_PCT),
            Ordering::Relaxed,
        );
        self.save();
    }

    /// Persist the current settings to disk. Best-effort: any failure is
    /// logged to stderr but never propagates.
    fn save(&self) {
        let Some(path) = &self.file else {
            return;
        };
        if let Err(e) = std::fs::write(path.as_path(), self.text()) {
            eprintln!("ksd: failed to save settings: {e}");
        }
    }

    fn text(&self) -> String {
        let mut body = format!(
            "attribution_enabled={}\ngpu_enabled={}\ntheme={}\nlanguage={}\nrefresh_ms={}\nui_scale_pct={}\n",
            self.attribution_enabled.load(Ordering::Relaxed),
            self.gpu_enabled.load(Ordering::Relaxed),
            self.theme.load(Ordering::Relaxed),
            self.language.load(Ordering::Relaxed),
            self.refresh_ms.load(Ordering::Relaxed),
            self.ui_scale_pct.load(Ordering::Relaxed)
        );
        let internet = self.internet();
        let line = internet.line;
        let mut put = |key: &str, value: Option<String>| {
            if let Some(v) = value {
                body += &format!("{key}={v}\n");
            }
        };
        put("line_down", line.down.map(|v| v.to_string()));
        put("line_up", line.up.map(|v| v.to_string()));
        put("line_measured_at", line.measured_at.map(|v| v.to_string()));
        put("speed_server", internet.server.clone());
        body
    }
}

fn positive(value: &str) -> Option<f64> {
    let v: f64 = value.trim().parse().ok()?;
    (v.is_finite() && v > 0.0).then_some(v)
}

fn config_path() -> std::io::Result<PathBuf> {
    Ok(crate::paths::config_dir()?.join("config"))
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
