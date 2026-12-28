//! Apple's system speech recognition (SFSpeechRecognizer), only on the Mac itself.
use super::permissions::{in_app_bundle, Access};
use lang::{tr, trf};
use macperm::status::{can_ask, speech_recognition, SPEECH_USAGE};
use super::pool;
use crate::engine::{cancelled_text, timed_out_text};
use crate::files::PrivateFile;
use block2::RcBlock;
use objc2::runtime::{AnyObject, Bool};
use objc2::{class, msg_send};
use objc2_foundation::NSString;
use std::ffi::CStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[link(name = "Speech", kind = "framework")]
extern "C" {}

unsafe fn text_of(value: *mut AnyObject) -> String {
    if value.is_null() {
        return String::new();
    }
    let utf8: *const std::ffi::c_char = msg_send![value, UTF8String];
    if utf8.is_null() {
        String::new()
    } else {
        CStr::from_ptr(utf8).to_string_lossy().into_owned()
    }
}

/// The system's language, like `ru-RU`.
pub fn system_locale() -> String {
    system_locales().into_iter().next().unwrap_or_else(|| "ru-RU".into())
}

/// The languages the person has chosen in the system, the main one first.
pub fn system_locales() -> Vec<String> {
    pool(|| {
        // SAFETY: reading the list of languages.
        unsafe {
            let list: *mut AnyObject = msg_send![class!(NSLocale), preferredLanguages];
            let n: usize = msg_send![list, count];
            (0..n)
                .map(|k| {
                    let one: *mut AnyObject = msg_send![list, objectAtIndex: k];
                    text_of(one)
                })
                .filter(|t| !t.is_empty())
                .collect()
        }
    })
}

/// The closest language Apple knows: the system may have `ru-MD`, for example, while recognition exists only for `ru-RU`.
pub fn closest_locale(wanted: &str, supported: &[String]) -> String {
    let wanted = wanted.replace('_', "-");
    if supported.contains(&wanted) {
        return wanted;
    }
    let language = wanted.split('-').next().unwrap_or("").to_lowercase();
    let usual = if language == "en" { "en-US".to_string() } else { format!("{language}-{}", language.to_uppercase()) };
    if supported.contains(&usual) {
        return usual;
    }
    supported.iter().find(|s| s.split('-').next() == Some(language.as_str())).cloned().unwrap_or(wanted)
}

/// All languages Apple's recognition knows.
pub fn supported_locales() -> Vec<String> {
    pool(|| {
        // SAFETY: reading the set of locales.
        unsafe {
            let set: *mut AnyObject = msg_send![class!(SFSpeechRecognizer), supportedLocales];
            let list: *mut AnyObject = msg_send![set, allObjects];
            let count: usize = msg_send![list, count];
            let mut all: Vec<String> = (0..count)
                .map(|i| {
                    let locale: *mut AnyObject = msg_send![list, objectAtIndex: i];
                    let id: *mut AnyObject = msg_send![locale, localeIdentifier];
                    text_of(id).replace('_', "-")
                })
                .collect();
            all.sort();
            all
        }
    })
}

pub fn authorization() -> Access {
    speech_recognition()
}

/// The system prompt about speech recognition. When asking is not possible, returns the reason.
pub fn ask_authorization() -> Result<(), &'static str> {
    can_ask(SPEECH_USAGE)?;
    pool(|| {
        let handler = RcBlock::new(|_status: isize| {});
        // SAFETY: the system copies the block.
        unsafe {
            let _: () = msg_send![class!(SFSpeechRecognizer), requestAuthorization: &*handler];
        }
    });
    Ok(())
}

/// The recognizer for a language; the caller releases it.
unsafe fn recognizer(locale: &str) -> *mut AnyObject {
    let locale: *mut AnyObject = msg_send![class!(NSLocale), localeWithLocaleIdentifier: &*NSString::from_str(locale)];
    let made: *mut AnyObject = msg_send![class!(SFSpeechRecognizer), alloc];
    msg_send![made, initWithLocale: locale]
}

/// Whether Apple can recognize this language right now without sending the sound over the network.
pub fn availability(locale: &str) -> Result<(), String> {
    if !in_app_bundle() {
        return Err(tr!("Apple recognition works only when the app is opened from its bundle").into());
    }
    match authorization() {
        Access::Granted => {}
        Access::NotAsked => return Err(tr!("Access to speech recognition is not allowed yet").into()),
        Access::Denied => return Err(tr!("Speech recognition is turned off in System Settings").into()),
    }
    pool(|| {
        // SAFETY: the object is created and released here.
        unsafe {
            let r = recognizer(locale);
            if r.is_null() {
                return Err(tr!("This Mac does not recognize speech in this language").to_string());
            }
            let on_device: Bool = msg_send![r, supportsOnDeviceRecognition];
            let _: () = msg_send![r, release];
            if on_device.as_bool() {
                Ok(())
            } else {
                Err(tr!("This Mac does not recognize speech in this language without the internet").into())
            }
        }
    })
}

