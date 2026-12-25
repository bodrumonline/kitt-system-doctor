use super::*;

#[test]
fn limits_need_at_least_one_positive_number() {
    assert_eq!(
        parse_limit("50", "1024"),
        Some(Action::Limit {
            cpu_pct: Some(50),
            memory_high: Some(1 << 30)
        })
    );
    assert_eq!(
        parse_limit("%25", ""),
        Some(Action::Limit {
            cpu_pct: Some(25),
            memory_high: None
        })
    );
    for (cpu, memory) in [("", ""), ("0", ""), ("half", "5"), ("-3", "")] {
        assert_eq!(parse_limit(cpu, memory), None, "{cpu} {memory}");
    }
}

#[test]
fn unset_values_are_left_out() {
    let p = ServiceProperties {
        main_pid: "0".into(),
        memory_current: "[not set]".into(),
        active_state: "active".into(),
        ..ServiceProperties::default()
    };
    let s = stats(&p, &ServiceScope::User, None);
    assert_eq!(s.len(), 2);
}

#[test]
fn the_kernel_log_offers_no_action() {
    let s = State {
        open: Some(Open {
            what: What::Kernel,
            data: None,
            task: None,
        }),
    };
    assert!(s.request(Action::Stop).is_none() && s.scope().is_none());
}

#[test]
fn only_the_command_itself_is_shown() {
    assert_eq!(
        argv("{ path=/usr/bin/x ; argv[]=/usr/bin/x -y z ; ignore_errors=no ; pid=5 }"),
        "/usr/bin/x -y z"
    );
    assert_eq!(argv(""), "");
}
