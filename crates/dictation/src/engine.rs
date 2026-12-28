//! Speech to text. Three engines, all run on this Mac: the one that comes with the program
//! ([`crate::quick`]), Apple's system recognition and Whisper.
//! The wrapper over whisper.cpp was taken from the dictation of a neighboring project of the author.
use crate::settings::{EngineChoice, Settings};
use lang::tr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperState};

/// The probability at which the system's language is chosen even if the sound is more like another: on short
/// phrases Whisper confuses close languages (Russian with Ukrainian and Bulgarian), and the system knows which one the
/// person usually speaks. If the speech really is in another language, its probability is much higher.
const HOME_LANGUAGE_FLOOR: f32 = 0.2;
/// A language the person has not chosen in the system is believed only when the sound leaves no doubt: an unclear
/// phrase must not come out in Korean.
const FOREIGN_LANGUAGE_FLOOR: f32 = 0.8;

pub(crate) fn cancelled_text() -> &'static str {
    tr!("Recognition was cancelled")
}

pub(crate) fn timed_out_text() -> &'static str {
    tr!("Recognition took too long")
}

#[derive(Clone, Debug, PartialEq)]
pub enum Plan {
    /// The program's own; the likelier language comes first.
    Quick { languages: Vec<&'static str>, vocabulary: Vec<String> },
    Apple { locale: String, vocabulary: Vec<String> },
    /// `language` is a language code or `auto`; then the language is chosen by the sound, with a preference for `homes`
    /// (the program's language, if the person picked one, and the system's).
    Whisper { model: PathBuf, language: String, homes: Vec<String>, vocabulary: Vec<String> },
}

impl Plan {
    /// Whether the sound stays on this Mac: only then is it recognized early, at a pause, when the result may be
    /// thrown away. Apple's recognition is asked to stay on the device (`requiresOnDeviceRecognition`). An engine
    /// that sends the sound away, or is paid for by the request, must answer `false`.
    pub fn on_device(&self) -> bool {
        match self {
            Plan::Quick { .. } | Plan::Apple { .. } | Plan::Whisper { .. } => true,
        }
    }
}

/// How Whisper decodes the sound. The default values are the best of those tried (see `docs/RECOGNITION.md`);
/// separate fields are needed to compare the ways with each other on one recording.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuning {
    /// The width of decoding: 1 is greedy (fast, worse), 5 is a beam of five variants.
    pub beam: i32,
    /// Level the loudness and remove silence at the edges.
    pub prepare: bool,
    /// Give Whisper a sample of the text and the words from the vocabulary.
    pub prompt: bool,
}

impl Default for Tuning {
    fn default() -> Self {
        Tuning { beam: 5, prepare: true, prompt: true }
    }
}

fn code(tag: &str) -> String {
    tag.split(['-', '_']).next().unwrap_or("").to_lowercase()
}

/// The languages the person speaks, as far as this Mac knows: the program's, if it was picked, then the system's.
fn homes() -> Vec<String> {
    let system = crate::mac::speech::system_locale();
    let all = crate::mac::speech::system_locales();
    lang::picked_locale().into_iter().chain([system.as_str()]).chain(all.iter().map(String::as_str)).map(code).filter(|c| whisper_rs::get_lang_id(c).is_some()).collect()
}

/// The language that decides what the program's own recognition needs: the one chosen for dictation, else the first of `homes`.
pub fn first_language(locale: Option<&str>) -> String {
    locale.map(code).or_else(|| homes().into_iter().next()).unwrap_or_default()
}

/// Can the program's own recognition hear this person, with the models that are here?
pub fn quick_hears(locale: Option<&str>) -> bool {
    crate::quick::languages(locale.map(code).as_deref(), &homes()).is_some()
}

