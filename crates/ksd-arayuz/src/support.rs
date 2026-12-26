//! The link for voluntary support. This file alone knows where it leads.
//! Paying happens on PayPal's own page in the browser, never in here.

use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// US dollars; the first one is chosen at the start.
pub const AMOUNTS: [u32; 4] = [1, 3, 5, 10];

/// Where support goes. `typed` is a page of PayPal on which the payer writes the
/// amount; it takes none from the address. `fixed` has room for one page per
/// amount, whose price PayPal itself keeps; those win once they exist.
/// `scripts/support_pages.py` compares both with PayPal before a release.
pub const PAGES: Pages = Pages {
    fixed: [None; AMOUNTS.len()],
    typed: Some("https://www.paypal.com/ncp/payment/625ELFAHCRSPA"),
};

const PLACE: &str = "https://www.paypal.com/ncp/payment/";
/// A browser that starts now may keep its opener waiting until it is closed.
const PATIENCE: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug)]
pub struct Pages {
    pub fixed: [Option<&'static str>; AMOUNTS.len()],
    pub typed: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub link: Link,
    /// The page itself asks for the chosen amount. Otherwise the payer has to
    /// write it there, and the window must say so.
    pub fixed: bool,
}

impl Pages {
    /// The page for `AMOUNTS[i]`. A page that is named twice would ask for the
    /// wrong amount at least once, so it is not opened at all.
    pub fn of(&self, i: usize) -> Option<Page> {
        let own = *self.fixed.get(i)?;
        let url = own.or(self.typed)?;
        let named = (self.fixed.iter().flatten())
            .chain(&self.typed)
            .filter(|u| **u == url);
        let link = Link::checked(url)?;
        (named.count() == 1).then_some(Page {
            link,
            fixed: own.is_some(),
        })
    }
}

/// An address that passed `checked`; nothing else can be opened.
#[derive(Clone, Debug, PartialEq)]
pub struct Link(String);

impl Link {
    /// Only a payment page of PayPal over HTTPS, with nothing added to it.
    pub fn checked(url: &str) -> Option<Self> {
        let id = url.strip_prefix(PLACE)?;
        let good = (10..=20).contains(&id.len())
            && (id.bytes()).all(|b| b.is_ascii_uppercase() || b.is_ascii_digit());
        good.then(|| Self(url.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Hands the address to the user's browser; false when none took it.
    /// Blocks for as long as `PATIENCE`.
    pub fn open(&self, opener: &str) -> bool {
        let started = Command::new(opener)
            .arg(&self.0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        let Ok(mut child) = started else { return false };
        let since = Instant::now();
        while since.elapsed() < PATIENCE {
            match child.try_wait() {
                Ok(Some(status)) => return status.success(),
                Ok(None) => thread::sleep(Duration::from_millis(50)),
                Err(_) => return false,
            }
        }
        thread::spawn(move || child.wait());
        true
    }
}

#[cfg(test)]
#[path = "support_tests.rs"]
mod tests;
