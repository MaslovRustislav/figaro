//! How the words get into another app: the clipboard, ⌘V and bringing back the earlier contents.
//!
//! - [`focus`]: what app and field are in front of us;
//! - [`clipboard`]: the clipboard: snapshot, write and return;
//! - [`keys`]: our key presses: ⌘V, typing and erasing.
mod clipboard;
mod focus;
mod keys;

pub use clipboard::{change_count, self_check, snapshot, write_text, Snapshot};
pub use focus::{bring_back, caret, front, landing, preceding_char, Secrecy, Target};
pub use keys::{press_command_v, press_delete, type_text, typing_chunks, wait_modifiers_released};

use crate::timing::CLIPBOARD_RESTORE_MS;
use lang::{tr, trf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// The field could not be checked: nothing is inserted into it automatically.
pub fn unchecked_field() -> &'static str {
    tr!("Could not check the input field: copied, press ⌘V")
}

#[derive(Clone, Debug, PartialEq)]
pub enum Route {
    Paste,
    /// Only to the clipboard, with an explanation.
    Copy(String),
    /// Nowhere: a password field.
    Refuse(String),
}

/// The rules for choosing what to do with the final text. It is inserted automatically only if it is one app both at
/// the press and now, and the field is certainly not a password.
pub fn route(copy_only: bool, trusted: bool, at_press: Option<&Target>, now: Option<&Target>) -> Route {
    if at_press.is_some_and(Target::is_secure) || now.is_some_and(Target::is_secure) {
        return Route::Refuse(tr!("A password field: not inserted").into());
    }
    if copy_only || !trusted {
        return Route::Copy(tr!("Copied: press ⌘V").into());
    }
    match (at_press, now) {
        (Some(a), Some(b)) if a.pid != b.pid => Route::Copy(trf!("{} took over the input: copied, press ⌘V", b.name)),
        (Some(a), Some(b)) if a.is_plain() && b.is_plain() => Route::Paste,
        _ => Route::Copy(unchecked_field().into()),
    }
}

#[derive(Debug, PartialEq)]
pub enum Delivery {
    /// The words were sent to the app.
    Sent,
    /// While we were getting ready, inserting became impossible: nothing went to the app.
    Held,
    /// Pressing ⌘V failed: the words are on the clipboard.
    InClipboard,
    Failed(String),
}

#[derive(Debug)]
pub struct Pasted {
    pub delivery: Delivery,
    /// The earlier contents of the clipboard could not be brought back: this must be told.
    pub clipboard_problem: Option<String>,
}

impl From<Delivery> for Pasted {
    fn from(delivery: Delivery) -> Pasted {
        Pasted { delivery, clipboard_problem: None }
    }
}

/// Inserts text and, if needed, brings back the earlier clipboard, if nobody has changed it in the meantime.
/// `may` is asked right before the sending: while we waited for the keys to be released, the person may have gone to another
/// app or changed their mind. When the earlier clipboard cannot be saved or our own cannot be kept, the clipboard is
/// not touched: the words are typed letter by letter.
pub fn paste(text: &str, restore_clipboard: bool, input: &AtomicU64, may: &mut dyn FnMut() -> bool) -> Pasted {
    wait_modifiers_released();
    if !may() {
        return Delivery::Held.into();
    }
    let before = match restore_clipboard.then(snapshot) {
        Some(Ok(before)) => Some(before),
        Some(Err(_)) => return type_instead(text, input, may).into(),
        None => None,
    };
    // `ours` is the number of the clipboard change made by this very write. It is written only while the clipboard is the one
    // the snapshot was taken of: what was copied in the meantime is not overwritten.
    let expected = before.as_ref().map_or_else(change_count, |b| b.count);
    let Some((ours, written)) = clipboard::write_owned(text, restore_clipboard, expected) else {
        return type_instead(text, input, may).into();
    };
    let mut problem = None;
    let before = before.filter(|b| {
        let untouched = b.followed_by(ours);
        if !untouched {
            problem = Some(tr!("The clipboard was changed during the insertion: its earlier contents were not brought back").to_string());
        }
        untouched
    });
    let give_back = |problem: &mut Option<String>| {
        if let Some(before) = before.as_ref() {
            if let Err(why) = clipboard::restore_over(before, ours) {
                *problem = Some(trf!("Could not bring back the earlier clipboard: {why}", why = why));
            }
        }
    };
    let delivery = if !written {
        give_back(&mut problem);
        Delivery::Failed(tr!("Could not write to the clipboard").into())
    } else if change_count() != ours {
        // The clipboard already holds someone else's contents: ⌘V would insert them.
        type_instead(text, input, may)
    } else if !may() {
        give_back(&mut problem);
        Delivery::Held
    } else if change_count() != ours {
        // `may` does not ask the apps instantly: the clipboard could have been replaced in that time.
        type_instead(text, input, may)
    } else if !press_command_v() {
        Delivery::InClipboard
    } else {
        if before.is_some() {
            std::thread::sleep(Duration::from_millis(CLIPBOARD_RESTORE_MS));
            give_back(&mut problem);
        }
        Delivery::Sent
    };
    Pasted { delivery, clipboard_problem: problem }
}

/// Types the words without touching the clipboard. Once typing, it stops at any input of the person: a click into
/// another field of the same app would take the rest there.
fn type_instead(text: &str, input: &AtomicU64, may: &mut dyn FnMut() -> bool) -> Delivery {
    // The mark is taken before the first question to the app: a click during it stops the typing too.
    let started = input.load(Ordering::SeqCst);
    let mut steady = || may() && input.load(Ordering::SeqCst) == started;
    match type_text(text, &mut |_| steady()) {
        Ok(()) => Delivery::Sent,
        Err(0) if !may() => Delivery::Held,
        Err(0) => Delivery::Failed(tr!("Could not type the text").into()),
        Err(_) => Delivery::Failed(tr!("The text was not typed completely").into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(pid: i32, secrecy: Secrecy) -> Target {
        Target { pid, name: "Notes".into(), secrecy }
    }

    #[test]
    fn routes() {
        let a = target(1, Secrecy::Plain);
        assert_eq!(route(false, true, Some(&a), Some(&a)), Route::Paste);
        assert!(matches!(route(true, true, Some(&a), Some(&a)), Route::Copy(_)));
        assert!(matches!(route(false, false, Some(&a), Some(&a)), Route::Copy(_)));
        assert!(matches!(route(false, true, Some(&a), Some(&target(2, Secrecy::Plain))), Route::Copy(_)));
        assert!(matches!(route(false, true, Some(&a), Some(&target(1, Secrecy::Secure))), Route::Refuse(_)));
    }

    #[test]
    fn nothing_is_inserted_into_an_unchecked_field() {
        let (plain, unknown) = (target(1, Secrecy::Plain), target(1, Secrecy::Unknown));
        for (at_press, now) in [(Some(&plain), Some(&unknown)), (Some(&unknown), Some(&plain)), (None, Some(&plain)), (Some(&plain), None), (None, None)] {
            assert!(matches!(route(false, true, at_press, now), Route::Copy(_)));
        }
    }
}
