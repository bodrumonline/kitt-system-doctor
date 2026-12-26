//! Ends the recorder in order when it is asked to.

use std::time::Duration;

const SIGNALS: [libc::c_int; 3] = [libc::SIGTERM, libc::SIGINT, libc::SIGHUP];

pub struct Stop(libc::sigset_t);

impl Stop {
    /// To be called before any thread is started: those inherit it. From then on
    /// the signals no longer end the program, only [`Stop::wait`] sees them.
    pub fn listen() -> Self {
        // SAFETY: the set is filled in by sigemptyset before it is read; both
        // calls get valid pointers and SIGNALS holds valid numbers.
        unsafe {
            let mut set = std::mem::zeroed();
            libc::sigemptyset(&mut set);
            for s in SIGNALS {
                libc::sigaddset(&mut set, s);
            }
            libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut());
            Self(set)
        }
    }

    /// Whether a signal to stop came within `time`.
    pub fn wait(&self, time: Duration) -> bool {
        let t = libc::timespec {
            tv_sec: time.as_secs() as libc::time_t,
            tv_nsec: time.subsec_nanos().into(),
        };
        // SAFETY: the set and the time are valid, no information is asked for.
        // Anything but a signal of the set gives a negative number.
        unsafe { libc::sigtimedwait(&self.0, std::ptr::null_mut(), &t) > 0 }
    }
}
