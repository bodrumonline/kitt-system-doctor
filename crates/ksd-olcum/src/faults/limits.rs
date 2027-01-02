//! Every limit in time and number that decides what belongs together and what
//! still goes on. No page and no rule may bring its own for that: one event
//! must be the same event everywhere. The tests check them at their borders.
//!
//! | Limit | Value | What it decides |
//! |---|---|---|
//! | [`TOGETHER`] | 60 s | Records or hangs up to this far apart are one event |
//! | [`RELATED`] | 120 s | A reset answers a hang; events and crashes are named beside each other |
//! | [`AT_ONCE`] | 1 s | Lines this close are one stroke, not several |
//! | [`BESIDE`] | 5 s | Incidents of different kinds are named as "at the same time" |
//! | [`SHUTDOWN`] | 120 s | A service that fails so shortly before an orderly shutdown was ended by it |
//! | [`OFTEN`] | 3 | So many events within one start weigh more |
//! | [`BURST`] | 3 | So many strokes in a row are a burst |
//! | [`QUIET`] | 60 s | A burst is over once nothing came for this long |
//! | [`FRESH`] | 300 s | A slow run has to have written within this time |
//! | [`RECENT`] | 1800 s | The time a slow run is counted over |
//! | [`SAME_CRASH`] | 10 s | Two sources that tell of one process mean one crash |
//! | [`SAME_NAME`] | 2 s | The same where the kernel names a thread, not the process |
//! | [`LAST_WORDS`] | 10 s | What a process wrote so shortly before it crashed tells of the crash |
//! | [`AFTERMATH`] | 30 s | After the program that draws the screen crashed: what ends now can have ended with it |
//! | [`SETUP`] | 120 s | Since the start of the kernel: devices are still being set up |
//! | [`PLUGGED`] | 10 s | The same after a device was plugged in |
//! | [`SAME_INSTANT`] | 0.5 µs | Equal words of the kernel at one time are one record that is there twice |
//! | [`ROUNDED`] | 0.5 ms | The same between the log and the black box, which rounds its times |
//!
//! A recovery that failed needs none of these: one is enough to be seen.

/// Records closer together than this are one occurrence: a fault writes many
/// lines.
pub const TOGETHER: f64 = 60.0;
/// Things this close are named together, which proves no cause.
pub const RELATED: f64 = 120.0;
/// Lines written together.
pub const AT_ONCE: f64 = 1.0;
/// Incidents this close are named together; that alone proves no cause.
pub const BESIDE: f64 = 5.0;
/// A unit that fails this shortly before an orderly shutdown was ended by it.
pub const SHUTDOWN: f64 = 120.0;
/// From so many occurrences within one start a small fault counts for more.
pub const OFTEN: usize = 3;
pub const BURST: usize = 3;
pub const QUIET: f64 = 60.0;
pub const FRESH: f64 = 300.0;
pub const RECENT: f64 = 1800.0;
pub const SAME_CRASH: f64 = 10.0;
pub const SAME_NAME: f64 = 2.0;
/// The record of a crash can be older than the last line of the process, which
/// passes through a pipe.
pub const LAST_WORDS: f64 = 10.0;

/// Writing the memory of a compositor takes seconds, and only then does its
/// connection close. Being within this time is never a tie by itself.
pub const AFTERMATH: f64 = 30.0;
pub const SETUP: f64 = 120.0;
pub const PLUGGED: f64 = 10.0;
/// The journal writes its times to the microsecond. The kernel can repeat itself
/// within a quarter of a millisecond, but no two records come at one time.
pub const SAME_INSTANT: f64 = 0.000_000_5;
pub const ROUNDED: f64 = 0.000_5;

/// A burst that has not ended: at least [`BURST`] strokes, none further than
/// [`TOGETHER`] from the next, the last one less than [`QUIET`] ago. `times`
/// is in order.
pub fn burst(times: &[f64], now: f64) -> bool {
    let Some(last) = times.last() else {
        return false;
    };
    // After the clock was set back, records can lie in the future.
    if !(0.0..QUIET).contains(&(now - last)) {
        return false;
    }
    let mut strokes = 1;
    let mut stroke = *last;
    for t in times.iter().rev() {
        let gap = stroke - t;
        if gap > TOGETHER {
            break;
        }
        if gap >= AT_ONCE {
            strokes += 1;
            stroke = *t;
        }
    }
    strokes >= BURST
}

/// A slow run up to now: at least three records within [`RECENT`], spread over
/// [`TOGETHER`] or more, the last one within [`FRESH`].
pub fn run(times: &[f64], now: f64) -> bool {
    let recent = |t: &&f64| (0.0..=RECENT).contains(&(now - **t));
    let (Some(last), Some(first)) = (times.last(), times.iter().find(recent)) else {
        return false;
    };
    times.iter().filter(recent).count() >= 3
        && (0.0..=FRESH).contains(&(now - last))
        && last - first >= TOGETHER
}

#[cfg(test)]
#[path = "limits_tests.rs"]
mod tests;
