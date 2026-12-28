//! Everything about macOS.
#![allow(non_upper_case_globals)]

pub mod hotkey;
pub mod paste;
/// Permissions live in a separate module, `macperm`; what dictation needs is here.
/// Whether "Reduce motion" is turned on in macOS: then the words do not fly.
pub fn reduce_motion() -> bool {
    pool(|| {
        // SAFETY: reading an accessibility setting.
        unsafe {
            let workspace: *mut objc2::runtime::AnyObject = objc2::msg_send![objc2::class!(NSWorkspace), sharedWorkspace];
            let on: objc2::runtime::Bool = objc2::msg_send![workspace, accessibilityDisplayShouldReduceMotion];
            on.as_bool()
        }
    })
}

pub mod permissions {
    pub use macperm::status::{accessibility, ask_accessibility, ask_microphone, in_app_bundle, microphone, microphone_usable, Access};
}
pub mod speech;
pub mod volume;

mod ffi;

/// Which modifiers are pressed right now (no permissions are needed for this).
pub fn modifier_flags() -> u64 {
    // SAFETY: the function only reads the state of the session.
    unsafe { ffi::CGEventSourceFlagsState(0) }
}

/// Runs the code in its own pool: without one, background threads pile up Cocoa objects.
pub(crate) fn pool<T>(work: impl FnOnce() -> T) -> T {
    objc2::rc::autoreleasepool(|_| work())
}
