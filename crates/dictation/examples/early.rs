//! `cargo run --release -p dictation --example early -- recording.wav [language|auto] [model]`: how much sooner the text
//! is ready when it is recognized at the pause while the key is still held. No microphone: the recording plays the part
//! of the held key, and its end is the moment the key is let go. `FIGARO_MODELS=folder` says where the models are.
//!
//! It recognizes the sound up to the pause (as the early recognition does) and the whole recording (as without it), with
//! the model loaded beforehand as in the running program, and prints what each way leaves to wait after the key is let go.
use dictation::audio::{self, Pauses};
use dictation::engine::{Plan, Recognizer};
use dictation::timing::{EARLY_PAUSE_MS, TAIL_MS};
use dictation::{models, text};
use std::time::Instant;

fn main() -> Result<(), String> {
    let mut arguments = std::env::args().skip(1);
    let path = arguments.next().ok_or("a path to a .wav recording is needed")?;
    let language = arguments.next().unwrap_or_else(|| "auto".into());
    let model = models::model(&arguments.next().unwrap_or_else(|| "turbo".into()));
    let (samples, rate) = audio::read_wav(std::path::Path::new(&path))?;
    let mut pauses = Pauses::new(rate);
    let quiet = rate as usize * EARLY_PAUSE_MS as usize / 1000;
    let mut cut = None;
    for piece in samples.chunks(rate as usize / 100) {
        pauses.feed(piece);
        // the last pause before the end, as the program would end up with it
        if let Some(end) = pauses.paused(quiet) {
            if cut.is_none_or(|(e, _)| e != end) {
                cut = Some((end, pauses.heard()));
            }
        }
    }
    let (_, cut) = cut.filter(|(_, at)| !pauses.spoke_after(*at)).ok_or("no pause of the room's level before the end")?;
    let plan = Plan::Whisper {
        model: model.installed().ok_or("the model is not downloaded")?,
        language: language.split('-').next().unwrap_or("auto").to_string(),
        homes: vec!["en".into(), "ru".into()],
        vocabulary: Vec::new(),
    };
    let mut recognizer = Recognizer::default();
    let mut hear = |part: &[f32]| -> Result<(String, f64), String> {
        let started = Instant::now();
        let said = recognizer.transcribe(&plan, &audio::to_engine_rate(part, rate), &Default::default(), 300.0)?;
        Ok((text::speech_only(&said), started.elapsed().as_secs_f64()))
    };
    // the program keeps the model loaded between dictations
    hear(&samples[..cut])?;
    let (early, early_s) = hear(&samples[..cut])?;
    let (whole, whole_s) = hear(&samples)?;
    let seconds = |n: usize| n as f64 / rate as f64;
    let tail = TAIL_MS as f64 / 1000.0;
    // the early recognition starts at the cut; the key is let go one tail before the end of the recording
    let quiet_left = seconds(samples.len() - cut) - tail;
    let with_early = tail + (early_s - quiet_left - tail).max(0.0);
    println!("recording {:.2} s, pause found at {:.2} s, the key let go {:.2} s after it", seconds(samples.len()), seconds(cut), quiet_left);
    println!("early recognition {early_s:.2} s: {early}");
    println!("whole recognition {whole_s:.2} s: {whole}");
    println!("release → text: {:.2} s without, {with_early:.2} s with the early text ({:.2} s sooner)", tail + whole_s, tail + whole_s - with_early);
    Ok(())
}
