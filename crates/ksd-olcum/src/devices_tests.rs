use super::*;
use std::os::unix::fs::symlink;

/// A processor with a graphics part, and a card behind two bridges.
fn tree(root: &Path) -> PathBuf {
    let bus = root.join("bus");
    fs::create_dir_all(&bus).unwrap();
    let add = |path: &str, ids: [&str; 3], files: &[(&str, &str)]| {
        let dir = root.join("devices").join(path);
        fs::create_dir_all(dir.join("power")).unwrap();
        for (f, v) in ["vendor", "device", "class"].iter().zip(ids) {
            fs::write(dir.join(f), v).unwrap();
        }
        for (f, v) in files {
            fs::create_dir_all(dir.join(f).parent().unwrap()).unwrap();
            fs::write(dir.join(f), v).unwrap();
        }
        symlink(&dir, bus.join(path.rsplit('/').next().unwrap())).unwrap();
    };
    add("0000:00:01.0", ["0x1022", "0x1", "0x060400"], &[]);
    add(
        "0000:00:01.0/0000:01:00.0",
        ["0x1b21", "0x2421", "0x060400"],
        &[
            ("power/control", "on\n"),
            ("power/runtime_status", "active\n"),
            ("power/runtime_active_time", "3711215\n"),
            ("power/runtime_suspended_time", "170696\n"),
        ],
    );
    add(
        "0000:00:01.0/0000:01:00.0/0000:03:00.0",
        ["0x1002", "0x73bf", "0x030000"],
        &[
            ("mem_info_vram_vendor", "samsung"),
            ("vbios_version", "115-X\n"),
            ("fw_version/smc_fw_version", "0x003a5900\n"),
            ("fw_version/ta_xgmi_fw_version", "0x00000000\n"),
            ("drm/card1/card1-DP-1/status", "disconnected\n"),
            ("drm/card1/card1-DP-1/enabled", "disabled\n"),
        ],
    );
    add(
        "0000:73:00.0",
        ["0x1002", "0x13c0", "0x030000"],
        &[
            ("mem_info_vram_total", "1"),
            ("drm/card2/card2-HDMI-A-2/status", "connected\n"),
            ("drm/card2/card2-HDMI-A-2/enabled", "enabled\n"),
            ("drm/controlD66/card2-HDMI-A-2/status", "connected\n"),
            ("drm/card2/card2-Writeback-2/status", "unknown\n"),
        ],
    );
    add("0000:72:00.0", ["0x1b21", "0x2425", "0x0c0340"], &[]);
    bus
}

#[test]
fn tells_two_graphics_apart_and_knows_what_hangs_where() {
    let root = std::env::temp_dir().join(format!("ksd-devices-{}", std::process::id()));
    let all = read(&tree(&root));
    fs::remove_dir_all(&root).unwrap();
    let of = |bdf: &str| all.iter().find(|d| d.bdf == bdf).unwrap();
    let (card, inside) = (of("0000:03:00.0"), of("0000:73:00.0"));
    assert_eq!((card.role, inside.role), (Role::Card, Role::BuiltIn));
    assert_eq!(card.parent.as_deref(), Some("0000:01:00.0"));
    assert_eq!(card.firmware, [("smc".into(), "0x003a5900".into())]);
    assert_eq!(card.vbios.as_deref(), Some("115-X"));
    assert!(!card.connectors[0].connected);
    assert_eq!(inside.connectors.len(), 1, "no real socket is left out");
    assert!(inside.connectors[0].enabled);
    assert_eq!(of("0000:72:00.0").role, Role::Usb4);

    let bridge = of("0000:01:00.0");
    assert_eq!(bridge.role, Role::Bridge);
    assert_eq!(bridge.power.control.as_deref(), Some("on"));
    assert_eq!(bridge.power.suspended, Some(170.696));
    assert_eq!(card.power, Power::default(), "nothing is made up");
    let hanging: Vec<&str> = (below(&all, "0000:00:01.0").iter())
        .map(|d| d.bdf.as_str())
        .collect();
    assert_eq!(hanging, ["0000:01:00.0", "0000:03:00.0"]);
}
