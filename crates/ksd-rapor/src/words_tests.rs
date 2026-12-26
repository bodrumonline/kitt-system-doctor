use super::*;

#[test]
fn units_follow_the_language() {
    assert_eq!(bytes(Lang::En, 1536.0 * 1024.0), "1.5 MiB");
    assert_eq!(bytes(Lang::Tr, 1536.0 * 1024.0), "1,5 MiB");
    assert_eq!(bytes(Lang::En, 12.0), "12 B");
    assert_eq!(rate(Lang::Tr, 2.5e6), "2,5 MB/sn");
    assert_eq!(percent(Lang::Tr, 45.0), "%45");
    assert_eq!(percent(Lang::En, 4.25), "4.2%");
}

#[test]
fn days_are_counted_with_leap_years() {
    assert_eq!(days_since_1970(1970, 1, 1), 0);
    assert_eq!(days_since_1970(2000, 3, 1), 11_017);
    assert_eq!(days_since_1970(2024, 2, 29), 19_782);
    assert_eq!(days_since_1970(2026, 12, 25), 20_812);
}

#[test]
fn iso_time_names_the_same_moment() {
    let at = 1_800_000_000.0;
    let s = iso(at);
    let sign = if s[19..20] == *"-" { -1 } else { 1 };
    let off: i64 =
        s[20..22].parse::<i64>().unwrap() * 3600 + s[23..25].parse::<i64>().unwrap() * 60;
    assert_eq!(local_seconds(at).unwrap() - sign * off, at as i64);
    assert_eq!(s[..10], moment(at)[..10]);
}

#[test]
fn a_missing_value_is_never_a_number() {
    let missing: Reading<f64> = Reading::Unmeasured(Why::PermissionDenied);
    assert!(matches!(cell(Lang::En, &missing, rate), Cell::Missing(_)));
    let zero = Reading::new(0.0, "test");
    assert_eq!(
        cell(Lang::En, &zero, rate),
        Cell::Number(0.0, "0 B/s".into())
    );
}
