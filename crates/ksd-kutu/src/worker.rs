//! One thread for each source of measurements. A driver that does not answer
//! holds up its own thread and nothing else.

use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, sync_channel};
use std::thread;
use std::time::Instant;

pub struct Worker<T> {
    ask: SyncSender<()>,
    answers: Receiver<T>,
    busy: bool,
}

impl<T: Send + 'static> Worker<T> {
    /// `make` runs on the thread as well: finding a device may already hang.
    pub fn start<S>(
        make: impl FnOnce() -> S + Send + 'static,
        mut read: impl FnMut(&mut S) -> T + Send + 'static,
    ) -> Self {
        let (ask, asked) = sync_channel::<()>(1);
        let (answer, answers) = sync_channel(1);
        let work = move || {
            let mut state = make();
            while asked.recv().is_ok() {
                if answer.send(read(&mut state)).is_err() {
                    return;
                }
            }
        };
        // Without a thread nothing answers, which is what is then recorded.
        let _ = thread::Builder::new().stack_size(256 << 10).spawn(work);
        Self {
            ask,
            answers,
            busy: false,
        }
    }

    /// Asks for a new reading, unless the last question is still open.
    pub fn ask(&mut self) {
        // An answer that comes this late describes another moment.
        if self.busy && !matches!(self.answers.try_recv(), Err(TryRecvError::Empty)) {
            self.busy = false;
        }
        if !self.busy {
            self.busy = self.ask.try_send(()).is_ok();
        }
    }

    /// The answer, if it comes before `until`.
    pub fn answer(&mut self, until: Instant) -> Option<T> {
        if !self.busy {
            return None;
        }
        let left = until.saturating_duration_since(Instant::now());
        let answer = self.answers.recv_timeout(left).ok();
        self.busy = answer.is_none();
        answer
    }
}

#[cfg(test)]
#[path = "worker_tests.rs"]
mod tests;
