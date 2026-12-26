slint::include_modules!();

mod app;
mod files;
mod lang;
mod paths;
mod settings;
mod support;
mod theme;
mod ui;

use ksd_olcum as monitor;

fn main() -> anyhow::Result<()> {
    few_arenas();
    app::run(settings::Settings::load())
}

/// glibc gives every new thread a heap of its own, and what a cancelled
/// diagnosis freed there stays with the process: 27 MB instead of 8 after a
/// hundred of them.
fn few_arenas() {
    // SAFETY: mallopt takes two integers; no other thread runs yet.
    unsafe {
        libc::mallopt(libc::M_ARENA_MAX, 2);
    }
}
