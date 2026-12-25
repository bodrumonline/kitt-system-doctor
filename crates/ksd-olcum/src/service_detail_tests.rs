use super::*;

#[test]
fn neighbours_and_limits_are_read() {
    let d = parse(
        "Requires=system.slice db.service\nBindsTo=\nWants=net.target\nRequiredBy=web.service\nBoundBy=x.service\nConsistsOf=\n\
         WantedBy=multi-user.target\nTriggeredBy=a.timer b.socket\nCPUQuotaPerSecUSec=1.500s\nMemoryHigh=infinity\nMemoryMax=1073741824\n\
         RefuseManualStart=no\nRefuseManualStop=yes\nCanStart=yes\nCanStop=yes\nRestart=on-failure\n",
    );
    assert_eq!(d.needs, ["system.slice", "db.service"]);
    assert_eq!(d.needed_by, ["web.service", "x.service"]);
    assert_eq!(d.triggered_by, ["a.timer", "b.socket"]);
    assert_eq!(
        (d.cpu_quota_pct, d.memory_high, d.memory_max),
        (Some(150.0), None, Some(1 << 30))
    );
    assert_eq!((d.may_start, d.may_stop, d.restarts), (true, false, true));
}

#[test]
fn no_quota_is_not_a_quota_of_zero() {
    assert_eq!(
        parse("CPUQuotaPerSecUSec=infinity\nRestart=no\n").cpu_quota_pct,
        None
    );
    assert_eq!(span_secs("500ms"), Some(0.5));
    assert_eq!(span_secs("1min 30s"), Some(90.0));
}

#[test]
fn a_record_keeps_its_program_and_message() {
    let r = record("1768482000.150287 pc cron[2579]: job failed: 3").unwrap();
    assert_eq!(
        (r.at, r.text.as_str()),
        (1_768_482_000.150287, "cron[2579]: job failed: 3")
    );
    assert_eq!(record("-- Boot 1 --"), None);
}