/// Which engine will take the dictation with these settings.
pub fn plan(settings: &Settings) -> Result<Plan, String> {
    let system = crate::mac::speech::system_locale();
    let program = lang::picked_locale();
    // Apple's recognizer knows one language at a time: the one chosen for dictation, else the program's.
    let wanted = settings.locale.clone().or_else(|| program.map(str::to_string)).unwrap_or_else(|| system.clone());
    let locale = crate::mac::speech::closest_locale(&wanted, &crate::mac::speech::supported_locales());
    // No language is chosen: Whisper detects it by the sound, preferring the program's and the system's.
    let language = settings.locale.as_deref().map(code).unwrap_or_else(|| "auto".into());
    let homes = homes();
    let vocabulary = crate::vocabulary::words(&settings.vocabulary);
    let quick = crate::quick::languages(settings.locale.as_deref().map(code).as_deref(), &homes).map(|languages| Plan::Quick { languages, vocabulary: vocabulary.clone() });
    let chosen = crate::models::model(&settings.whisper_model);
    // The most accurate model, if it is downloaded, is taken in automatic mode instead of Apple: it hears Russian
    // cleaner than the system's recognition.
    let strongest = crate::models::MODELS.last().filter(|m| m.installed().is_some());
    let best_of_all = crate::models::MODELS.iter().rev().find(|m| m.installed().is_some());
    let installed = chosen.installed().is_some().then_some(chosen).or(best_of_all);
    let whisper = |model: &crate::models::Model| {
        model.installed().map(|path| Plan::Whisper { model: path, language: language.clone(), homes: homes.clone(), vocabulary: vocabulary.clone() })
    };
    let apple = crate::mac::speech::availability(&locale);
    match settings.engine {
        EngineChoice::Quick => quick.ok_or_else(crate::quick::missing),
        EngineChoice::Apple => apple.map(|_| Plan::Apple { locale, vocabulary }),
        EngineChoice::Whisper => installed.and_then(whisper).ok_or_else(|| tr!("The Whisper model is not downloaded yet").into()),
        EngineChoice::Automatic => match (strongest.and_then(whisper).or(quick), apple) {
            (Some(plan), _) => Ok(plan),
            (None, Ok(())) => Ok(Plan::Apple { locale, vocabulary }),
            (None, Err(why)) => installed.and_then(whisper).ok_or(why),
        },
    }
}

struct Loaded {
    path: PathBuf,
    state: WhisperState,
    // The state must not outlive the context, so the context is declared after it.
    _context: WhisperContext,
}

/// The recognizer: keeps the loaded model between dictations.
#[derive(Default)]
pub struct Recognizer {
    whisper: Option<Loaded>,
    pub tuning: Tuning,
}

impl Recognizer {
    /// `pcm` is 16,000 samples per second, one channel. Every engine stops when `cancel` is raised or
    /// `limit_s` seconds have passed.
    pub fn transcribe(&mut self, plan: &Plan, pcm: &[f32], cancel: &Arc<AtomicBool>, limit_s: f64) -> Result<String, String> {
        match plan {
            Plan::Quick { languages, vocabulary } => crate::quick::transcribe(languages, vocabulary, pcm, cancel, std::time::Duration::from_secs_f64(limit_s)).map_err(|e| match e {
                crate::quick::Stopped::Cancelled => cancelled_text().into(),
                crate::quick::Stopped::Late => timed_out_text().into(),
                crate::quick::Stopped::Failed(why) => why,
            }),
            Plan::Apple { locale, vocabulary } => crate::mac::speech::transcribe(locale, vocabulary, pcm, cancel, limit_s),
            Plan::Whisper { model, language, homes, vocabulary } => self.whisper(model, (language, homes), vocabulary, pcm, cancel, limit_s),
        }
    }

