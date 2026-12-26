use super::*;

/// Words a user reads must name both languages. Looks for plain English text
/// that is not an argument of `t(...)`.
#[test]
fn no_visible_text_is_left_in_one_language() {
    let sources = [
        include_str!("app.rs"),
        include_str!("ui/performance/mod.rs"),
        include_str!("ui/performance/detail.rs"),
        include_str!("ui/performance/format.rs"),
        include_str!("ui/sensors.rs"),
        include_str!("ui/usb.rs"),
        include_str!("ui/errors.rs"),
        include_str!("ui/report.rs"),
        include_str!("ui/network/mod.rs"),
        include_str!("ui/network/facts.rs"),
        include_str!("ui/network/tables.rs"),
        include_str!("ui/processes/mod.rs"),
        include_str!("ui/services/mod.rs"),
        include_str!("ui/startup/mod.rs"),
        include_str!("ui/settings.rs"),
        include_str!("ui/confirm.rs"),
        include_str!("ui/diagnosis/mod.rs"),
        include_str!("ui/home.rs"),
        include_str!("ui/jobs.rs"),
        include_str!("ui/unit.rs"),
        include_str!("ui/support.rs"),
    ];
    // Names that are the same in both languages.
    let same = [
        "CPU",
        "GPU",
        "VRAM",
        "PID",
        "Drop-in",
        "ExecStart",
        "Exec",
        "Disk",
        "Wi-Fi",
        "Ethernet",
        "UDP / QUIC",
    ];
    let mut left = Vec::new();
    for source in sources {
        for line in source
            .lines()
            .map(str::trim)
            .filter(|l| !l.starts_with("//"))
        {
            if line.contains(" => Section::") || line.contains("env::var") {
                continue;
            }
            for call in [
                "stat(\"",
                "path_field(\"",
                ".item(\"",
                "title = \"",
                "label = \"",
                "ss(\"",
            ] {
                let Some((_, rest)) = line.split_once(call) else {
                    continue;
                };
                let text = rest.split('"').next().unwrap_or_default();
                if text.chars().any(char::is_alphabetic)
                    && !same.contains(&text)
                    && text != "battery"
                {
                    left.push(line.to_string());
                }
            }
        }
    }
    assert!(left.is_empty(), "{left:#?}");
}

#[test]
fn markup_text_names_both_languages() {
    let sources = [
        include_str!("../ui/app.slint"),
        include_str!("../ui/ask.slint"),
        include_str!("../ui/jobs.slint"),
        include_str!("../ui/unit.slint"),
        include_str!("../ui/diagnosis.slint"),
        include_str!("../ui/overview.slint"),
        include_str!("../ui/finding.slint"),
        include_str!("../ui/parts.slint"),
        include_str!("../ui/hardware.slint"),
        include_str!("../ui/errors.slint"),
        include_str!("../ui/report.slint"),
        include_str!("../ui/network.slint"),
        include_str!("../ui/performance.slint"),
        include_str!("../ui/processes.slint"),
        include_str!("../ui/services.slint"),
        include_str!("../ui/settings.slint"),
        include_str!("../ui/sidebar.slint"),
        include_str!("../ui/startup.slint"),
        include_str!("../ui/support.slint"),
        include_str!("../ui/widgets.slint"),
    ];
    let same = [
        "PID",
        "CPU",
        "Cron",
        "Disk",
        "Mbit/s",
        "TCP",
        "UDP",
        "KITT System Doctor",
    ];
    for line in sources.iter().flat_map(|s| s.lines()) {
        for call in [
            "text: \"",
            "label: \"",
            "placeholder: \"",
            "title: \"",
            "hint: \"",
        ] {
            if let Some((_, rest)) = line.split_once(call) {
                let text = rest.split('"').next().unwrap_or_default();
                assert!(
                    same.contains(&text) || !text.chars().any(char::is_alphabetic),
                    "{line}"
                );
            }
        }
    }
}

/// Only characters found in the markup get a glyph in the program, so every
/// character of the other texts has to occur there.
#[test]
fn every_character_has_a_glyph() {
    let glyphs = concat!(
        include_str!("../ui/diagnosis.slint"),
        include_str!("../ui/processes.slint")
    );
    let rust = [
        include_str!("lang.rs"),
        include_str!("app.rs"),
        include_str!("ui/diagnosis/mod.rs"),
        include_str!("ui/performance/mod.rs"),
        include_str!("ui/performance/detail.rs"),
        include_str!("ui/sensors.rs"),
        include_str!("ui/usb.rs"),
        include_str!("ui/errors.rs"),
        include_str!("ui/report.rs"),
        include_str!("ui/network/mod.rs"),
        include_str!("ui/network/facts.rs"),
        include_str!("ui/network/tables.rs"),
        include_str!("ui/processes/mod.rs"),
        include_str!("ui/settings.rs"),
        include_str!("ui/startup/mod.rs"),
        include_str!("ui/services/mod.rs"),
        include_str!("ui/confirm.rs"),
        include_str!("ui/home.rs"),
        include_str!("ui/jobs.rs"),
        include_str!("ui/unit.rs"),
        include_str!("ui/support.rs"),
        include_str!("../../ksd-olcum/src/schedule.rs"),
        include_str!("../../ksd-olcum/src/reading.rs"),
        include_str!("../../ksd-teshis/src/text.rs"),
        include_str!("../../ksd-teshis/src/finding.rs"),
        include_str!("../../ksd-teshis/src/incidents/mod.rs"),
        include_str!("../../ksd-teshis/src/incidents/sort.rs"),
        include_str!("../../ksd-teshis/src/incidents/codes.rs"),
        include_str!("../../ksd-teshis/src/incidents/explain.rs"),
        include_str!("../../ksd-teshis/src/rules/network.rs"),
        include_str!("../../ksd-teshis/src/rules/local_network.rs"),
        include_str!("../../ksd-teshis/src/rules/remote.rs"),
        include_str!("../../ksd-teshis/src/rules/compute.rs"),
        include_str!("../../ksd-teshis/src/rules/storage.rs"),
        include_str!("../../ksd-teshis/src/rules/background.rs"),
        include_str!("../../ksd-teshis/src/rules/hardware.rs"),
        include_str!("../../ksd-teshis/src/rules/input.rs"),
        include_str!("../../ksd-rapor/src/words.rs"),
        include_str!("../../ksd-rapor/src/doc.rs"),
        include_str!("../../ksd-rapor/src/read.rs"),
        include_str!("../../ksd-rapor/src/compare.rs"),
        include_str!("../../ksd-rapor/src/write/mod.rs"),
        include_str!("../../ksd-rapor/src/privacy/mod.rs"),
        include_str!("../../ksd-rapor/src/build/mod.rs"),
        include_str!("../../ksd-rapor/src/build/items.rs"),
        include_str!("../../ksd-rapor/src/build/load.rs"),
        include_str!("../../ksd-rapor/src/build/machine.rs"),
        include_str!("../../ksd-rapor/src/build/net.rs"),
        include_str!("../../ksd-rapor/src/build/software.rs"),
    ];
    let missing: std::collections::BTreeSet<char> = rust
        .iter()
        .flat_map(|s| s.lines())
        .filter(|l| !l.trim_start().starts_with("//"))
        .flat_map(str::chars)
        .filter(|c| !c.is_ascii() && !glyphs.contains(*c))
        .collect();
    assert!(missing.is_empty(), "{missing:?}");
}

#[test]
fn an_explicit_choice_wins_over_the_system() {
    assert_eq!(resolve(1), Lang::Tr);
    assert_eq!(resolve(2), Lang::En);
}
