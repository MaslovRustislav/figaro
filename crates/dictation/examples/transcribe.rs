//! `cargo run --release -p dictation --example transcribe -- recording.wav [language|auto] [model] [options]`:
//! speech from a recording to text with the dictation module alone: no window, microphone or keyboard.
//! The model is `base`, `small`, `turbo` or `quick`, the recognition that comes with the program (`FIGARO_HEARING=folder`
//! says where it is; `auto` looks among `homes`). Options are separated by commas: `beam=1`, `prepare=0`, `prompt=0`,
//! `words=Vasquez;Figaro`, `homes=en;ru` (languages preferred when the sound leaves a doubt). `FIGARO_MODELS=folder` says where the models are.
use dictation::engine::{Plan, Recognizer, Tuning};
use dictation::{audio, models};

fn main() -> Result<(), String> {
    let mut arguments = std::env::args().skip(1);
    let path = arguments.next().ok_or("a path to a .wav recording is needed")?;
    let language = arguments.next().unwrap_or_else(|| "auto".into());
    let asked = arguments.next().unwrap_or_else(|| "small".into());
    let model = models::model(&asked);
    let mut tuning = Tuning::default();
    let mut vocabulary = Vec::new();
    let mut homes = vec!["en".to_string(), "ru".to_string()];
    for option in arguments.next().unwrap_or_default().split(',').filter(|o| !o.is_empty()) {
        match option.split_once('=') {
            Some(("beam", n)) => tuning.beam = n.parse().map_err(|_| "beam=number")?,
            Some(("prepare", n)) => tuning.prepare = n != "0",
            Some(("prompt", n)) => tuning.prompt = n != "0",
            Some(("homes", list)) => homes = list.split(';').map(str::to_string).collect(),
            Some(("words", list)) => vocabulary = dictation::vocabulary::words(&list.replace(';', ",")),
            _ => return Err(format!("unknown option “{option}”")),
        }
    }
    let (samples, rate) = audio::read_wav(std::path::Path::new(&path))?;
    let sound = audio::to_engine_rate(&samples, rate);
    let language = language.split('-').next().unwrap_or("auto").to_string();
    let plan = if asked == "quick" {
        let chosen = Some(language.as_str()).filter(|l| *l != "auto");
        Plan::Quick { languages: dictation::quick::languages(chosen, &homes).ok_or("no model of this language here")?, vocabulary }
    } else {
        Plan::Whisper { model: model.installed().ok_or("the model is not downloaded")?, language, homes, vocabulary }
    };
    let mut recognizer = Recognizer::default();
    recognizer.tuning = tuning;
    let started = std::time::Instant::now();
    let text = recognizer.transcribe(&plan, &sound, &Default::default(), 300.0)?;
    eprintln!("({:.1} s)", started.elapsed().as_secs_f64());
    println!("{}", dictation::text::speech_only(&text));
    Ok(())
}