pub fn transcribe(locale: &str, vocabulary: &[String], pcm: &[f32], cancel: &Arc<AtomicBool>, limit_s: f64) -> Result<String, String> {
    availability(locale)?;
    // Every recognition has its own file; it is deleted however the recognition ends.
    let why = |e: std::io::Error| trf!("Could not write the sound for recognition: {e}", e = e);
    let mut file = PrivateFile::create(&std::env::temp_dir(), "figaro-speech", ".wav").map_err(why)?;
    file.write(&crate::tones::wav_bytes(pcm, crate::audio::ENGINE_RATE)).map_err(why)?;
    pool(|| {
        let (tx, rx) = std::sync::mpsc::channel::<Result<String, String>>();
        // SAFETY: all objects live until the answer comes or the task is cancelled.
        unsafe {
            let r = recognizer(locale);
            let queue: *mut AnyObject = msg_send![class!(NSOperationQueue), new];
            let _: () = msg_send![r, setQueue: queue];
            let url: *mut AnyObject = msg_send![class!(NSURL), fileURLWithPath: &*NSString::from_str(&file.path().to_string_lossy())];
            let made: *mut AnyObject = msg_send![class!(SFSpeechURLRecognitionRequest), alloc];
            let request: *mut AnyObject = msg_send![made, initWithURL: url];
            let _: () = msg_send![request, setRequiresOnDeviceRecognition: Bool::YES];
            // A hint to Apple that this is dictation (1), and the words from the vocabulary: this way rare names are not replaced by similar ones.
            let _: () = msg_send![request, setTaskHint: 1isize];
            if !vocabulary.is_empty() {
                let words: *mut AnyObject = msg_send![class!(NSMutableArray), array];
                for word in vocabulary {
                    let _: () = msg_send![words, addObject: &*NSString::from_str(word)];
                }
                let _: () = msg_send![request, setContextualStrings: words];
            }
            let _: () = msg_send![request, setShouldReportPartialResults: Bool::NO];
            let punctuates: Bool = msg_send![request, respondsToSelector: objc2::sel!(setAddsPunctuation:)];
            if punctuates.as_bool() {
                let _: () = msg_send![request, setAddsPunctuation: Bool::YES];
            }
            let handler = RcBlock::new(move |result: *mut AnyObject, error: *mut AnyObject| {
                if !error.is_null() {
                    let why: *mut AnyObject = msg_send![error, localizedDescription];
                    let _ = tx.send(Err(text_of(why)));
                } else if !result.is_null() {
                    let done: Bool = msg_send![result, isFinal];
                    if done.as_bool() {
                        let best: *mut AnyObject = msg_send![result, bestTranscription];
                        let text: *mut AnyObject = msg_send![best, formattedString];
                        let _ = tx.send(Ok(text_of(text)));
                    }
                }
            });
            let task: *mut AnyObject = msg_send![r, recognitionTaskWithRequest: request, resultHandler: &*handler];
            let started = Instant::now();
            let answer = loop {
                match rx.recv_timeout(Duration::from_millis(50)) {
                    Ok(answer) => break answer,
                    Err(RecvTimeoutError::Disconnected) => break Err(tr!("Recognition was interrupted").into()),
                    Err(RecvTimeoutError::Timeout) => {
                        let cancelled = cancel.load(Ordering::Relaxed);
                        if cancelled || started.elapsed().as_secs_f64() > limit_s {
                            let _: () = msg_send![task, cancel];
                            break Err(if cancelled { cancelled_text() } else { timed_out_text() }.into());
                        }
                    }
                }
            };
            let _: () = msg_send![request, release];
            let _: () = msg_send![r, release];
            let _: () = msg_send![queue, release];
            answer
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_region_falls_back_to_the_usual_one() {
        let supported = vec!["en-GB".to_string(), "en-US".to_string(), "ru-RU".to_string()];
        assert_eq!(closest_locale("ru-MD", &supported), "ru-RU");
        assert_eq!(closest_locale("en_IN", &supported), "en-US");
        assert_eq!(closest_locale("fa-IR", &supported), "fa-IR");
    }
}
