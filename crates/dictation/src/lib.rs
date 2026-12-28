//! Dictation as a separate module. There is no window here: a program (or another project) starts
//! [`Dictation`], reads its [`Status`] and draws whatever it wants.
//!
//! - [`gesture`]: what pressing the key means (hold, press, double press);
//! - [`session`]: the course of one dictation: recording, recognition, insertion;
//! - [`engine`]: speech to text (the program's own, Apple or Whisper, all on this Mac);
//! - [`quick`]: the recognition that comes with the program, also on Windows;
//! - [`indicator`]: drawing the indicator out of dots;
//! - [`flight`]: the calculations of the "word flight" from the indicator to the input field;
//! - [`mac`]: everything about macOS: a key in any app, insertion, permissions.
//!
//! Everything but [`models`], [`quick`] and [`text`] is for macOS: on Windows Figaro takes only these from here.
//!
//! The values and their sources are in the crate's `README.md`.

#[cfg(target_os = "macos")]
pub mod audio;
#[cfg(target_os = "macos")]
pub mod engine;
#[cfg(target_os = "macos")]
mod files;
#[cfg(target_os = "macos")]
pub mod flight;
#[cfg(target_os = "macos")]
pub mod gesture;
#[cfg(target_os = "macos")]
pub mod indicator;
#[cfg(target_os = "macos")]
pub mod mac;
mod folder;
pub mod models;
pub mod quick;
#[cfg(target_os = "macos")]
pub mod session;
#[cfg(target_os = "macos")]
pub mod settings;
#[cfg(target_os = "macos")]
pub mod shortcut;
pub mod text;
#[cfg(target_os = "macos")]
pub mod timing;
#[cfg(target_os = "macos")]
pub mod tones;
#[cfg(target_os = "macos")]
pub mod vocabulary;

#[cfg(target_os = "macos")]
pub use session::{Dictation, Flight, Phase, Status};
#[cfg(target_os = "macos")]
pub use settings::Settings;
