//! macOS permissions for an app: Accessibility, the microphone, speech recognition.
//!
//! A small module of its own: besides the system it needs only `lang`, for the texts it
//! shows, and can be taken into another app with it.
//!
//! - [`status`]: whether it is allowed, and the system prompts.
//!
//! ```no_run
//! if !macperm::status::accessibility() {
//!     macperm::status::ask_accessibility();
//! }
//! ```

pub mod status;

pub use status::{in_app_bundle, Access};

/// Runs the code in its own pool: without one, background threads pile up Cocoa objects.
pub(crate) fn pool<T>(work: impl FnOnce() -> T) -> T {
    objc2::rc::autoreleasepool(|_| work())
}
