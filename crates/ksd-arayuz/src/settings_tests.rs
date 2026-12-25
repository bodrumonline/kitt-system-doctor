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
