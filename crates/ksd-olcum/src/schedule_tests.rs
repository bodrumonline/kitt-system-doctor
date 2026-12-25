use super::*;

const NOW: f64 = 1_798_113_060.0; // Thursday 2026-12-24

fn next(fields: &str) -> (i32, u32, u32, u32, u32) {
    let (y, mo, d, h, m, _) = local_time(Cron::parse(fields).unwrap().next(NOW).unwrap()).unwrap();
    (y, mo, d, h, m)
}

#[test]
fn systemd_calendars_become_plain_repetitions() {
    let c = calendar;
    assert_eq!(c("*-*-* *:00/30:00"), Schedule::EveryMinutes(30));
    assert_eq!(c("*-*-* *:00:00"), Schedule::Hourly(0));
    assert_eq!(
        c("*-*-* 06,18:00:00"),
        Schedule::Daily(vec![(6, 0), (18, 0)])
    );
    assert_eq!(c("*-*-* 00/4:00:00"), Schedule::EveryHours(4));
    assert_eq!(c("Mon *-*-* 00:00:00"), Schedule::Weekly(1, 0, 0));
    assert_eq!(c("*-*-01 03:10:00"), Schedule::Monthly(1, 3, 10));
}

#[test]
fn rare_calendars_stay_as_written() {
    for e in [
        "Mon..Fri *-*-* 09:00:00",
        "*-*-* *:*:30",
        "*-01,07-01 00:00:00",
        "Sun *-*-01..07 03:10:00",
        "*-*-* 06:00:00 UTC",
        "",
        "Mo",
    ] {
        assert_eq!(calendar(e), Schedule::Expression(e.into()));
    }
}

#[test]
fn cron_lines_become_plain_repetitions() {
    let c = |s| Cron::parse(s).unwrap().schedule();
    assert_eq!(c("17 * * * *"), Schedule::Hourly(17));
    assert_eq!(c("*/5 * * * *"), Schedule::EveryMinutes(5));
    assert_eq!(c("09,39 * * * *"), Schedule::EveryMinutes(30));
    assert_eq!(c("25 6 * * *"), Schedule::Daily(vec![(6, 25)]));
    assert_eq!(c("47 6 * * 7"), Schedule::Weekly(0, 6, 47));
    assert_eq!(c("52 6 1 * *"), Schedule::Monthly(1, 6, 52));
    assert_eq!(c("0 */6 * * *"), Schedule::EveryHours(6));
    assert_eq!(c("0 9 * * 1-5"), Schedule::Expression("0 9 * * 1-5".into()));
    assert_eq!(c("*/7 * * * *"), Schedule::Expression("*/7 * * * *".into()));
}

#[test]
fn next_run_is_the_first_match_after_now() {
    let (y, mo, d, h, m, _) = local_time(NOW).unwrap();
    assert_eq!(next("* * * * *"), (y, mo, d, h, m + 1));
    assert_eq!(next("0 0 1 1 *"), (2027, 1, 1, 0, 0));
    assert_eq!(next("30 4 29 2 *"), (2028, 2, 29, 4, 30));
    // 27 December 2026 is a Sunday; the 26th comes first when either counts.
    assert_eq!(next("0 5 * * sun"), (2026, 12, 27, 5, 0));
    assert_eq!(next("0 5 26 * sun"), (2026, 12, 26, 5, 0));
}

#[test]
fn dates_that_never_come_have_no_next_run() {
    assert_eq!(Cron::parse("0 0 31 2 *").unwrap().next(NOW), None);
}

#[test]
fn invalid_lines_are_refused() {
    for s in [
        "",
        "* * * *",
        "60 * * * *",
        "* 24 * * *",
        "*/0 * * * *",
        "a * * * *",
        "5-1 * * * *",
    ] {
        assert_eq!(Cron::parse(s), None, "{s}");
    }
}

#[test]
fn spans_are_written_out() {
    let s = Schedule::AfterLastRun("1d 30min".into());
    assert_eq!(s.text(Lang::Tr), "önceki çalışmadan 1 gün 30 dakika sonra");
    assert_eq!(s.text(Lang::En), "1 day 30 minutes after the previous run");
    // Anything unknown stays as it was written.
    assert_eq!(span("2y", true), "2y");
}
