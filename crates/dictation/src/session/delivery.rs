//! The final text: recognize, correct if wanted, and hand over: insert, type or copy.
//! Before every action visible from outside, it is checked whether the person has changed their mind.
use super::early::Heard;
use super::live::{self, Live};
use super::worker::Job;
use super::{Command, Flight, Outcome};
use crate::engine::{self, Plan, Recognizer};
use crate::mac::{paste, permissions};
use crate::settings::{EngineChoice, HudPosition, Settings};
use crate::timing::recognition_watchdog_s;
use crate::{audio, text};
use lang::tr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// What was inserted last time: the app, the last character, the number of the last input.
pub(super) type Memory = Option<(i32, char, u64)>;

pub(super) struct Delivery<'a> {
    pub revision: &'a AtomicU64,
    pub memory: &'a mut Memory,
    pub tell: &'a dyn Fn(Command),
}

pub(super) fn recognize(recognizer: &mut Recognizer, plan: &Plan, pcm: &[f32], cancel: &Arc<AtomicBool>) -> Result<String, String> {
    let seconds = pcm.len() as f64 / audio::ENGINE_RATE as f64;
    let limit = recognition_watchdog_s(seconds, matches!(plan, Plan::Whisper { .. }));
    recognizer.transcribe(plan, pcm, cancel, limit)
}

/// What was said as text, or how it all ended instead of text. The early text is taken instead of recognizing
/// again if the engine is still the same; `used` says whether it was.
fn transcript(recognizer: &mut Recognizer, job: &Job, pcm: &[f32], early: Option<Heard>, used: &mut bool) -> Result<String, Outcome> {
    let cancel = job.ticket.flag();
    let stop_if_cancelled = || if job.ticket.is_cancelled() { Err(Outcome::Cancelled) } else { Ok(()) };
    stop_if_cancelled()?;
    let plan = engine::plan(&job.settings).map_err(Outcome::Failed)?;
    let early = early.filter(|h| h.plan == plan).map(|h| Ok::<_, String>(h.text));
    *used = early.is_some();
    let said = match early.unwrap_or_else(|| recognize(recognizer, &plan, pcm, cancel)) {
        Ok(said) => text::speech_only(&said),
        // The program's own or Apple's failed: in automatic mode we try the others.
        Err(why) => {
            stop_if_cancelled()?;
            let others: &[EngineChoice] = match plan {
                _ if job.settings.engine != EngineChoice::Automatic => &[],
                Plan::Quick { .. } => &[EngineChoice::Apple, EngineChoice::Whisper],
                Plan::Apple { .. } => &[EngineChoice::Whisper],
                Plan::Whisper { .. } => &[],
            };
            let backup = others.iter().find_map(|engine| {
                let plan = engine::plan(&Settings { engine: *engine, ..job.settings.clone() }).ok()?;
                recognize(recognizer, &plan, pcm, cancel).ok()
            });
            match backup {
                Some(said) => said,
                None => {
                    stop_if_cancelled()?;
                    return Err(Outcome::Failed(why));
                }
            }
        }
    };
    stop_if_cancelled()?;
    if said.trim().is_empty() {
        return Err(Outcome::Failed(tr!("No words were heard. Try speaking a little louder").into()));
    }
    Ok(said)
}

/// Puts the words on the clipboard and says why they were not inserted.
pub(super) fn copy(job: &Job, said: &str, why: &str) -> Outcome {
    if job.ticket.is_cancelled() {
        Outcome::Cancelled
    } else if paste::write_text(said, false) {
        Outcome::Copied(why.into())
    } else {
        Outcome::Failed(tr!("Could not write to the clipboard").into())
    }
}

