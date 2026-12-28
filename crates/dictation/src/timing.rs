//! All times are in milliseconds. The sources are in the crate's `README.md`.

/// A hold recording shorter than this is thrown away.
pub const MINIMUM_HOLD_MS: u64 = 300;
/// How long to wait for the second press.
pub const DOUBLE_TAP_WINDOW_MS: u64 = 300;
/// The delay before the indicator is shown: this may be the start of an ordinary keyboard shortcut.
pub const REVEAL_GRACE_MS: u64 = 40;
/// This much sound before the press goes into the recording if the microphone was already on.
pub const PRE_ROLL_MS: u64 = 450;
/// This much more is recorded after the key is released.
pub const TAIL_MS: u64 = 200;
/// If the insertion happened later than this after the stop, the "done" sound plays.
pub const DONE_TONE_AFTER_STOP_MS: u64 = 2_000;
/// Quieter than this (dB relative to full scale) is silence.
pub const SILENCE_DB: f32 = -50.0;
/// The least time given to recognition.
pub const RECOGNITION_MINIMUM_S: f64 = 10.0;
/// How many times longer than the recording itself recognition may take.
pub const RECOGNITION_FACTOR: f64 = 2.0;
/// Extra time for Whisper (the first loading of the model).
pub const WHISPER_SLACK_S: f64 = 5.0;
/// How long the key must be physically released for a lost release to count as having happened.
pub const STALE_KEY_MS: u64 = 100;
/// Typing while speaking: how often to recognize what has been said, and up to what recording length.
pub const LIVE_INTERVAL_MS: u64 = 900;
pub const LIVE_SHORTEST_S: f32 = 1.2;
pub const LIVE_LONGEST_S: f32 = 60.0;
/// Quiet this long after speech, with the key still held, starts recognizing what was said by then.
pub const EARLY_PAUSE_MS: u64 = 400;
/// A longer recording is not recognized at its pauses: every pause would recognize all of it again.
pub const EARLY_LONGEST_S: f32 = 30.0;
/// The pause after the start sound before other sounds are muted.
pub const SILENCE_OTHERS_DELAY_MS: u64 = 350;

/// Returning to the app before the insertion: how often to check, how long to wait, and the pause after.
pub const ACTIVATION_POLL_MS: u64 = 10;
pub const ACTIVATION_LIMIT_MS: u64 = 220;
pub const ACTIVATION_SETTLE_MS: u64 = 25;

/// How often to check whether the keys are released before the insertion, and how long to wait.
pub const MODIFIER_POLL_MS: u64 = 10;
pub const MODIFIER_LIMIT_MS: u64 = 350;
/// How long after ⌘V to bring back the earlier contents of the clipboard.
pub const CLIPBOARD_RESTORE_MS: u64 = 500;

/// How many seconds to wait for the recognition of a recording `seconds` long.
pub fn recognition_watchdog_s(seconds: f64, whisper: bool) -> f64 {
    let base = (seconds * RECOGNITION_FACTOR).max(RECOGNITION_MINIMUM_S);
    if whisper {
        base + WHISPER_SLACK_S
    } else {
        base
    }
}
