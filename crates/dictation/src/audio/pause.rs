//! Where the speech in a running recording pauses. The sound is read in 20-millisecond windows against the
//! room's own noise, which is followed all the time: a window well above it is loud, and loud windows that last
//! long enough to be a syllable are speech. A click of a key is shorter and does not count.
use super::decibels;

/// A window this much louder than the room is loud.
pub const LOUD_MARGIN_DB: f32 = 8.0;
/// Loud sound at least this long is speech; shorter is a click or a knock.
pub const SPEECH_RUN_MS: usize = 60;
/// The room is never taken for quieter than this: a microphone giving pure zeros would make any rustle loud.
const LOWEST_FLOOR_DB: f32 = -75.0;
/// How fast the room's level follows a quieter window, a not loud one, and a loud one (part of the gap per window).
const FALL: f32 = 0.3;
const RISE: f32 = 0.05;
const RISE_IN_SPEECH: f32 = 0.002;

#[derive(Clone, Debug)]
pub struct Pauses {
    window: usize,
    /// The part of a window still waiting for the rest.
    pending: Vec<f32>,
    /// The room's level, dB; unknown before the first window.
    floor: Option<f32>,
    /// How many samples have been read.
    heard: usize,
    /// Loud windows in a row by now.
    run: usize,
    /// Where the last speech ended, in samples from the start.
    speech_end: Option<usize>,
}

impl Pauses {
    pub fn new(rate: u32) -> Pauses {
        let window = (rate as usize / 50).max(1);
        Pauses { window, pending: Vec::with_capacity(window), floor: None, heard: 0, run: 0, speech_end: None }
    }

    /// Samples taken in so far, whole windows and the waiting part.
    pub fn heard(&self) -> usize {
        self.heard + self.pending.len()
    }

    pub fn floor_db(&self) -> Option<f32> {
        self.floor
    }

    /// Where the last speech ended, in samples from the start of the recording.
    pub fn speech_end(&self) -> Option<usize> {
        self.speech_end
    }

    pub fn feed(&mut self, samples: &[f32]) {
        let mut rest = samples;
        while !rest.is_empty() {
            let (now, later) = rest.split_at(rest.len().min(self.window - self.pending.len()));
            self.pending.extend_from_slice(now);
            rest = later;
            if self.pending.len() == self.window {
                let db = decibels(&self.pending);
                self.pending.clear();
                self.window_heard(db);
            }
        }
    }

    fn window_heard(&mut self, db: f32) {
        self.heard += self.window;
        let floor = *self.floor.get_or_insert(db.max(LOWEST_FLOOR_DB));
        let loud = db >= floor + LOUD_MARGIN_DB;
        let pull = if db < floor {
            FALL
        } else if !loud {
            RISE
        } else {
            RISE_IN_SPEECH
        };
        self.floor = Some((floor + (db - floor) * pull).max(LOWEST_FLOOR_DB));
        self.run = if loud { self.run + 1 } else { 0 };
        // a window is 20 ms
        if self.run * 20 >= SPEECH_RUN_MS {
            self.speech_end = Some(self.heard);
        }
    }

    /// The speech has been followed by at least `quiet` samples of the room's own level: where that speech ended.
    pub fn paused(&self, quiet: usize) -> Option<usize> {
        self.speech_end.filter(|end| self.heard - end >= quiet)
    }

    /// Whether speech was heard after the sample `at`; anything quieter or shorter does not count.
    pub fn spoke_after(&self, at: usize) -> bool {
        self.speech_end.is_some_and(|end| end > at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub const RATE: u32 = 16_000;

    /// A quiet room: a little noise at about -62 dB.
    pub fn room(ms: usize, seed: &mut u32) -> Vec<f32> {
        (0..RATE as usize * ms / 1000)
            .map(|_| {
                *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (*seed >> 8) as f32 / (1u32 << 24) as f32 * 0.0028 - 0.0014
            })
            .collect()
    }

    /// A voice-like tone over the room, at about -23 dB.
    pub fn voice(ms: usize, seed: &mut u32) -> Vec<f32> {
        room(ms, seed).iter().enumerate().map(|(i, n)| n + 0.1 * (i as f32 * 2.0 * std::f32::consts::PI * 220.0 / RATE as f32).sin()).collect()
    }

    pub fn ms(n: usize) -> usize {
        RATE as usize * n / 1000
    }

    #[test]
    fn a_pause_after_speech_is_found_where_the_speech_ended() {
        let mut seed = 7;
        let mut p = Pauses::new(RATE);
        p.feed(&room(500, &mut seed));
        assert_eq!(p.speech_end(), None, "the room alone is not speech");
        p.feed(&voice(900, &mut seed));
        p.feed(&room(200, &mut seed));
        assert_eq!(p.paused(ms(400)), None, "200 ms is not a pause yet");
        p.feed(&room(250, &mut seed));
        let end = p.paused(ms(400)).expect("a pause after the speech");
        assert!(end.abs_diff(ms(1400)) <= ms(20), "the speech ended at 1.4 s, found {end}");
        assert!(p.floor_db().is_some_and(|f| f < -55.0), "the room stays quiet: {:?}", p.floor_db());
        // the person lets go after more quiet and a click of the key: what was heard at the pause stands
        let cut = p.heard();
        p.feed(&room(300, &mut seed));
        p.feed(&voice(30, &mut seed));
        p.feed(&room(200, &mut seed));
        assert!(!p.spoke_after(cut));
        // a word after the pause: the early text would miss it
        p.feed(&voice(150, &mut seed));
        assert!(p.spoke_after(cut));
    }

    #[test]
    fn a_click_is_not_speech_but_a_word_is() {
        let mut seed = 3;
        let mut p = Pauses::new(RATE);
        p.feed(&room(500, &mut seed));
        p.feed(&voice(40, &mut seed));
        p.feed(&room(300, &mut seed));
        assert_eq!(p.speech_end(), None, "40 ms is a click");
        p.feed(&voice(120, &mut seed));
        assert!(p.speech_end().is_some(), "120 ms is a short word");
    }

    #[test]
    fn a_noisy_room_is_learned_and_speech_above_it_still_found() {
        let mut seed = 11;
        let mut p = Pauses::new(RATE);
        // a fan at about -40 dB
        let fan: Vec<f32> = room(1500, &mut seed).iter().map(|s| s * 12.0).collect();
        p.feed(&fan);
        assert_eq!(p.speech_end(), None);
        assert!(p.floor_db().is_some_and(|f| f > -45.0));
        p.feed(&voice(300, &mut seed).iter().map(|s| s * 3.0).collect::<Vec<_>>());
        assert!(p.speech_end().is_some());
    }

    #[test]
    fn windows_split_across_feeds_add_up() {
        let mut seed = 5;
        let sound = [room(300, &mut seed), voice(500, &mut seed), room(500, &mut seed)].concat();
        let mut whole = Pauses::new(RATE);
        whole.feed(&sound);
        let mut bits = Pauses::new(RATE);
        for piece in sound.chunks(137) {
            bits.feed(piece);
        }
        assert_eq!((whole.speech_end(), whole.heard()), (bits.speech_end(), bits.heard()));
    }
}
