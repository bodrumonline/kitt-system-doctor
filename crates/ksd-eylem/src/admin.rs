//! Runs one command and can be stopped while it waits, for example for the
//! administrator's password. The desktop asks for that; this program never
//! sees it.

use std::io::{self, Read};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The user closed the password question or is not allowed to.
    Declined,
    /// systemd gave up waiting for the password, which it does after 25 s.
    Late,
    Cancelled,
    /// A program it needs is not installed.
    Missing,
    Other(String),
}

/// As the user could type it.
pub fn shown(program: &str, args: &[String]) -> String {
    let quoted = args.iter().map(|a| {
        let plain = |c: char| c.is_ascii_alphanumeric() || "-_.@:=%/".contains(c);
        if !a.is_empty() && a.chars().all(plain) {
            a.clone()
        } else {
            format!("'{}'", a.replace('\'', "'\\''"))
        }
    });
    format!("{program} {}", quoted.collect::<Vec<_>>().join(" "))
}

/// Exit code, output and errors of a finished command.
pub struct Ended {
    pub code: Option<i32>,
    pub out: String,
    pub err: String,
}

/// Blocks until the command ends or `stop` is set. The command also ends when
/// the calling thread does.
pub fn wait_for(program: &str, args: &[String], stop: &AtomicBool) -> Result<Ended, Failure> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .env("LC_ALL", "C.UTF-8")
        // Waits longer than systemd does for the password, or systemctl would
        // leave while its order can still be carried out.
        .env("SYSTEMD_BUS_TIMEOUT", "300")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // SAFETY: prctl is async-signal-safe and takes no pointers here.
    unsafe {
        cmd.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
            Ok(())
        });
    }
    let other = |e: io::Error| match e.kind() {
        io::ErrorKind::NotFound => Failure::Missing,
        _ => Failure::Other(e.to_string()),
    };
    let mut child = cmd.spawn().map_err(other)?;
    let read = |pipe: Option<Box<dyn Read + Send>>| {
        thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(mut p) = pipe {
                let _ = p.read_to_end(&mut bytes);
            }
            String::from_utf8_lossy(&bytes).trim().to_string()
        })
    };
    let out = read(child.stdout.take().map(|p| Box::new(p) as _));
    let err = read(child.stderr.take().map(|p| Box::new(p) as _));
    let status = loop {
        if stop.load(Ordering::Relaxed) {
            // Refused once it runs as administrator; then its own limit ends it.
            if child.kill().is_ok() {
                let _ = child.wait();
            }
            return Err(Failure::Cancelled);
        }
        match child.try_wait().map_err(other)? {
            Some(s) => break s,
            None => thread::sleep(Duration::from_millis(20)),
        }
    };
    let text = |t: thread::JoinHandle<String>| t.join().unwrap_or_default();
    Ok(Ended {
        code: status.code(),
        out: text(out),
        err: text(err),
    })
}

/// The same command with administrator rights, for this one time.
pub fn run(program: &str, args: &[String], stop: &AtomicBool) -> Result<String, Failure> {
    let mut all = vec![program.to_string()];
    all.extend_from_slice(args);
    let done = wait_for("pkexec", &all, stop)?;
    match done.code {
        Some(0) => Ok(done.out),
        Some(126 | 127) => Err(Failure::Declined),
        _ => {
            let last = done.err.lines().last().unwrap_or_default();
            Err(Failure::Other(last.to_string()))
        }
    }
}

#[cfg(test)]
#[path = "admin_tests.rs"]
mod tests;
