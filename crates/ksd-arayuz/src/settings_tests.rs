use super::*;

#[test]
fn the_line_and_the_server_survive_a_restart() {
    let s = Settings::default();
    s.read("line_down=12500000.5\nline_up=2500000\nline_measured_at=1000\nspeed_server=https://a.example\ntheme=1\n");
    let again = Settings::default();
    again.read(&s.text());
    let line = Line {
        down: Some(12_500_000.5),
        up: Some(2_500_000.0),
        measured_at: Some(1000.0),
    };
    assert_eq!((s.line(), again.line()), (line, line));
    assert_eq!(again.speed_server().as_deref(), Some("https://a.example"));
    assert_eq!(again.theme_index(), 1);
}

#[test]
fn an_unknown_line_stays_unknown() {
    let s = Settings::default();
    s.read("line_down=0\nline_up=x\n");
    assert_eq!(s.line(), Line::default());
    assert!(!s.text().contains("line_"));
}

#[test]
fn the_chosen_refresh_rate_survives_a_restart() {
    let folder = std::env::temp_dir().join(format!("ksd-settings-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("config");
    // As 0.8.0-beta.1 wrote it: without the rate.
    std::fs::write(&file, "gpu_enabled=false\ntheme=1\nline_up=2500000\n").unwrap();
    let first = Settings::load_from(file.clone());
    let before = first.refresh_ms();
    first.set_refresh_ms(5000);
    let again = Settings::load_from(file);
    std::fs::remove_dir_all(&folder).unwrap();
    assert_eq!((before, again.refresh_ms()), (DEFAULT_REFRESH_MS, 5000));
    assert_eq!((again.gpu_enabled(), again.theme_index()), (false, 1));
    assert_eq!(again.line().up, Some(2_500_000.0));
}

#[test]
fn a_refresh_rate_from_the_file_stays_within_its_limits() {
    let s = Settings::default();
    for (text, ms) in [
        ("refresh_ms=x", DEFAULT_REFRESH_MS),
        ("refresh_ms=0", MIN_REFRESH_MS),
        ("refresh_ms=99999999", MAX_REFRESH_MS),
        ("refresh_ms=2000", 2000),
    ] {
        s.read(text);
        assert_eq!(s.refresh_ms(), ms, "{text}");
    }
}
