use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::time::{Duration, Instant};

use ksd_olcum::processes::{ProcId, start_ticks};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    Terminate,
    Kill,
    Suspend,
    Resume,
}

impl Signal {
    fn number(self) -> i32 {
        match self {
            Signal::Terminate => libc::SIGTERM,
            Signal::Kill => libc::SIGKILL,
            Signal::Suspend => libc::SIGSTOP,
            Signal::Resume => libc::SIGCONT,
        }
    }
}

/// The descriptor pins whatever runs under the PID now; comparing the start
/// time afterwards proves it is still the process the user saw, so a reused
/// PID is never hit.
pub(crate) fn open(target: ProcId) -> io::Result<OwnedFd> {
    // SAFETY: pidfd_open takes integers only; the result is checked below.
    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, target.pid, 0) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `fd` was just returned by the kernel and has no other owner.
    let fd = unsafe { OwnedFd::from_raw_fd(fd as i32) };
    if start_ticks(target.pid) != Some(target.start_ticks) {
        return Err(io::Error::from_raw_os_error(libc::ESRCH));
    }
    Ok(fd)
}

/// Signal exactly the process the user saw.
pub fn signal(target: ProcId, signal: Signal) -> io::Result<()> {
    let fd = open(target)?;
    // SAFETY: `fd` is open for the duration of the call; a null siginfo is
    // documented as "behave like kill(2)".
    let r = unsafe {
        libc::syscall(
            libc::SYS_pidfd_send_signal,
            fd.as_raw_fd(),
            signal.number(),
            std::ptr::null::<libc::siginfo_t>(),
            0,
        )
    };
    if r < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Those of `targets` that still run after at most `patience`. A process may
/// ignore the request to end, or take its time to save something.
pub fn still_running(targets: &[ProcId], patience: Duration) -> io::Result<Vec<ProcId>> {
    let end = Instant::now() + patience;
    let mut left = Vec::new();
    for target in targets {
        let fd = match open(*target) {
            Ok(fd) => fd,
            Err(e) if e.raw_os_error() == Some(libc::ESRCH) => continue,
            Err(e) => return Err(e),
        };
        if !ended(&fd, end)? {
            left.push(*target);
        }
    }
    Ok(left)
}

fn ended(fd: &OwnedFd, end: Instant) -> io::Result<bool> {
    loop {
        let mut p = libc::pollfd {
            fd: fd.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        let ms = end.saturating_duration_since(Instant::now()).as_millis() as i32;
        // SAFETY: `p` is one valid pollfd for the duration of the call.
        match unsafe { libc::poll(&mut p, 1, ms) } {
            0 => return Ok(false),
            1.. => return Ok(true),
            _ => {
                let e = io::Error::last_os_error();
                if e.kind() != io::ErrorKind::Interrupted {
                    return Err(e);
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "process_tests.rs"]
mod tests;
