use super::*;

#[test]
fn numbers_follow_the_language() {
    assert_eq!(mbit(Lang::Tr, 8_226_250.0), "65,81 Mbit/sn");
    assert_eq!(mbit(Lang::En, 8_226_250.0), "65.81 Mbit/s");
    assert_eq!(
        (pct(Lang::Tr, 0.77), pct(Lang::En, 0.77)),
        ("%77".into(), "77%".into())
    );
    assert_eq!(ms(Lang::Tr, 1524.0), "1524 ms");
    assert_eq!(duration(Lang::Tr, 1860.0), "31 dk");
    assert_eq!(bytes(Lang::En, 1.5 * 1024.0 * 1024.0 * 1024.0), "1.5 GiB");
}
