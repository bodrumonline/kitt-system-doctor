//! Carries repair plans out on Linux. [`Session::prepare`] checks a plan and
//! measures, [`Session::run`] does what the user approved and measures again.
//! Nothing here starts on its own.

mod diary;
#[cfg(test)]
mod fixture;
mod inspect;
mod machine;
mod session;
mod undo;

pub use diary::{Diary, Entry};
pub use inspect::differences;
pub use machine::Linux;
pub use session::{Notice, Refused, Run, SECONDS, Session, Stage, load, read, request, risk};
pub use undo::describe;
