//! Keeps the new window on its screen. The size it asks for is larger than a
//! small screen, and not every desktop cuts a window down.

use slint::ComponentHandle;
use slint::PhysicalSize;
use slint::winit_030::WinitWindowAccessor;

use crate::MainWindow;

/// Room for a dock at the side, and for a panel and the title bar.
const BESIDE: (f64, f64) = (80.0, 96.0);
/// As in `app.slint`.
const LEAST: (f64, f64) = (600.0, 440.0);

/// Once the desktop has placed the window: shrinks it if its screen is too
/// small. False when the screen is not known yet.
pub fn to_screen(window: &MainWindow) -> bool {
    let window = window.window();
    let known = window.with_winit_window(|w| {
        let screen = w.current_monitor()?.size();
        if screen.width == 0 || screen.height == 0 {
            return None;
        }
        let now = w.inner_size();
        let free = !w.is_maximized() && w.fullscreen().is_none();
        Some(free.then(|| {
            smaller(
                (now.width, now.height),
                (screen.width, screen.height),
                w.scale_factor(),
            )
        }))
    });
    match known.flatten() {
        None => false,
        Some(size) => {
            if let Some((width, height)) = size.flatten() {
                window.set_size(PhysicalSize::new(width, height));
            }
            true
        }
    }
}

/// The size in pixels to change to, if `now` does not fit.
fn smaller(now: (u32, u32), screen: (u32, u32), scale: f64) -> Option<(u32, u32)> {
    let cut = |now: u32, screen: u32, beside: f64, least: f64| {
        let most = (f64::from(screen) - beside * scale).max(least * scale);
        now.min(most as u32)
    };
    let new = (
        cut(now.0, screen.0, BESIDE.0, LEAST.0),
        cut(now.1, screen.1, BESIDE.1, LEAST.1),
    );
    (new != now).then_some(new)
}

#[cfg(test)]
#[path = "fit_tests.rs"]
mod tests;
