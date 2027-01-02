use super::*;

fn nodes(lines: &[&str]) -> Nodes {
    let mut all = Nodes::default();
    for m in lines {
        assert!(needed(m), "{m}");
        all.learn(m);
    }
    all
}

#[test]
fn a_number_of_a_card_is_bound_to_its_address_whoever_made_it() {
    let all = nodes(&[
        "[drm] Initialized i915 1.6.0 20230929 for 0000:00:02.0 on minor 0",
        "[drm] Initialized amdgpu 3.64.0 for 0000:03:00.0 on minor 1",
        "[drm] Initialized nvidia-drm 0.0.0 20160202 for 0000:01:00.0 on minor 2",
    ]);
    let m = "Failed to reopen '/dev/dri/card1': Device or resource busy";
    assert_eq!(all.card_in(m), Some("0000:03:00.0"));
    assert_eq!(all.card_in("/dev/dri/card2"), Some("0000:01:00.0"));
    assert_eq!(all.card_in("/dev/dri/card7"), None);
    assert_eq!(all.card_in("/dev/dri/renderD128"), None);
    let m = "amdgpu 0000:73:00.0: [drm] Check your /sys/class/drm/card4/device/devcoredump/data";
    assert_eq!(nodes(&[m]).cards[&4], "0000:73:00.0");
}

#[test]
fn a_picture_of_the_firmware_belongs_to_no_card() {
    for m in [
        "[drm] Initialized simpledrm 1.0.0 for simple-framebuffer.0 on minor 0",
        "simple-framebuffer simple-framebuffer.0: [drm] fb0: simpledrmdrmfb frame buffer device",
        "nvme nvme0: missing or invalid SUBNQN field.",
    ] {
        assert!(!needed(m), "{m}");
    }
}

#[test]
fn a_card_without_a_screen_is_told_from_the_one_that_shows() {
    let all = nodes(&[
        "amdgpu 0000:73:00.0: [drm] fb0: amdgpudrmfb frame buffer device",
        "amdgpu 0000:03:00.0: [drm] Cannot find any crtc or sizes",
        "i915 0000:00:02.0: [drm] Cannot find any crtc or sizes",
        "i915 0000:00:02.0: [drm] fb0: i915drmfb frame buffer device",
    ]);
    assert!(all.shown.contains("0000:73:00.0") && all.shown.contains("0000:00:02.0"));
    assert_eq!(
        all.dark.iter().map(String::as_str).collect::<Vec<_>>(),
        ["0000:03:00.0"]
    );
}

#[test]
fn disks_are_found_by_their_name_of_that_start() {
    let all = nodes(&[
        "nvme nvme0: pci function 0000:0c:00.0",
        "nvme nvme0: 16/0/0 default/read/poll queues",
    ]);
    assert_eq!(all.disks["nvme0"], "0000:0c:00.0");
    assert!(all.ready.contains("nvme0") && !all.ready.contains("nvme1"));
}
