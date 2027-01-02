//! Cases of crashes, desktops and warnings of drivers. See `README.md` beside it.

macro_rules! cases {
    ($($name:literal),* $(,)?) => {
        &[$(($name, include_str!(concat!($name, ".txt")))),*]
    };
}

pub const FILES: &[(&str, &str)] = cases![
    "recorded/browser_stops_itself",
    "recorded/desktop_ends_the_session",
    "recorded/devices_described_oddly",
    "recorded/one_fault_in_many_equal_lines",
    "synthetic/desktop_closed_by_the_user",
    "synthetic/desktop_errors_before_some_crashes",
    "synthetic/desktop_hyprland_without_reason",
    "synthetic/desktop_kde_nvidia",
    "synthetic/desktop_shell_goes_on",
    "synthetic/desktop_sway_intel",
    "synthetic/desktop_xorg_lightdm",
    "synthetic/disk_lost_after_odd_identity",
    "synthetic/input_devices",
    "synthetic/programs_of_every_kind",
    "synthetic/records_kept_twice",
    "synthetic/usb_setup",
];
