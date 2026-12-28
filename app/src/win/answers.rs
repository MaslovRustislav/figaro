//! “Spoken answers”: whether Figaro speaks, with whose voice, and how to connect a server or
//! a service that has one. The settings are those of “How it works”, so they are kept there.
use super::art::Icon;
use super::kit::{choices, Lead, Row, Rows, Tail};
use super::work::{Page, Said};
use crate::brain::ReplyVoice;
use crate::{tr, trf};
use eframe::egui::{Context, OpenUrl, Ui};

const VOICES: [ReplyVoice; 4] = [ReplyVoice::System, ReplyVoice::Supertonic, ReplyVoice::QwenTts, ReplyVoice::Other];

fn sample_words() -> &'static str {
    tr!("Done: the calculator shows one thousand. What shall we do next?")
}

/// Runs `ask` on a thread; what it says appears under the button.
fn ask(said: &Said, ctx: &Context, ask: impl FnOnce() -> Result<String, String> + Send + 'static) {
    let (said, ctx) = (said.clone(), ctx.clone());
    *said.lock().unwrap() = Some(Ok(tr!("Checking…").into()));
    std::thread::spawn(move || {
        let r = ask();
        *said.lock().unwrap() = Some(r);
        ctx.request_repaint();
    });
}

impl Page {
    pub fn answers(&mut self, ui: &mut Ui, rows: &mut Rows) {
        rows.caption(ui, tr!("Answers"));
        let speak = self.brain.speak;
        let note = if cfg!(target_os = "macos") { tr!("Otherwise it answers in text at the top of the screen") } else { tr!("Otherwise it answers in text only") };
        if rows.row(ui, Row::new(Lead::Icon(Icon::Chats), tr!("Answer aloud"), note, Tail::Switch(speak)), (true, false)).row {
            self.set_speak(!speak);
        }
        let names = VOICES.map(|v| match v {
            ReplyVoice::System => tr!("System"),
            ReplyVoice::Supertonic => "Supertonic",
            ReplyVoice::QwenTts => "Qwen3-TTS",
            ReplyVoice::Other => tr!("Another service"),
        }.to_string());
        let voice = self.brain.voice;
        let at = VOICES.iter().position(|v| *v == voice).unwrap_or(0);
        let note = match (voice, self.brain.speech()) {
            (ReplyVoice::System, _) => tr!("Works at once. A livelier one can be connected below"),
            (_, Some(s)) if s.ours => tr!("Your own server speaks"),
            (_, Some(_)) => tr!("The service you connected speaks"),
            _ => tr!("Enter its address below. Until then the system's voice speaks"),
        };
        let pressed = rows.row(ui, Row::new(Lead::Icon(Icon::Volume), tr!("Voice of the answers"), note, Tail::Pick(&names[at])).extra(Some((Icon::Play, tr!("Listen")))), (false, true));
        if pressed.extra && !self.sample {
            self.keep_fields();
            let brain = self.brain.clone();
            std::thread::spawn(move || crate::voice::speak_with(&brain, sample_words()));
        } else if let Some(k) = choices(&pressed, &rows.look, &names, Some(at)) {
            self.brain(|b| b.voice = VOICES[k]);
            match VOICES[k] {
                ReplyVoice::System => {}
                ReplyVoice::Other => self.other_open = true,
                _ => self.server_open = true,
            }
        }

        rows.caption(ui, tr!("Connect a voice of your own"));
        self.other(ui, rows);
        self.server(ui, rows);
        rows.note(ui, tr!("The address and the key are kept only on this computer. The text of the answers goes to whoever speaks them."));
        if let Some(e) = &self.error {
            rows.note_in(ui, &trf!("It did not work: {}", e), rows.look.red);
        }
    }

