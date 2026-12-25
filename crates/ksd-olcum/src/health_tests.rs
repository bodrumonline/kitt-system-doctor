use super::*;

#[test]
fn reads_what_an_nvme_drive_reports() {
    let state = "t 1766600000\nas 0\nt 4100\n";
    let table = r#"a{sv} 7 "avail_spare" y 100 "spare_thresh" y 10 "percent_used" y 5 "total_data_written" t 90000000000 "unsafe_shutdowns" t 85 "media_errors" t 0 "temp_sensors" aq 2 310 312"#;
    let h = parse_nvme(state, table).unwrap();
    assert_eq!(h.failing, Some(false));
    assert_eq!((h.used_pct, h.spare_pct), (Some(5), Some(100)));
    assert_eq!((h.media_errors, h.unsafe_stops), (Some(0), Some(85)));
    assert_eq!(h.hours, Some(4100));
    // Not in the answer, so not known.
    assert_eq!(h.starts, None);
    let bad = parse_nvme("t 1766600000\nas 1 \"spare\"\nt 4100\n", table).unwrap();
    assert_eq!(bad.failing, Some(true));
}

#[test]
fn a_drive_that_was_never_asked_has_no_health() {
    assert_eq!(parse_nvme("t 0\nas 0\nt 0\n", ""), Err(Why::NotReported));
    assert_eq!(
        parse_ata("b false\nt 0\nb false\nt 0\nx -1\n"),
        Err(Why::NotReported)
    );
}

#[test]
fn a_sata_drive_can_leave_bad_sectors_unknown() {
    let h = parse_ata("b true\nt 1766600000\nb true\nt 7200\nx -1\n").unwrap();
    assert_eq!((h.failing, h.hours), (Some(true), Some(2)));
    assert_eq!(h.bad_sectors, None);
}

#[test]
fn names_become_object_paths() {
    assert_eq!(encode("nvme0n1"), "nvme0n1");
    assert_eq!(encode("dm-0"), "dm_2d0");
}
