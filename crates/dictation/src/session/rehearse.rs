//! A rehearsal of typing while speaking on a ready recording.
use super::delivery::recognize;
use crate::engine::{self, Recognizer};
use crate::settings::Settings;
use crate::timing::*;
use crate::{audio, text};

/// What would be typed at every step and how it ended. Nothing is entered anywhere: for a check without a
/// microphone and other programs' windows.
pub fn rehearse(samples: &[f32], rate: u32, settings: &Settings) -> Result<Vec<String>, String> {
    let mut recognizer = Recognizer::default();
    let plan = engine::plan(settings)?;
    let mut hear = |part: &[f32]| recognize(&mut recognizer, &plan, &audio::to_engine_rate(part, rate), &Default::default());
    let step = (rate as u64 * LIVE_INTERVAL_MS / 1000) as usize;
    let (mut heard, mut typed, mut log) = (String::new(), String::new(), Vec::new());
    let mut end = (rate as f32 * LIVE_SHORTEST_S) as usize;
    while end < samples.len() {
        let now = text::speech_only(&hear(&samples[..end])?);
        let ready = text::continuing(&text::stable_words(&heard, &now), None);
        heard = now;
        if ready.len() > typed.len() && ready.starts_with(&typed) {
            typed = ready;
            log.push(format!("{:.1} s: {typed}", end as f32 / rate as f32));
        }
        end += step.max(1);
    }
    let said = text::speech_only(&hear(samples)?);
    let (erase, more) = text::correction(&typed, &text::continuing(&said, None));
    log.push(format!("at the end: erase {erase}, type “{more}”"));
    Ok(log)
}