    /// Any service with OpenAI's request for speech.
    fn other(&mut self, ui: &mut Ui, rows: &mut Rows) {
        let open = self.other_open;
        if rows.row(ui, Row::new(Lead::Icon(Icon::Globe), tr!("Another service"), tr!("OpenAI, or any server with the same request /v1/audio/speech"), Tail::Fold(open)), (true, false)).row {
            self.other_open = !open;
        }
        if !open {
            return;
        }
        let of = |b: &crate::brain::Brain| (b.speech_url.clone(), b.speech_key.clone(), b.speech_model.clone(), b.speech_voice.clone());
        let before = of(&self.brain);
        let b = &mut self.brain;
        let mut left = rows.field(ui, tr!("Address"), "https://api.openai.com/v1", &mut b.speech_url, false, (false, false));
        left |= rows.field(ui, tr!("Key: the service gives it. A server on this computer may need none"), "sk-…", &mut b.speech_key, true, (false, false));
        left |= rows.field(ui, tr!("Model, as the service calls it"), "gpt-4o-mini-tts", &mut b.speech_model, false, (false, false));
        left |= rows.field(ui, tr!("Voice, as the service calls it"), "alloy", &mut b.speech_voice, false, (false, false));
        self.edited |= before != of(&self.brain);
        if left {
            self.keep_fields();
        }
        let said = self.said_other.lock().unwrap().clone();
        if self.check(ui, rows, &said, tr!("It says a phrase with this voice"), tr!("Listen")) {
            self.keep_fields();
            let brain = crate::brain::Brain { voice: ReplyVoice::Other, ..self.brain.clone() };
            ask(&self.said_other, ui.ctx(), move || {
                let s = brain.speech().ok_or(tr!("Enter the address."))?;
                crate::voice::try_speech(&s, sample_words())?;
                Ok(tr!("It works. Choose “Another service” as the voice of the answers").into())
            });
        }
    }

    fn server(&mut self, ui: &mut Ui, rows: &mut Rows) {
        let open = self.server_open;
        if rows.row(ui, Row::new(Lead::Icon(Icon::Server), tr!("Your own Figaro server"), tr!("With a graphics card: Supertonic, Qwen3-TTS, and it finds buttons on the screenshot"), Tail::Fold(open)), (false, !open)).row {
            self.server_open = !open;
        }
        if !open {
            return;
        }
        let before = (self.brain.gpu_url.clone(), self.brain.gpu_token.clone());
        let mut left = rows.field(ui, tr!("Address"), "https://gpu.example.com", &mut self.brain.gpu_url, false, (false, false));
        left |= rows.field(ui, tr!("Token: the server's owner gives it"), "sdk_…", &mut self.brain.gpu_token, true, (false, false));
        self.edited |= before != (self.brain.gpu_url.clone(), self.brain.gpu_token.clone());
        if left {
            self.keep_fields();
        }
        if std::env::var("FIGARO_GPU_TOKEN").is_ok_and(|v| !v.trim().is_empty()) {
            rows.text(ui, tr!("The token comes from the FIGARO_GPU_TOKEN variable, which wins over this field."), false);
        }
        if rows.row(ui, Row::new(Lead::Icon(Icon::Search), tr!("Find buttons on the screenshot"), tr!("When a window does not name them. The screenshot then goes to this server"), Tail::Switch(self.brain.ground_with_gpu)), (false, false)).row {
            self.brain(|b| b.ground_with_gpu = !b.ground_with_gpu);
        }
        let said = self.said.lock().unwrap().clone();
        if self.check(ui, rows, &said, tr!("Whether it answers and takes the token"), tr!("Check")) {
            self.keep_fields();
            let (url, token) = (self.brain.url(), self.brain.token());
            ask(&self.said, ui.ctx(), move || crate::brain::check(url.as_deref(), token.as_deref()));
        }
        if rows.row(ui, Row::new(Lead::Icon(Icon::File), tr!("How to set one up"), tr!("Step by step, in English"), Tail::Button(tr!("Open"))), (false, true)).row && !self.sample {
            ui.ctx().open_url(OpenUrl::new_tab(crate::update::page("server/README.md")));
        }
    }

    /// The row that tries what was entered: true when it was pressed.
    fn check(&self, ui: &mut Ui, rows: &mut Rows, said: &Option<Result<String, String>>, idle: &str, word: &str) -> bool {
        let (note, ink) = match said {
            None => (idle, None),
            Some(Ok(t)) => (t.as_str(), None),
            Some(Err(t)) => (t.as_str(), Some(rows.look.red)),
        };
        rows.row(ui, Row::new(Lead::Icon(Icon::Check), tr!("Try it"), note, Tail::Button(word)).ink(ink), (false, false)).row && !self.sample
    }
}
