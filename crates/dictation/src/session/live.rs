//! Typing while speaking. Erasing and adding is allowed only while everything is as it was: the same app, not
//! a password, and the person has pressed nothing.
use super::cancel::Tickets;
use super::delivery::{self, Memory};
use super::worker::Job;
use super::Outcome;
use crate::engine::{self, Recognizer};
use crate::mac::{paste, permissions};
use crate::timing::SILENCE_DB;
use crate::{audio, text};
use lang::tr;
use std::sync::atomic::{AtomicU64, Ordering};

/// In a long erasing the app and the field are checked again once per this many presses; the person's input, before
/// every one.
const FIELD_CHECK_EVERY: usize = 8;

/// What was typed while the person was still speaking.
pub(super) struct Live {
    pub session: u64,
    pid: i32,
    /// The number of the person's last input when the typing started: after their input we touch nothing.
    input: u64,
    /// What stood before the caret before us.
    previous: Option<char>,
    heard: String,
    /// Exactly what we have typed by now.
    typed: String,
    stopped: bool,
}

#[derive(Debug, PartialEq)]
pub(super) enum Rollback {
    /// Nothing of ours is left in the text.
    Clean,
    /// It cannot be removed: what was typed stayed.
    Left,
}

/// Whether the next step of a long edit may be made.
fn step_guard<'a>(revision: &'a AtomicU64, input: u64, pid: i32, every: usize, wanted: &'a dyn Fn() -> bool) -> impl FnMut(usize) -> bool + 'a {
    move |step| {
        // First the question to the app (it is not instant), then the person's input and cancellation, right before the press.
        let place = step % every != 0 || paste::front().is_some_and(|t| t.pid == pid && t.is_plain());
        place && revision.load(Ordering::SeqCst) == input && wanted()
    }
}

impl Live {
    fn new(session: u64, pid: i32, input: u64) -> Live {
        Live { session, pid, input, previous: None, heard: String::new(), typed: String::new(), stopped: false }
    }

    pub fn has_text(&self) -> bool {
        !self.typed.is_empty()
    }

    /// Whether we may still type and erase.
    fn untouched(&self, revision: &AtomicU64) -> bool {
        !self.stopped
            && revision.load(Ordering::SeqCst) == self.input
            && paste::front().is_some_and(|t| t.pid == self.pid && t.is_plain())
    }

    /// Types more. `false`: interrupted; what was typed is counted anyway.
    fn type_more(&mut self, more: &str, revision: &AtomicU64, wanted: &dyn Fn() -> bool) -> bool {
        let result = paste::type_text(more, &mut step_guard(revision, self.input, self.pid, 1, wanted));
        self.typed.push_str(&more[..result.err().unwrap_or(more.len())]);
        result.is_ok()
    }

    /// Erases the last `count` visible characters. `false`: interrupted; what was erased is counted anyway.
    fn erase(&mut self, count: usize, revision: &AtomicU64, wanted: &dyn Fn() -> bool) -> bool {
        let result = paste::press_delete(count, &mut step_guard(revision, self.input, self.pid, FIELD_CHECK_EVERY, wanted));
        let kept = text::without_last(&self.typed, result.err().unwrap_or(count)).len();
        self.typed.truncate(kept);
        result.is_ok()
    }

    /// Removes everything typed. After the end of the dictation it presses nothing.
    pub fn roll_back(mut self, revision: &AtomicU64, tickets: &Tickets) -> Rollback {
        if !self.has_text() {
            return Rollback::Clean;
        }
        let wanted = || !tickets.is_shut_down();
        let count = text::backspaces(&self.typed);
        if wanted() && self.untouched(revision) && self.erase(count, revision, &wanted) {
            Rollback::Clean
        } else {
            Rollback::Left
        }
    }
}

/// Recognizes what has been said by now and types the words it is sure of.
pub(super) fn partial(recognizer: &mut Recognizer, job: &Job, revision: &AtomicU64, live: &mut Option<Live>) {
    let wanted = || !job.ticket.is_cancelled();
    if !wanted() {
        return;
    }
    if live.as_ref().is_none_or(|l| l.session != job.session) {
        let Some(target) = job.target.as_ref().filter(|t| t.is_plain()) else { return };
        *live = Some(Live::new(job.session, target.pid, revision.load(Ordering::SeqCst)));
    }
    let Some(live) = live.as_mut() else { return };
    if live.stopped || !permissions::accessibility() {
        return;
    }
    let pcm = audio::to_engine_rate(&job.samples, job.rate);
    if audio::loudest_window_db(&pcm, audio::ENGINE_RATE) < SILENCE_DB {
        return;
    }
    let Ok(plan) = engine::plan(&job.settings) else { return };
    let Ok(heard) = delivery::recognize(recognizer, &plan, &pcm, job.ticket.flag()) else { return };
    let heard = text::speech_only(&heard);
    let stable = text::stable_words(&live.heard, &heard);
    live.heard = heard;
    if stable.is_empty() {
        return;
    }
    if live.typed.is_empty() {
        live.previous = paste::preceding_char().unwrap_or_default();
    }
    let ready = text::continuing(&stable, live.previous);
    // We only add. If recognition changed its mind about the beginning, the final text will correct it.
    let Some(more) = ready.strip_prefix(&live.typed).filter(|m| !m.is_empty()) else { return };
    if !wanted() {
        return;
    }
    let typed = live.untouched(revision) && live.type_more(more, revision, &wanted);
    // Cancellation does not stand in the way of the later clean-up, but everything else forbids touching anything.
    if !typed && wanted() {
        live.stopped = true;
    }
}

/// Finishes what was typed while speaking: corrects the tail or, if someone interfered, puts everything on the clipboard.
/// Takes `typed` away, except on cancellation: then the caller removes what was typed.
pub(super) fn finish_typed(typed: &mut Option<Live>, job: &Job, said: &str, revision: &AtomicU64, memory: &mut Memory) -> Outcome {
    let wanted = || !job.ticket.is_cancelled();
    // While we wait, the person may have clicked another field or started typing, so the checks come after.
    paste::wait_modifiers_released();
    if !wanted() {
        return Outcome::Cancelled;
    }
    if let Some(live) = typed.as_mut() {
        if live.untouched(revision) {
            let ready = text::continuing(said, live.previous);
            let (erase, more) = text::correction(&live.typed, &ready);
            if live.erase(erase, revision, &wanted) && live.type_more(&more, revision, &wanted) {
                *memory = ready.chars().next_back().map(|c| (live.pid, c, live.input));
                *typed = None;
                return Outcome::Pasted;
            }
            if !wanted() {
                return Outcome::Cancelled;
            }
        }
    }
    *typed = None;
    delivery::copy(job, said, tr!("Part of it is already typed. The whole text is copied"))
}
