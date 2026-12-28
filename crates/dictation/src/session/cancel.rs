//! Cancellation that all threads see. Every recording has its own ticket: while it is valid, the recording can
//! be recognized, typed and inserted. A ticket can be revoked from any thread and at once.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

#[derive(Clone, Debug, Default)]
pub(super) struct Ticket(Arc<AtomicBool>);

impl Ticket {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }

    /// The "stop" sign for recognition.
    pub fn flag(&self) -> &Arc<AtomicBool> {
        &self.0
    }
}

/// All issued tickets on which something may still happen.
#[derive(Default)]
pub(super) struct Tickets {
    issued: Mutex<Vec<Weak<AtomicBool>>>,
    closed: AtomicBool,
}

impl Tickets {
    fn issued(&self) -> MutexGuard<'_, Vec<Weak<AtomicBool>>> {
        // A list of weak references cannot be left half broken.
        self.issued.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A new ticket; after [`Tickets::shut_down`] it is revoked from the start.
    pub fn issue(&self) -> Ticket {
        let mut issued = self.issued();
        let ticket = Ticket::default();
        if self.is_shut_down() {
            ticket.cancel();
        }
        issued.retain(|t| t.strong_count() > 0);
        issued.push(Arc::downgrade(&ticket.0));
        ticket
    }

    pub fn cancel_all(&self) {
        for ticket in self.issued().iter().filter_map(Weak::upgrade) {
            ticket.store(true, Ordering::SeqCst);
        }
    }

    /// The dictation is ending: any input is forbidden, also the cleaning up of what was typed.
    pub fn shut_down(&self) {
        self.closed.store(true, Ordering::SeqCst);
        self.cancel_all();
    }

    pub fn is_shut_down(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelling_reaches_every_copy_but_not_later_tickets() {
        let tickets = Tickets::default();
        let first = tickets.issue();
        let copy = first.clone();
        tickets.cancel_all();
        assert!(copy.is_cancelled());
        assert!(!tickets.issue().is_cancelled());
        tickets.shut_down();
        assert!(tickets.issue().is_cancelled() && tickets.is_shut_down());
    }
}
