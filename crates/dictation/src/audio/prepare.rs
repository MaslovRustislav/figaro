//! Preparing the sound for recognition. Whisper hears a quiet recording worse and "makes up" words in the silence at the
//! edges, so before it the recording is leveled in loudness and extra silence at the edges is removed.
use super::ENGINE_RATE;

/// The frame by which loudness is measured.
const FRAME: usize = ENGINE_RATE as usize / 50;
/// How much silence is left around the speech: Whisper hears a cut at the first letter worse.
const KEEP_S: f64 = 0.3;
/// A recording is not amplified more than this, so as not to blow up the noise.
const MOST_GAIN: f32 = 12.0;
/// The peak a quiet recording is amplified to.
const PEAK: f32 = 0.85;
/// Quieter than this (peak), the recording counts as empty: there is nothing to amplify.
const SILENT: f32 = 0.002;

fn rms(frame: &[f32]) -> f32 {
    (frame.iter().map(|s| s * s).sum::<f32>() / frame.len().max(1) as f32).sqrt()
}

/// The recording without a constant offset, with silence trimmed at the edges and the loudness brought to a reasonable level.
pub fn for_recognition(pcm: &[f32]) -> Vec<f32> {
    if pcm.is_empty() {
        return Vec::new();
    }
    let mean = pcm.iter().sum::<f32>() / pcm.len() as f32;
    let mut sound: Vec<f32> = pcm.iter().map(|s| s - mean).collect();
    let peak = sound.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    if peak < SILENT {
        return pcm.to_vec();
    }
    // Speech is the frames noticeably loud next to the loudest one. No fixed floor under it: in a quiet recording
    // it would lie above the speech itself, and words at the edges would be cut off as silence.
    let levels: Vec<f32> = sound.chunks(FRAME).map(rms).collect();
    let loudest = levels.iter().fold(0.0f32, |m, l| m.max(*l));
    let threshold = loudest * 0.08;
    if let (Some(first), Some(last)) = (levels.iter().position(|l| *l >= threshold), levels.iter().rposition(|l| *l >= threshold)) {
        let keep = (KEEP_S * ENGINE_RATE as f64) as usize;
        let from = (first * FRAME).saturating_sub(keep);
        let to = ((last + 1) * FRAME + keep).min(sound.len());
        sound = sound[from..to].to_vec();
    }
    let peak = sound.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    if peak > 0.0 && peak < PEAK {
        let gain = (PEAK / peak).min(MOST_GAIN);
        sound.iter_mut().for_each(|s| *s *= gain);
    }
    sound
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(seconds: f64, level: f32) -> Vec<f32> {
        (0..(seconds * ENGINE_RATE as f64) as usize).map(|i| level * (i as f32 * 0.07).sin()).collect()
    }

    #[test]
    fn a_quiet_recording_is_brought_up() {
        let out = for_recognition(&tone(1.0, 0.05));
        let peak = out.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(peak > 0.6 && peak <= 0.9, "{peak}");
    }

    #[test]
    fn silence_at_the_edges_is_cut_but_a_margin_stays() {
        let mut pcm = vec![0.0005; ENGINE_RATE as usize * 3];
        pcm.extend(tone(1.0, 0.4));
        pcm.extend(vec![0.0005; ENGINE_RATE as usize * 3]);
        let seconds = for_recognition(&pcm).len() as f64 / ENGINE_RATE as f64;
        assert!(seconds > 1.4 && seconds < 1.9, "{seconds}");
    }

    #[test]
    fn quiet_speech_is_not_taken_for_silence() {
        // softer words around a louder one, all of them quiet
        let mut pcm = tone(1.0, 0.0018);
        pcm.extend(tone(1.0, 0.012));
        pcm.extend(tone(1.0, 0.0018));
        assert_eq!(for_recognition(&pcm).len(), pcm.len());
    }

    #[test]
    fn nothing_is_made_up_from_silence() {
        let pcm = vec![0.0; 16_000];
        assert_eq!(for_recognition(&pcm), pcm);
        assert!(for_recognition(&[]).is_empty());
    }

    #[test]
    fn a_loud_recording_keeps_its_level() {
        let out = for_recognition(&tone(1.0, 0.9));
        let peak = out.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!((peak - 0.9).abs() < 0.02, "{peak}");
    }
}