    fn whisper(&mut self, path: &PathBuf, (language, homes): (&str, &[String]), vocabulary: &[String], pcm: &[f32], cancel: &Arc<AtomicBool>, limit_s: f64) -> Result<String, String> {
        // Loading the model is part of the given time too.
        let started = Instant::now();
        if self.whisper.as_ref().is_none_or(|l| &l.path != path) {
            self.whisper = None;
            whisper_rs::install_logging_hooks();
            let file = path.to_str().ok_or(tr!("Invalid path to the model"))?;
            let context = WhisperContext::new_with_params(file, WhisperContextParameters::default()).map_err(|e| e.to_string())?;
            let state = context.create_state().map_err(|e| e.to_string())?;
            self.whisper = Some(Loaded { path: path.clone(), state, _context: context });
        }
        let loaded = self.whisper.as_mut().ok_or(tr!("The model is not loaded"))?;
        let tuning = self.tuning;
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(8)) as i32;
        let heard = if tuning.prepare { crate::audio::for_recognition(pcm) } else { pcm.to_vec() };
        // whisper.cpp does not accept less than a second: we pad with silence (and half a second at the end helps it finish reading).
        let mut padded = heard;
        padded.resize(padded.len().max(crate::audio::ENGINE_RATE as usize * 11 / 10), 0.0);
        let language = if language == "auto" { detect_language(&mut loaded.state, &padded, homes, pcm.len() < crate::audio::ENGINE_RATE as usize * SHORT_PHRASE_S, threads) } else { language.to_string() };
        let mut params = FullParams::new(if tuning.beam > 1 {
            SamplingStrategy::BeamSearch { beam_size: tuning.beam, patience: -1.0 }
        } else {
            SamplingStrategy::Greedy { best_of: 1 }
        });
        // `None` would mean English; for the language to be detected by the sound, the word `auto` is needed.
        params.set_language(Some(&language));
        params.set_n_threads(threads);
        // Every dictation is a separate text: the previous one must not hint the next.
        params.set_no_context(true);
        params.set_suppress_blank(true);
        params.set_suppress_nst(true);
        params.set_temperature(0.0);
        let prompt = if tuning.prompt { crate::vocabulary::prompt(&language, vocabulary) } else { String::new() };
        if !prompt.is_empty() {
            params.set_initial_prompt(&prompt);
        }
        params.set_print_special(false);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);
        params.set_no_timestamps(true);
        let (stop, expired) = (cancel.clone(), Arc::new(AtomicBool::new(false)));
        let late = expired.clone();
        // The wrapper reads the closure as a Box, so the closure itself must be a Box.
        let stopper: Box<dyn FnMut() -> bool> = Box::new(move || {
            if started.elapsed().as_secs_f64() > limit_s {
                late.store(true, Ordering::Relaxed);
            }
            stop.load(Ordering::Relaxed) || late.load(Ordering::Relaxed)
        });
        params.set_abort_callback_safe::<_, Box<dyn FnMut() -> bool>>(stopper);
        if started.elapsed().as_secs_f64() > limit_s {
            return Err(timed_out_text().into());
        }
        let ran = loaded.state.full(params, &padded);
        if cancel.load(Ordering::Relaxed) {
            return Err(cancelled_text().into());
        }
        if expired.load(Ordering::Relaxed) {
            return Err(timed_out_text().into());
        }
        ran.map_err(|e| e.to_string())?;
        let words: Vec<String> = loaded.state.as_iter().map(|s| s.to_string()).collect();
        let text = crate::text::speech_only(words.join(" ").trim());
        let invented = crate::text::is_whisper_invention(&text) || crate::vocabulary::echoes(&text, &prompt);
        Ok(if invented { String::new() } else { text })
    }
}

/// A phrase shorter than this says too little about its language: a Russian command of 3 s was
/// written down in Icelandic.
const SHORT_PHRASE_S: usize = 5;
/// What Figaro itself speaks: with the program's and the system's languages, all that a short
/// phrase may be in.
const SPOKEN: [&str; 3] = ["ru", "en", "ro"];

/// The language of the speech by its sound; the program's or the system's is taken if it is at all plausible (see `HOME_LANGUAGE_FLOOR`).
fn detect_language(state: &mut WhisperState, pcm: &[f32], homes: &[String], short: bool, threads: i32) -> String {
    let guess = state.pcm_to_mel(pcm, threads as usize).and_then(|_| state.lang_detect(0, threads as usize));
    let Ok((best, probabilities)) = guess else { return "auto".into() };
    choose_language(best, &probabilities, homes, short)
}

