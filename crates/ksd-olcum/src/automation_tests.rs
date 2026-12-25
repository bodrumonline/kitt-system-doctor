use super::*;

const NOW: f64 = 1_798_113_060.0;

#[test]
fn a_timer_shows_what_it_starts_and_when() {
    let next = next_runs(
        r#"[{"next":1798387200000000,"left":1,"last":2,"unit":"fstrim.timer","activates":"fstrim.service"},{"next":null,"unit":"off.timer","activates":"off.service"}]"#,
    );
    assert_eq!(next.len(), 1);
    let j = parse_unit(
        "Id=fstrim.timer\nTriggers=fstrim.service\nDescription=Discard\nActiveState=active\nUnitFileState=enabled\n\
         TimersCalendar={ OnCalendar=Mon *-*-* 00:00:00 ; next_elapse=@1798387200 }\nLastTriggerUSec=@1797786501",
        &ServiceScope::System,
        &next,
    )
    .unwrap();
    assert_eq!(
        (j.kind, j.runs.as_str(), j.active),
        (Kind::Timer, "fstrim.service", true)
    );
    assert_eq!(j.schedule, [Schedule::Weekly(1, 0, 0)]);
    assert_eq!(
        (j.next, j.last),
        (Some(1_798_387_200.0), Some(1_797_786_501.0))
    );
}

#[test]
fn several_triggers_are_all_listed() {
    let j = parse_unit(
        "Id=a.timer\nTimersMonotonic={ OnUnitActiveUSec=1d ; next_elapse=1d 15min }\nTimersMonotonic={ OnBootUSec=15min ; next_elapse=15min }",
        &ServiceScope::User,
        &HashMap::new(),
    )
    .unwrap();
    assert_eq!(
        j.schedule,
        [
            Schedule::AfterLastRun("1d".into()),
            Schedule::AfterBoot("15min".into())
        ]
    );
    assert_eq!((j.next, j.last), (None, None));
}

#[test]
fn paths_and_sockets_wait_for_events() {
    let none = HashMap::new();
    let p = parse_unit(
        "Id=cups.path\nPaths=/var/cache/cups/org.cups.cupsd (PathExists)",
        &ServiceScope::System,
        &none,
    );
    assert_eq!(
        p.unwrap().schedule,
        [Schedule::Watches("/var/cache/cups/org.cups.cupsd".into())]
    );
    let s = parse_unit(
        "Id=ssh.socket\nListen=0.0.0.0:22 (Stream)\nListen=[::]:22 (Stream)",
        &ServiceScope::System,
        &none,
    );
    assert_eq!(s.unwrap().schedule.len(), 2);
    assert!(parse_unit("Id=ssh.service", &ServiceScope::System, &none).is_none());
}

#[test]
fn crontab_lines_are_told_from_settings_and_comments() {
    let text = "SHELL=/bin/sh\n# 1 2 3 4 5 root no\n\n17 *\t* * *\troot\tcd / && true\n@reboot root /sbin/once\n@daily root x y\n61 * * * * root bad\n";
    let jobs = parse_crontab(text, "/etc/crontab", true, NOW);
    let runs: Vec<_> = jobs
        .iter()
        .map(|j| (j.user.as_str(), j.runs.as_str(), &j.schedule[0]))
        .collect();
    assert_eq!(
        runs,
        [
            ("root", "cd / && true", &Schedule::Hourly(17)),
            ("root", "/sbin/once", &Schedule::AtBoot),
            ("root", "x y", &Schedule::Daily(vec![(0, 0)])),
        ]
    );
    assert!(jobs[0].next.unwrap() > NOW && jobs[1].next.is_none());
}

#[test]
fn a_personal_crontab_has_no_account_field() {
    let jobs = parse_crontab("0 5 * * * /home/me/job.sh now\n", "crontab -l", false, NOW);
    assert_eq!(
        (jobs[0].runs.as_str(), &jobs[0].scope),
        ("/home/me/job.sh now", &ServiceScope::User)
    );
}

#[test]
fn anacron_jobs_have_a_rhythm_but_no_fixed_time() {
    let jobs = parse_anacrontab(
        "HOME=/root\n1\t5\tcron.daily\trun-parts --report /nowhere\n@monthly 15 cron.monthly nice x\n",
    );
    assert_eq!(jobs.len(), 2);
    assert_eq!(
        (&jobs[0].schedule[0], jobs[0].next),
        (&Schedule::EveryDays(1), None)
    );
    assert_eq!(jobs[1].runs, "nice x");
}
