//! Short-lived helper commands that never outlive the program.

use std::io::Read;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::reading::Why;

/// Standard output of `program`, or why there is none. The command is ended
/// after `limit`, and by the kernel if the calling thread ends first.
pub fn output(program: &str, args: &[&str], limit: Duration) -> Result<String, Why> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    tie(&mut cmd);
    let mut child = cmd.spawn().map_err(|e| Why::from(&e))?;
    let mut pipe = child.stdout.take().ok_or(Why::ReadFailed)?;
    // Read on the side: a full pipe would block the command for good.
    let reader = thread::spawn(move || {
        let mut out = Vec::new();
        let _ = pipe.read_to_end(&mut out);
        out
    });
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if started.elapsed() < limit => thread::sleep(Duration::from_millis(5)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Why::TimedOut);
            }
        }
    };
    let out = reader.join().map_err(|_| Why::ReadFailed)?;
    if status.success() {
        Ok(String::from_utf8_lossy(&out).into_owned())
    } else {
        Err(Why::ReadFailed)
    }
}

/// Has the kernel end the command when the thread that starts it ends.
pub fn tie(cmd: &mut Command) {
    // SAFETY: prctl is async-signal-safe and takes no pointers here.
    unsafe {
        cmd.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
            Ok(())
        });
    }
}

#[cfg(test)]
#[path = "run_tests.rs"]
mod tests;
