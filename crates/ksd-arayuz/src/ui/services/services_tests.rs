use super::*;

#[test]
fn unmeasured_use_sorts_last() {
    let entry = |name: &str| ServiceInfo {
        name: name.into(),
        ..ServiceInfo::default()
    };
    let used = |memory| Use {
        memory,
        cpu_us: None,
    };
    let mut s = State {
        entries: vec![entry("a"), entry("b"), entry("c")],
        uses: vec![used(None), used(Some(5)), used(Some(9))],
        ..State::default()
    };
    assert_eq!(order(&s), [0, 1, 2]);
    s.sort = 1;
    assert_eq!(order(&s), [2, 1, 0]);
}
