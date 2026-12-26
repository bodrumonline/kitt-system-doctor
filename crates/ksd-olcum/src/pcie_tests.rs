use super::*;

#[test]
fn a_slower_slot_above_the_card_decides() {
    let root = std::env::temp_dir().join(format!("ksd-pcie-{}", std::process::id()));
    let card = root.join("bridge/card");
    fs::create_dir_all(&card).unwrap();
    let put = |dir: &Path, now: (&str, &str), max: (&str, &str)| {
        fs::write(dir.join("class"), "x").unwrap();
        for (which, (speed, width)) in [("current", now), ("max", max)] {
            fs::write(dir.join(format!("{which}_link_speed")), speed).unwrap();
            fs::write(dir.join(format!("{which}_link_width")), width).unwrap();
        }
    };
    put(&card, ("16.0 GT/s PCIe", "16"), ("16.0 GT/s PCIe", "16"));
    put(
        &root.join("bridge"),
        ("2.5 GT/s PCIe", "4"),
        ("16.0 GT/s PCIe", "4"),
    );
    let (now, best) = link(&card).unwrap();
    assert_eq!((now.speed, now.lanes), (2.5, 4));
    assert_eq!((best.speed, best.lanes), (16.0, 4));
    // Reading the link of a sleeping card would wake it.
    fs::create_dir(card.join("power")).unwrap();
    fs::write(card.join("power/runtime_status"), "suspended\n").unwrap();
    assert_eq!(link(&card), None);
    fs::write(card.join("power/runtime_status"), "active\n").unwrap();
    assert!(link(&card).is_some());
    fs::write(card.join("current_link_width"), "255").unwrap();
    assert_eq!(one(&card, "current"), None);
    fs::remove_dir_all(&root).unwrap();
}
