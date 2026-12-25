//! Work that may take long and therefore runs beside the window.

use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;

pub struct Task<T>(Receiver<T>);

impl<T: Send + 'static> Task<T> {
    pub fn run(work: impl FnOnce() -> T + Send + 'static) -> Self {
        let (send, done) = channel();
        thread::spawn(move || {
            // Nobody listens any more when the page has moved on.
            let _ = send.send(work());
        });
        Self(done)
    }

    /// Takes the result out of `slot` once it is there.
    pub fn take(slot: &mut Option<Self>) -> Option<T> {
        match slot.as_ref()?.0.try_recv() {
            Ok(v) => {
                *slot = None;
                Some(v)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                *slot = None;
                None
            }
        }
    }
}
