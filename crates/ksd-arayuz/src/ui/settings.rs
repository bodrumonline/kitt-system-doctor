use slint::{ModelRc, SharedString, VecModel};

use crate::lang::{num, t};
use crate::settings::{REFRESH_PRESETS, Settings};
use crate::{MainWindow, RefreshPreset};

fn ss(s: &str) -> SharedString {
    s.into()
}

fn format_ms(ms: u64) -> String {
    if ms < 1000 {
        format!("{ms} ms")
    } else if ms.is_multiple_of(1000) {
        format!("{} {}", ms / 1000, t("sn", "s"))
    } else {
        num(format!("{:.1} {}", ms as f64 / 1000.0, t("sn", "s")))
    }
}

pub fn apply(window: &MainWindow, settings: &Settings) {
    let current = settings.refresh_ms();
    let presets: Vec<RefreshPreset> = REFRESH_PRESETS
        .iter()
        .map(|ms| RefreshPreset {
            ms: *ms as i32,
            label: ss(&format_ms(*ms)),
            selected: current == *ms,
        })
        .collect();
    window.set_set_presets(ModelRc::new(VecModel::from(presets)));
    window.set_set_refresh_ms(current as i32);
    window.set_set_refresh_label(ss(&format!(
        "{} {}",
        t("Ölçüm aralığı:", "Currently sampling every"),
        format_ms(current)
    )));

    let attribution = settings.attribution_enabled();
    window.set_set_attribution_enabled(attribution);
    window.set_set_attribution_status(ss(if attribution {
        t(
            "Süreç payları açık: grafiklerin üzerine gelin",
            "Attribution on — hover the CPU / Memory / Disk / GPU graphs",
        )
    } else {
        t("Süreç payları kapalı", "Attribution off")
    }));

    let gpu = settings.gpu_enabled();
    window.set_set_gpu_enabled(gpu);
    window.set_set_gpu_status(ss(if gpu {
        t("GPU ölçümü açık", "GPU monitoring on")
    } else {
        t(
            "GPU ölçümü kapalı, NVML/CUDA yüklenmedi",
            "GPU monitoring off — NVML/CUDA not loaded",
        )
    }));

    window.set_set_theme_index(settings.theme_index() as i32);
    window.set_set_language(settings.language_index().into());
    window.set_set_ui_scale(settings.ui_scale_pct() as i32);

    window.set_set_version(ss(env!("CARGO_PKG_VERSION")));
    window.set_set_build(ss(if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    }));
}
