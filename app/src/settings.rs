//! `settings.json` in the data folder: how dictation is recognized (a local Whisper
//! model or a transcription service) and, on Windows, the key held to speak.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Whose key `api_key` is. Older files name other services too; only OpenAI's key
/// is used for speech, the rest are kept so that such a file still reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Provider {
    OpenAI,
    OpenRouter,
    Anthropic,
    Gemini,
    Ollama,
    LmStudio,
    Custom,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub provider: Provider,
    pub api_key: String,
    pub stt_url: String,
    pub stt_model: String,
    pub stt_language: String,
    /// Path of a local Whisper model (ggml *.bin); empty = find one automatically.
    pub stt_local_model: String,
    /// The person chose the service although a Whisper model is there too.
    pub stt_service: bool,
    /// The person chose the recognition that comes with the program although another is there too.
    pub stt_quick: bool,
    /// Windows: the key held to speak (`right_alt`, `right_ctrl`, `ctrl`, `f9`); macOS keeps its own in the dictation's settings.
    pub ear_key: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            provider: Provider::OpenAI,
            api_key: String::new(),
            stt_url: "https://api.openai.com/v1".into(),
            stt_model: "gpt-4o-mini-transcribe".into(),
            // empty: the language is recognized from the speech; in English it is
            stt_language: if lang::now() == lang::Lang::English { String::new() } else { lang::now().code().into() },
            stt_local_model: String::new(),
            stt_service: false,
            stt_quick: false,
            ear_key: "right_alt".into(),
        }
    }
}

pub fn path() -> PathBuf {
    crate::datadir::dir().join("settings.json")
}

impl Settings {
    pub fn load() -> Settings {
        std::fs::read_to_string(path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    /// Key for OpenAI's speech-to-text.
    pub fn openai_key(&self) -> String {
        if self.provider == Provider::OpenAI && !self.api_key.trim().is_empty() {
            return self.api_key.trim().to_string();
        }
        std::env::var("OPENAI_API_KEY").unwrap_or_else(|_| self.api_key.trim().to_string())
    }

    /// Changes some of the settings. A file that is there but cannot be read is left alone:
    /// it may hold a key, and saving the defaults over it would lose it.
    #[cfg(target_os = "windows")]
    pub fn change(change: impl FnOnce(&mut Settings)) -> Result<(), String> {
        let mut s = match std::fs::read_to_string(path()) {
            Ok(text) => serde_json::from_str(&text).map_err(|_| crate::tr!("Figaro's settings cannot be read, so nothing was changed in them"))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Settings::default(),
            Err(e) => return Err(e.to_string()),
        };
        change(&mut s);
        s.save()
    }

    #[cfg(target_os = "windows")]
    fn save(&self) -> Result<(), String> {
        let p = path();
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        // it may hold a key: closed to others before it goes in
        crate::datadir::write_whole(&p, text.as_bytes(), true).map_err(|e| e.to_string())
    }
}
