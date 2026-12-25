use super::*;

fn table(format: u8, content: u8, limits: u64) -> Vec<u8> {
    let mut t = vec![0; 120];
    (t[0], t[2], t[3]) = (120, format, content);
    t[112..].copy_from_slice(&limits.to_le_bytes());
    t
}

#[test]
fn tells_heat_from_power_limits() {
    assert_eq!(thermal_limit(&table(1, 3, 1 << 36)).get(), Some(true));
    assert_eq!(thermal_limit(&table(1, 3, 1 << 0)).get(), Some(false));
}

#[test]
fn unknown_tables_are_unmeasured() {
    for t in [
        table(2, 1, 1 << 36),
        table(1, 3, u64::MAX),
        vec![],
        vec![4, 0, 1, 3],
    ] {
        assert_eq!(thermal_limit(&t).why(), Some(Why::NotReported));
    }
}
