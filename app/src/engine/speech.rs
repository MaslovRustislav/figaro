//! The person speaks while the agent works. The ear tells of it, and a task whose pilot listens
//! takes heed: while they speak no new step begins, for it may be the very one they are about to
//! change; once they have said something, the steps left are not done and no pause is waited out.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::time::Duration;

/// A step waits for the person to finish speaking for so long at the most.
pub const SPEAKS: Duration = Duration::from_secs(30);

#[derive(Debug, Default)]
pub struct Speech {
    speaks: AtomicBool,
    said: AtomicBool,
    /// Tasks that take what is said on their way.
    tasks: AtomicU32,
}

impl Speech {
    /// `speaks`: the key is held, or the words are being recognized. `said`: words wait for the pilot.
    pub fn now(&self, speaks: bool, said: bool) {
        self.said.store(said, SeqCst);
        self.speaks.store(speaks, SeqCst);
    }

    pub fn begin_task(&self) {
        self.tasks.fetch_add(1, SeqCst);
    }

    pub fn end_task(&self) {
        self.tasks.fetch_sub(1, SeqCst);
    }

    /// The next step waits: they are speaking.
    pub fn holds(&self) -> bool {
        self.tasks.load(SeqCst) > 0 && self.speaks.load(SeqCst)
    }

    /// The steps left are out of date: they have said something.
    pub fn cuts(&self) -> bool {
        self.tasks.load(SeqCst) > 0 && self.said.load(SeqCst)
    }
}
