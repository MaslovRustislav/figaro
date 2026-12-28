//! Sound: the microphone, measuring loudness, conversion to the recognition rate and reading WAV.
mod clip;
mod mic;
mod pause;
mod prepare;
mod resample;
mod wav;

pub use mic::{input_devices, InputDevice, Mic};
pub use pause::Pauses;
pub use prepare::for_recognition;
pub use resample::to_engine_rate;
pub use wav::read_wav;

/// Recognition reads sound at this rate.
pub const ENGINE_RATE: u32 = 16_000;
/// One dictation is not recorded for longer than this.
pub const LONGEST_S: usize = 10 * 60;

/// The loudness of a chunk in dB relative to full scale.
pub fn decibels(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return -120.0;
    }
    let mean = samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32;
    (10.0 * mean.max(1e-12).log10()).max(-120.0)
}

/// The loudest 20-millisecond window of a recording.
pub fn loudest_window_db(samples: &[f32], rate: u32) -> f32 {
    let window = (rate as usize / 50).max(1);
    samples.chunks(window).map(decibels).fold(-120.0, f32::max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_and_tone_levels() {
        assert!(decibels(&[0.0; 100]) <= -100.0);
        assert!(loudest_window_db(&[0.5; 1000], 16_000) > -7.0);
    }
}