impl Delivery<'_> {
    /// Returns the outcome, what was said and whether the early text was it. `typed` is what was typed while
    /// speaking: if it is still here afterwards, the caller must clean it up.
    pub fn process(&mut self, recognizer: &mut Recognizer, job: &Job, typed: &mut Option<Live>, early: Option<Heard>) -> (Outcome, String, bool) {
        let pcm = audio::to_engine_rate(&job.samples, job.rate);
        let mut used = false;
        let said = match transcript(recognizer, job, &pcm, early, &mut used) {
            Ok(said) => said,
            Err(outcome) => return (outcome, String::new(), used),
        };
        // Handed to the program, not inserted: also "done", but without input.
        let outcome = if job.test || job.settings.hand_over {
            Outcome::Pasted
        } else if typed.is_some() {
            live::finish_typed(typed, job, &said, self.revision, self.memory)
        } else {
            self.insert(job, &said, audio::loudest_window_db(&pcm, audio::ENGINE_RATE))
        };
        match outcome {
            Outcome::Cancelled => (outcome, String::new(), used),
            _ => (outcome, said, used),
        }
    }

    fn insert(&mut self, job: &Job, said: &str, loudest_db: f32) -> Outcome {
        if job.ticket.is_cancelled() {
            return Outcome::Cancelled;
        }
        let mut now = paste::front();
        // While recognition was going on, another app was opened: we go back to where the dictation started.
        if let (Some(pressed), Some(front)) = (job.target.as_ref(), now.as_ref()) {
            let may = !job.settings.copy_only && pressed.is_plain() && permissions::accessibility();
            if may && pressed.pid != front.pid && paste::bring_back(pressed.pid) {
                now = paste::front();
            }
        }
        match paste::route(job.settings.copy_only, permissions::accessibility(), job.target.as_ref(), now.as_ref()) {
            paste::Route::Refuse(why) => Outcome::Failed(why),
            paste::Route::Copy(why) => copy(job, said, if job.settings.copy_only { tr!("Copied") } else { &why }),
            paste::Route::Paste => self.paste_into(job, said, now.map(|t| t.pid).unwrap_or_default(), loudest_db),
        }
    }

    fn paste_into(&mut self, job: &Job, said: &str, pid: i32, loudest_db: f32) -> Outcome {
        let input = self.revision.load(Ordering::SeqCst);
        let previous = match paste::preceding_char() {
            Some(known) => known,
            // The app does not say what is before the caret: we continue the last insertion if nothing has been typed since.
            None => self.memory.filter(|(p, _, r)| *p == pid && *r == input).map(|(_, c, _)| c),
        };
        let ready = text::continuing(said, previous);
        if !job.ticket.is_cancelled() {
            self.take_off(job, &ready, loudest_db);
        }
        // While the words were flying and while we wait for the keys to be released, the person may have changed their
        // mind or gone to another app or to a password field.
        let mut may = || paste::front().is_some_and(|t| t.pid == pid && t.is_plain()) && !job.ticket.is_cancelled();
        let pasted = paste::paste(&ready, job.settings.restore_clipboard, self.revision, &mut may);
        if let Some(problem) = pasted.clipboard_problem {
            (self.tell)(Command::Warn(problem));
        }
        match pasted.delivery {
            paste::Delivery::Sent => {
                *self.memory = ready.chars().next_back().map(|c| (pid, c, input));
                Outcome::Pasted
            }
            paste::Delivery::Held => held_back(job, said, pid),
            paste::Delivery::InClipboard => Outcome::Copied(tr!("Could not press ⌘V: the text is on the clipboard, press ⌘V").into()),
            paste::Delivery::Failed(why) => Outcome::Failed(why),
        }
    }

    /// Starts the "word flight" and waits until the first one arrives. If the program does not say where the caret is,
    /// or the flight is turned off, the text is inserted at once.
    fn take_off(&self, job: &Job, text: &str, loudest_db: f32) {
        if !job.settings.flying_words || job.settings.hud_position == HudPosition::Off || crate::mac::reduce_motion() {
            return;
        }
        // The caret, or for programs that keep silent about it, the input line in their field or window: the words fly everywhere.
        let Some((caret, field)) = paste::landing() else { return };
        static NUMBER: AtomicU64 = AtomicU64::new(0);
        let number = NUMBER.fetch_add(1, Ordering::SeqCst) + 1;
        let text = text.trim().to_string();
        let pieces = crate::flight::pieces(&text).len();
        let clock = std::sync::Arc::new(crate::flight::Clock::default());
        let flight = Flight { number, text, caret, field, intensity: crate::flight::intensity(loudest_db), clock: clock.clone() };
        (self.tell)(Command::Fly(Box::new(flight)));
        // The text appears when the last piece lands, counted from the real takeoff; if they did not take off, we insert at once.
        clock.wait_for_landing(pieces, Duration::from_secs_f64(crate::flight::TAKEOFF_PATIENCE_S), &|| job.ticket.is_cancelled());
    }
}

/// Why inserting became impossible at the last moment, and what to do then.
fn held_back(job: &Job, said: &str, pid: i32) -> Outcome {
    if job.ticket.is_cancelled() {
        return Outcome::Cancelled;
    }
    match paste::front() {
        Some(t) if t.is_secure() => Outcome::Failed(tr!("A password field: not inserted").into()),
        Some(t) if t.pid == pid => copy(job, said, paste::unchecked_field()),
        _ => copy(job, said, tr!("The app was switched: copied, press ⌘V")),
    }
}
