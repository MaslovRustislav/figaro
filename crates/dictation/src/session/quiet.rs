//! The system sound muted during dictation: the debt to bring it back is not forgotten after a failure.
use crate::mac::volume::{self, Silenced};
use lang::trf;
use std::time::{Duration, Instant};

const RETRY: Duration = Duration::from_secs(2);
const ATTEMPTS: u8 = 3;

#[derive(Default)]
pub(super) struct Quiet {
    guard: Option<Silenced>,
    retry_at: Option<Instant>,
    failures: u8,
}

impl Quiet {
    pub fn silence(&mut self) -> Result<(), String> {
        self.retry_at = None;
        self.failures = 0;
        // `None`: the sound is already off: if that is ours, not brought back last time, the debt stays.
        if let Some(new) = volume::silence()? {
            // The sound was on without us, so the earlier debt has nothing to bring back.
            if let Some(old) = self.guard.replace(new) {
                old.forget();
            }
        }
        Ok(())
    }

    /// Brings the sound back. `Some`: this failure must be told.
    pub fn release(&mut self) -> Option<String> {
        if self.retry_at.is_some() {
            return None;
        }
        self.attempt()
    }

    /// Repeats what failed when the time comes.
    pub fn tick(&mut self) -> Option<String> {
        if self.retry_at.is_none_or(|at| Instant::now() < at) {
            return None;
        }
        self.retry_at = None;
        self.attempt()
    }

    fn attempt(&mut self) -> Option<String> {
        let Err(why) = self.guard.as_mut()?.restore() else {
            self.guard = None;
            self.failures = 0;
            return None;
        };
        self.failures = self.failures.saturating_add(1);
        if self.failures < ATTEMPTS {
            self.retry_at = Some(Instant::now() + RETRY);
            (self.failures == 1).then(|| trf!("Could not turn the system sound back on, trying again: {why}", why = why))
        } else {
            // The debt stays: the next dictation and quitting will try again.
            Some(trf!("Could not turn the system sound back on. Turn it on yourself: {why}", why = why))
        }
    }
}