fn choose_language(best: i32, probabilities: &[f32], homes: &[String], short: bool) -> String {
    let heard = |home: &String| whisper_rs::get_lang_id(home).and_then(|id| probabilities.get(id as usize).map(|p| (home.clone(), *p)));
    let close = homes.iter().filter_map(heard).any(|(_, p)| p >= HOME_LANGUAGE_FLOOR);
    if short && !close {
        let known = homes.iter().cloned().chain(SPOKEN.map(String::from));
        if let Some((language, _)) = known.filter_map(|l| heard(&l)).max_by(|a, b| a.1.total_cmp(&b.1)) {
            return language;
        }
    }
    match homes.iter().filter_map(heard).max_by(|a, b| a.1.total_cmp(&b.1)) {
        Some((home, probability)) if probability >= HOME_LANGUAGE_FLOOR || probabilities.get(best as usize).is_some_and(|p| *p < FOREIGN_LANGUAGE_FLOOR) => home,
        _ => whisper_rs::get_lang_str(best).unwrap_or("auto").to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probabilities(pairs: &[(&str, f32)]) -> (i32, Vec<f32>) {
        let mut all = vec![0.0; whisper_rs::get_lang_max_id() as usize + 1];
        for (code, p) in pairs {
            all[whisper_rs::get_lang_id(code).unwrap() as usize] = *p;
        }
        let best = pairs.iter().max_by(|a, b| a.1.total_cmp(&b.1)).map(|p| whisper_rs::get_lang_id(p.0).unwrap()).unwrap();
        (best, all)
    }

    #[test]
    fn the_system_language_wins_a_close_call() {
        // A Russian phrase Whisper would take for Ukrainian.
        let (best, all) = probabilities(&[("uk", 0.55), ("ru", 0.3), ("bg", 0.1)]);
        assert_eq!(choose_language(best, &all, &["ru".into()], false), "ru");
    }

    #[test]
    fn another_language_is_kept_when_the_speech_really_is_in_it() {
        let (best, all) = probabilities(&[("en", 0.93), ("ru", 0.01)]);
        assert_eq!(choose_language(best, &all, &["ru".into()], false), "en");
        // There is no system language: the heard one is taken.
        assert_eq!(choose_language(best, &all, &[], false), "en");
    }

    #[test]
    fn of_two_languages_of_ones_own_the_heard_one_is_taken() {
        // The program is in English, the system in Russian, the phrase is Russian.
        let homes = ["en".to_string(), "ru".to_string()];
        let (best, all) = probabilities(&[("uk", 0.4), ("ru", 0.35), ("en", 0.21)]);
        assert_eq!(choose_language(best, &all, &homes, false), "ru");
        let (best, all) = probabilities(&[("cy", 0.5), ("en", 0.4), ("ru", 0.02)]);
        assert_eq!(choose_language(best, &all, &homes, false), "en");
    }

    #[test]
    fn a_short_phrase_is_in_a_language_figaro_speaks() {
        let homes = ["ru".to_string(), "en".to_string()];
        let (best, all) = probabilities(&[("is", 0.9), ("ru", 0.04), ("en", 0.02)]);
        assert_eq!(choose_language(best, &all, &homes, true), "ru");
        assert_eq!(choose_language(best, &all, &homes, false), "is");
        // Romanian is spoken too, without being the program's or the system's
        let (best, all) = probabilities(&[("ro", 0.9), ("ru", 0.02), ("en", 0.02)]);
        assert_eq!(choose_language(best, &all, &homes, true), "ro");
        // and so is the system's own language
        let (best, all) = probabilities(&[("de", 0.8), ("en", 0.1)]);
        assert_eq!(choose_language(best, &all, &["ru".into(), "de".into()], true), "de");
    }

    #[test]
    fn automatic_does_not_take_a_model_that_is_not_there() {
        let folder = std::env::temp_dir().join("figaro-no-models-test");
        // An empty models folder: neither Whisper nor (outside the app) Apple: a clear refusal, not a panic.
        std::env::set_var("FIGARO_MODELS", &folder);
        let plan = plan(&Settings::default());
        std::env::remove_var("FIGARO_MODELS");
        assert!(plan.is_err());
    }
}
