//! When the microphone is open: "only during dictation" or always, changing the device, and failures.
use super::controller::Controller;
use crate::audio::Mic;
use crate::mac::permissions;
use lang::{tr, trf};
use std::time::{Duration, Instant};

impl Controller {
    pub fn open_mic(&mut self) -> Result<(), String> {
        if self.mic.is_none() {
            permissions::microphone_usable()?;
            permissions::ask_microphone()?;
            let mic = Mic::open(self.settings.microphone.as_deref(), self.settings.avoid_bluetooth_microphone)
                .map_err(|e| trf!("The microphone did not start: {e}", e = e))?;
            self.status.microphone = mic.name.clone();
            self.mic = Some(mic);
            self.mic_stale = false;
        }
        Ok(())
    }

    /// Closes a microphone opened with earlier settings as soon as no recording is using it.
    pub fn drop_stale_mic(&mut self) {
        if self.mic_stale && self.capture.is_none() && self.tail.is_none() {
            self.mic = None;
            self.mic_stale = false;
        }
    }

    pub fn keep_mic(&mut self) {
        let failed = self.mic.as_ref().and_then(|m| m.failure().map(|why| (why, m.opened.elapsed())));
        if let Some((why, age)) = failed {
            eprintln!("microphone: {why}");
            if self.capture.is_some() && restart_worthwhile(age, self.mic_restarted) && self.restart_mic() {
                return;
            }
            self.microphone_failed();
        }
        self.drop_stale_mic();
        let recording = self.capture.is_some() || self.tail.is_some();
        let warm = self.settings.enabled && !self.settings.release_microphone_while_idle;
        if !recording && !self.gesture.is_recording() {
            if !warm {
                self.mic = None;
            } else if self.mic.is_none()
                && permissions::microphone() == permissions::Access::Granted
                && self.mic_tried.is_none_or(|t| t.elapsed() > Duration::from_secs(2))
            {
                self.mic_tried = Some(Instant::now());
                // The start of a dictation will tell about the error: it opens the microphone again there.
                let _ = self.open_mic();
            }
        }
        self.status.level_db = match &self.mic {
            Some(mic) if self.capture.is_some() => mic.level_db(),
            _ => -120.0,
        };
    }

    fn restart_mic(&mut self) -> bool {
        self.mic_restarted = true;
        self.mic = None;
        if self.open_mic().is_err() {
            return false;
        }
        if let Some(mic) = &self.mic {
            mic.begin();
        }
        // the new clip starts from nothing: an early text and the pauses counted in the old one
        // would point into it at the wrong place
        if self.listening.is_some() {
            self.stop_listening();
            self.start_listening();
        }
        true
    }

    fn microphone_failed(&mut self) {
        self.mic = None;
        if self.capture.is_none() && self.tail.is_none() {
            return;
        }
        let tail = self.tail.take().map(|(_, capture)| capture);
        for capture in self.capture.take().into_iter().chain(tail) {
            self.drop_recording(capture);
        }
        self.gesture.reset();
        self.release_sound();
        self.status.locked = false;
        self.sync_rules();
        self.fail(tr!("The microphone stopped working. Check its connection").into());
    }
}

const RESTART_WINDOW: Duration = Duration::from_secs(3);

fn restart_worthwhile(age: Duration, restarted: bool) -> bool {
    !restarted && age < RESTART_WINDOW
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_microphone_that_fails_as_it_opens_is_started_again_once() {
        assert!(restart_worthwhile(Duration::from_millis(300), false));
        assert!(!restart_worthwhile(Duration::from_millis(300), true));
        assert!(!restart_worthwhile(Duration::from_secs(10), false));
    }
}
