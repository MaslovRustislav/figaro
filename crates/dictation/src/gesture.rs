//! What the dictation key does. A pure state machine: it is told what happened and when, and it answers
//! what to do with the recording. It knows nothing about the keyboard.
use crate::timing::*;
use lang::tr;
use serde::{Deserialize, Serialize};

/// The key modes; the first is the default.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    #[default]
    HoldOrDoubleTap,
    Hold,
    Tap,
    DoubleTap,
}

impl Mode {
    pub const ALL: [Mode; 4] = [Mode::HoldOrDoubleTap, Mode::Hold, Mode::Tap, Mode::DoubleTap];

    pub fn title(self) -> &'static str {
        match self {
            Mode::HoldOrDoubleTap => tr!("Hold or double press"),
            Mode::Hold => tr!("Hold"),
            Mode::Tap => tr!("Press"),
            Mode::DoubleTap => tr!("Double press"),
        }
    }

    pub fn caption(self) -> &'static str {
        match self {
            Mode::HoldOrDoubleTap => tr!("Hold the key and speak, or press it twice to dictate hands-free"),
            Mode::Hold => tr!("Speak while the key is down; release it and the text is inserted"),
            Mode::Tap => tr!("One press starts dictation, the next inserts the text"),
            Mode::DoubleTap => tr!("Two presses start dictation, one more inserts the text"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    /// The whole shortcut is pressed.
    TriggerDown,
    /// The shortcut is released.
    TriggerUp,
    /// Something else is pressed (another key, a mouse button, an extra modifier).
    Other,
    /// The cancel shortcut is pressed.
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Start recording without showing anything yet.
    Begin,
    /// This really is dictation: show the indicator and play the sound.
    Reveal,
    /// The recording is over: recognize and insert.
    Finish,
    /// Quietly throw the recording away (an accidental press).
    Discard,
    /// The user cancelled the dictation.
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Idle,
    /// The key is down; `revealed`: the indicator is already shown.
    Down { since: u64, revealed: bool },
    /// A short press has been released, waiting for the second.
    AwaitSecond { released: u64 },
    /// Dictation without holding; `held`: the key is not released yet.
    Locked { held: bool },
    /// Do nothing until the key is released.
    Blocked,
}

#[derive(Debug)]
pub struct Gesture {
    /// Set only at creation: changing the mode in the middle of a gesture would leave it in a state that
    /// does not exist in the new mode.
    mode: Mode,
    state: State,
    recording: bool,
}

impl Gesture {
    pub fn new(mode: Mode) -> Self {
        Gesture { mode, state: State::Idle, recording: false }
    }

    pub fn is_recording(&self) -> bool {
        self.recording
    }

    /// Dictation is going on without holding the key.
    pub fn is_locked(&self) -> bool {
        matches!(self.state, State::Locked { .. })
    }

    /// The recording did not end by the key (a microphone error, a button in the window). Calling it again
    /// changes nothing: until the key is released, a new dictation does not start.
    pub fn reset(&mut self) {
        self.recording = false;
        self.state = match self.state {
            State::Down { .. } | State::Locked { held: true } | State::Blocked => State::Blocked,
            _ => State::Idle,
        };
    }

    fn begin(&mut self, out: &mut Vec<Action>) {
        if !self.recording {
            self.recording = true;
            out.push(Action::Begin);
        }
    }

    fn end(&mut self, action: Action, out: &mut Vec<Action>) {
        if self.recording {
            self.recording = false;
            out.push(action);
        }
    }

    pub fn input(&mut self, input: Input, now: u64) -> Vec<Action> {
        let mut out = self.tick(now);
        match (self.state, input) {
            (State::Idle, Input::TriggerDown) => {
                // In the double press mode the first press does not start anything yet.
                if self.mode != Mode::DoubleTap {
                    self.begin(&mut out);
                }
                self.state = State::Down { since: now, revealed: false };
            }
            (State::Down { since, revealed }, Input::TriggerUp) => {
                let long = now.saturating_sub(since) >= MINIMUM_HOLD_MS;
                match self.mode {
                    Mode::Hold => {
                        self.end(if long { Action::Finish } else { Action::Discard }, &mut out);
                        self.state = State::Idle;
                    }
                    Mode::HoldOrDoubleTap => {
                        if long {
                            self.end(Action::Finish, &mut out);
                            self.state = State::Idle;
                        } else {
                            self.state = State::AwaitSecond { released: now };
                        }
                    }
                    Mode::Tap => {
                        if !revealed {
                            out.push(Action::Reveal);
                        }
                        self.state = State::Locked { held: false };
                    }
                    Mode::DoubleTap => {
                        self.state = if long { State::Idle } else { State::AwaitSecond { released: now } };
                    }
                }
            }
            (State::AwaitSecond { .. }, Input::TriggerDown) => {
                self.begin(&mut out);
                out.push(Action::Reveal);
                self.state = State::Locked { held: true };
            }
            (State::AwaitSecond { .. }, Input::Other) => {
                self.end(Action::Discard, &mut out);
                self.state = State::Idle;
            }
            // Another press in the first moments: this is an ordinary keyboard shortcut, not dictation.
            (State::Down { since, .. }, Input::Other) if now.saturating_sub(since) < MINIMUM_HOLD_MS => {
                self.end(Action::Discard, &mut out);
                self.state = State::Blocked;
            }
            (State::Down { revealed, .. }, Input::Cancel) => {
                self.end(if revealed { Action::Cancel } else { Action::Discard }, &mut out);
                self.state = State::Blocked;
            }
            (State::AwaitSecond { .. }, Input::Cancel) => {
                self.end(Action::Discard, &mut out);
                self.state = State::Idle;
            }
            (State::Locked { .. }, Input::TriggerUp) => self.state = State::Locked { held: false },
            (State::Locked { held: false }, Input::TriggerDown) => {
                self.end(Action::Finish, &mut out);
                self.state = State::Blocked;
            }
            (State::Locked { held }, Input::Cancel) => {
                self.end(Action::Cancel, &mut out);
                self.state = if held { State::Blocked } else { State::Idle };
            }
            (State::Blocked, Input::TriggerUp) => self.state = State::Idle,
            _ => {}
        }
        out
    }

    /// Called by the clock: show the indicator after the delay, stop waiting for the second press.
    pub fn tick(&mut self, now: u64) -> Vec<Action> {
        let mut out = Vec::new();
        match self.state {
            State::Down { since, revealed: false } if self.recording => {
                // Where a short press dictates nothing, the indicator does not flash before the delay is over.
                let wait = if self.mode == Mode::Tap { MINIMUM_HOLD_MS } else { REVEAL_GRACE_MS };
                if now.saturating_sub(since) >= wait {
                    out.push(Action::Reveal);
                    self.state = State::Down { since, revealed: true };
                }
            }
            State::AwaitSecond { released } if now.saturating_sub(released) > DOUBLE_TAP_WINDOW_MS => {
                self.end(Action::Discard, &mut out);
                self.state = State::Idle;
            }
            _ => {}
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Action::*;
    use Input::*;

    #[test]
    fn hold_finishes_after_minimum() {
        let mut g = Gesture::new(Mode::Hold);
        assert_eq!(g.input(TriggerDown, 0), vec![Begin]);
        assert_eq!(g.tick(40), vec![Reveal]);
        assert_eq!(g.input(TriggerUp, 900), vec![Finish]);
    }

    #[test]
    fn short_hold_is_discarded() {
        let mut g = Gesture::new(Mode::Hold);
        g.input(TriggerDown, 0);
        assert_eq!(g.input(TriggerUp, 299), vec![Reveal, Discard]);
    }

    #[test]
    fn double_tap_locks_and_next_press_finishes() {
        let mut g = Gesture::new(Mode::HoldOrDoubleTap);
        g.input(TriggerDown, 0);
        g.input(TriggerUp, 100);
        assert_eq!(g.input(TriggerDown, 300), vec![Reveal]);
        assert!(g.input(TriggerUp, 380).is_empty());
        assert!(g.input(Other, 1000).is_empty());
        assert_eq!(g.input(TriggerDown, 5000), vec![Finish]);
    }

    #[test]
    fn single_tap_is_discarded_after_window() {
        let mut g = Gesture::new(Mode::HoldOrDoubleTap);
        g.input(TriggerDown, 0);
        g.input(TriggerUp, 100);
        assert_eq!(g.tick(401), vec![Discard]);
    }

    #[test]
    fn typing_with_the_modifier_is_not_dictation() {
        let mut g = Gesture::new(Mode::HoldOrDoubleTap);
        g.input(TriggerDown, 0);
        assert_eq!(g.input(Other, 120), vec![Reveal, Discard]);
        assert!(g.input(TriggerUp, 200).is_empty());
    }

    #[test]
    fn tap_mode_and_cancel() {
        let mut g = Gesture::new(Mode::Tap);
        g.input(TriggerDown, 0);
        assert_eq!(g.input(TriggerUp, 80), vec![Reveal]);
        assert_eq!(g.input(Input::Cancel, 900), vec![Action::Cancel]);
    }

    #[test]
    fn reset_twice_still_waits_for_the_release() {
        let mut g = Gesture::new(Mode::Hold);
        g.input(TriggerDown, 0);
        g.reset();
        g.reset();
        assert!(g.input(TriggerDown, 500).is_empty());
        assert!(g.input(TriggerUp, 600).is_empty());
        assert_eq!(g.input(TriggerDown, 700), vec![Begin]);
    }

    #[test]
    fn double_tap_only() {
        let mut g = Gesture::new(Mode::DoubleTap);
        assert!(g.input(TriggerDown, 0).is_empty());
        assert!(g.input(TriggerUp, 90).is_empty());
        assert_eq!(g.input(TriggerDown, 200), vec![Begin, Reveal]);
        g.input(TriggerUp, 260);
        assert_eq!(g.input(TriggerDown, 3000), vec![Finish]);
    }
}
