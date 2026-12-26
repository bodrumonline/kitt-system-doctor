use super::*;
use crate::json::parse;

fn read(id: &str, params: &str) -> Result<Action, Faults> {
    let mut faults = Faults::default();
    let v = parse(params).unwrap();
    let a = Action::read(id, &v, "steps[0]", &mut faults);
    a.ok_or(faults)
}

#[test]
fn every_entry_can_be_asked_for_and_says_what_it_is() {
    for s in &CATALOG {
        let all = s.params.iter().map(|p| {
            let v = match p.need {
                Need::Whole(low, _) => (low as f64).into(),
                Need::One(all) => all[0].into(),
                Need::Flag => true.into(),
            };
            (p.name.to_string(), v)
        });
        let params = Value::Map(all.collect());
        let mut faults = Faults::default();
        let a = Action::read(s.id, &params, "", &mut faults).expect(s.id);
        assert_eq!(a.id(), s.id);
        assert_eq!(a.params(), params, "{}", s.id);
        assert_eq!(a.changes(), a.risk() != Risk::None, "{}", s.id);
        assert_eq!(a.changes(), s.undo != "not needed", "{}", s.id);
        assert!(s.title.iter().all(|t| !t.is_empty()));
        assert!(CATALOG.iter().filter(|o| o.id == s.id).count() == 1);
    }
}

#[test]
fn nothing_runs_commands_or_destroys() {
    for id in [
        "shell",
        "command.run",
        "script",
        "disk.format",
        "file.delete",
        "user.password",
        "firewall.disable",
        "package.install",
        "service.stop; rm -rf /",
        "Service.Stop",
        " service.stop",
        "",
    ] {
        assert!(read(id, "{}").is_err(), "{id}");
        assert!(CATALOG.iter().all(|s| s.id != id));
    }
}

#[test]
fn parameters_outside_the_catalog_are_refused() {
    for (id, params) in [
        ("service.limits", "{}"),
        ("service.limits", "null"),
        ("service.limits", "[]"),
        ("service.limits", r#"{"cpu_percent": 4}"#),
        ("service.limits", r#"{"cpu_percent": 50.5}"#),
        ("service.limits", r#"{"cpu_percent": "50"}"#),
        ("service.limits", r#"{"cpu_percent": null}"#),
        ("service.limits", r#"{"memory_mib": 1}"#),
        ("service.limits", r#"{"cpu_percent": 50, "command": "x"}"#),
        ("application.cpu_priority", "{}"),
        ("application.cpu_priority", r#"{"level": "realtime"}"#),
        ("application.cpu_priority", r#"{"level": "low; reboot"}"#),
        ("process.io_priority", r#"{"level": 3}"#),
        ("wifi.power_save", r#"{"enabled": "off"}"#),
        ("pci.runtime_pm", "{}"),
        ("pci.runtime_pm", r#"{"control": "off"}"#),
        ("pci.runtime_pm", r#"{"control": "on; reboot"}"#),
        ("pci.runtime_pm", r#"{"control": true}"#),
        ("pci.runtime_pm", r#"{"control": "on", "path": "/sys"}"#),
        ("system.measure", r#"{"seconds": 86400}"#),
        ("system.measure", r#"{"seconds": -10}"#),
        ("service.stop", r#"{"force": true}"#),
    ] {
        assert!(read(id, params).is_err(), "{id} {params}");
    }
    assert_eq!(
        read("service.limits", r#"{"memory_mib": 512}"#),
        Ok(Action::Limits {
            cpu_percent: None,
            memory_mib: Some(512)
        })
    );
}
