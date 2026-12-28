//! What is allowed now, and the system's permission prompts.
use crate::pool;
use lang::tr;
use block2::RcBlock;
use objc2::runtime::{AnyObject, Bool};
use objc2::{class, msg_send};
use objc2_foundation::NSString;
use std::ffi::{c_void, CStr};
use std::path::Path;

#[link(name = "AVFoundation", kind = "framework")]
extern "C" {}

#[link(name = "Speech", kind = "framework")]
extern "C" {}

/// The `Info.plist` strings without which macOS terminates a program that asks for a permission.
pub const MICROPHONE_USAGE: &str = "NSMicrophoneUsageDescription";
pub const SPEECH_USAGE: &str = "NSSpeechRecognitionUsageDescription";

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AXIsProcessTrustedWithOptions(options: *const c_void) -> u8;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Granted,
    Denied,
    /// macOS has not asked yet.
    NotAsked,
}

/// Whether Accessibility is granted. Asks nothing.
pub fn accessibility() -> bool {
    // SAFETY: a function without arguments.
    unsafe { AXIsProcessTrusted() != 0 }
}

/// The system prompt for Accessibility; it also makes the app appear in the list.
pub fn ask_accessibility() {
    pool(|| {
        // SAFETY: NSDictionary is compatible with CFDictionary.
        unsafe {
            let yes: *mut AnyObject = msg_send![class!(NSNumber), numberWithBool: Bool::YES];
            let key = NSString::from_str("AXTrustedCheckOptionPrompt");
            let options: *mut AnyObject = msg_send![class!(NSDictionary), dictionaryWithObject: yes, forKey: &*key];
            AXIsProcessTrustedWithOptions(options as *const c_void);
        }
    })
}

/// The text of an NSString; none if there is no value or it is not a string.
unsafe fn string_of(value: *mut AnyObject) -> Option<String> {
    if value.is_null() {
        return None;
    }
    let is_string: Bool = msg_send![value, isKindOfClass: class!(NSString)];
    if !is_string.as_bool() {
        return None;
    }
    let utf8: *const std::ffi::c_char = msg_send![value, UTF8String];
    (!utf8.is_null()).then(|| CStr::from_ptr(utf8).to_string_lossy().into_owned())
}

/// The folder of the program's main bundle. Outside an `.app` it is just the folder the program is in.
fn main_bundle_path() -> Option<String> {
    pool(|| {
        // SAFETY: reading the path of our own bundle.
        unsafe {
            let bundle: *mut AnyObject = msg_send![class!(NSBundle), mainBundle];
            string_of(msg_send![bundle, bundlePath])
        }
    })
}

/// The executable belongs to this very bundle: it lies in `App.app/Contents/MacOS`.
fn belongs_to_app(executable: &Path, bundle: &Path) -> bool {
    let is_app = bundle.extension().is_some_and(|e| e.eq_ignore_ascii_case("app"));
    is_app && executable.parent() == Some(bundle.join("Contents/MacOS").as_path())
}

/// Whether we run as an app (`.app`). Only then does macOS ask for permissions on our behalf;
/// otherwise the request comes from the program that launched us, and without the right string macOS may terminate us.
pub fn in_app_bundle() -> bool {
    let real = |path: &Path| std::fs::canonicalize(path).ok();
    let executable = std::env::current_exe().ok().and_then(|p| real(&p));
    let bundle = main_bundle_path().and_then(|p| real(Path::new(&p)));
    executable.zip(bundle).is_some_and(|(e, b)| belongs_to_app(&e, &b))
}

/// A non-empty string from the main bundle's `Info.plist`.
fn usage_description(key: &str) -> Option<String> {
    pool(|| {
        // SAFETY: reading our own `Info.plist`.
        unsafe {
            let bundle: *mut AnyObject = msg_send![class!(NSBundle), mainBundle];
            string_of(msg_send![bundle, objectForInfoDictionaryKey: &*NSString::from_str(key)])
        }
    })
    .filter(|text| !text.trim().is_empty())
}

/// Why the permission cannot be asked for.
fn request_problem(in_app: bool, described: bool) -> Option<&'static str> {
    match (in_app, described) {
        (false, _) => Some(tr!("Open the app so that macOS can ask for permission")),
        (true, false) => Some(tr!("This build of the app does not explain why it needs the permission, so macOS will not let it ask. Build the app again")),
        (true, true) => None,
    }
}

/// Whether the system prompt can be shown for a permission that needs the `usage_key` string in
/// `Info.plist`. Without it macOS does not ask but terminates the program.
pub fn can_ask(usage_key: &str) -> Result<(), &'static str> {
    match request_problem(in_app_bundle(), usage_description(usage_key).is_some()) {
        Some(why) => Err(why),
        None => Ok(()),
    }
}

fn access_of(status: isize) -> Access {
    match status {
        3 => Access::Granted,
        0 => Access::NotAsked,
        _ => Access::Denied,
    }
}

/// Access to the microphone. Asks nothing.
pub fn microphone() -> Access {
    pool(|| {
        // SAFETY: reading the status requests nothing.
        access_of(unsafe { msg_send![class!(AVCaptureDevice), authorizationStatusForMediaType: &*NSString::from_str("soun")] })
    })
}

/// Permission for speech recognition. Asks nothing.
pub fn speech_recognition() -> Access {
    pool(|| {
        // SAFETY: reading the status requests nothing.
        access_of(unsafe { msg_send![class!(SFSpeechRecognizer), authorizationStatus] })
    })
}

/// The system prompt for the microphone. It is not shown when asking is not possible: macOS would
/// terminate the program; the reason is returned instead.
pub fn ask_microphone() -> Result<(), &'static str> {
    // Already answered: there is nothing to ask (and outside an .app this is not an error).
    if microphone() != Access::NotAsked {
        return Ok(());
    }
    can_ask(MICROPHONE_USAGE)?;
    pool(|| {
        let handler = RcBlock::new(|_granted: Bool| {});
        // SAFETY: the system copies the block and calls it on its own queue.
        unsafe {
            let _: () = msg_send![class!(AVCaptureDevice), requestAccessForMediaType: &*NSString::from_str("soun"), completionHandler: &*handler];
        }
    });
    Ok(())
}

/// Whether the microphone can be opened now without the risk of being terminated by the system.
pub fn microphone_usable() -> Result<(), &'static str> {
    match microphone() {
        Access::Granted => Ok(()),
        Access::Denied => Err(tr!("Allow access to the microphone in System Settings")),
        // Opening the microphone will itself bring up the system prompt.
        Access::NotAsked => can_ask(MICROPHONE_USAGE),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_that_only_looks_like_a_bundle_is_not_one() {
        let app = Path::new("/Applications/D.app");
        assert!(belongs_to_app(Path::new("/Applications/D.app/Contents/MacOS/d"), app));
        assert!(!belongs_to_app(Path::new("/x/E.app/Contents/MacOS/tools/d"), Path::new("/x/E.app/Contents/MacOS/tools")));
        assert!(!belongs_to_app(Path::new("/Applications/D.app/Contents/Helpers/d"), app));
    }

    #[test]
    fn asking_needs_both_a_bundle_and_an_explanation() {
        assert!(request_problem(true, true).is_none());
        assert!(request_problem(true, false).is_some());
        assert!(request_problem(false, true).is_some());
    }
}
