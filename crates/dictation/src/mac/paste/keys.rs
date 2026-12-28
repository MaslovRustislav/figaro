//! Our key presses: ⌘V, typing letter by letter and erasing. They are marked so that the tap does not take them
//! for the person's input.
use crate::mac::ffi::*;
use crate::mac::hotkey::OWN_EVENT_MARK;
use crate::mac::modifier_flags;
use crate::timing::*;
use std::time::{Duration, Instant};

const COMMAND_FLAG: u64 = 0x10_0000;
const KEY_V: u16 = 9;
const KEY_DELETE: u16 = 51;
const FIELD_USER_DATA: u32 = 42;
/// How many UTF-16 units fit into one keyboard event.
const TYPE_CHUNK: usize = 20;
/// Pauses after a piece of text and after erasing, so that the app keeps up.
const TYPE_PAUSE: Duration = Duration::from_millis(4);
const DELETE_PAUSE: Duration = Duration::from_millis(3);

/// Waits until the user releases the modifiers, so that ⌘V does not turn into ⌥⌘V.
pub fn wait_modifiers_released() {
    let started = Instant::now();
    while started.elapsed() < Duration::from_millis(MODIFIER_LIMIT_MS) {
        if !crate::shortcut::Mods::from_flags(modifier_flags()).any() {
            return;
        }
        std::thread::sleep(Duration::from_millis(MODIFIER_POLL_MS));
    }
}

struct Event(CGEventRef);

impl Drop for Event {
    fn drop(&mut self) {
        // SAFETY: the event was created by us and is released once.
        unsafe { CFRelease(self.0) }
    }
}

fn event(key: u16, down: bool, flags: u64, text: Option<&[u16]>) -> Option<Event> {
    // SAFETY: the string is copied into the event during the call.
    unsafe {
        let made = CGEventCreateKeyboardEvent(std::ptr::null(), key, down);
        if made.is_null() {
            return None;
        }
        CGEventSetFlags(made, flags);
        if let Some(text) = text {
            CGEventKeyboardSetUnicodeString(made, text.len(), text.as_ptr());
        }
        CGEventSetIntegerValueField(made, FIELD_USER_DATA, OWN_EVENT_MARK);
        Some(Event(made))
    }
}

/// Presses and releases a key. Both events are created beforehand: otherwise the key could stay
/// "held down". `false`: nothing was sent.
fn press(key: u16, flags: u64, text: Option<&[u16]>, held: Duration) -> bool {
    let (Some(down), Some(up)) = (event(key, true, flags, text), event(key, false, flags, text)) else { return false };
    // SAFETY: the events are alive until the end of the function.
    unsafe { CGEventPost(0, down.0) };
    std::thread::sleep(held);
    // SAFETY: the same.
    unsafe { CGEventPost(0, up.0) };
    true
}

/// `false`: ⌘V was not sent.
pub fn press_command_v() -> bool {
    let pause = Duration::from_millis(MODIFIER_POLL_MS);
    let sent = press(KEY_V, COMMAND_FLAG, None, pause);
    std::thread::sleep(pause);
    sent
}

/// Takes the steps in order, asking before each whether it may go on. The error is how many steps were taken.
fn steps<T>(all: impl IntoIterator<Item = T>, may: &mut dyn FnMut(usize) -> bool, mut act: impl FnMut(T) -> bool) -> Result<(), usize> {
    for (number, step) in all.into_iter().enumerate() {
        if !may(number) || !act(step) {
            return Err(number);
        }
    }
    Ok(())
}

/// Divides text into pieces no longer than `TYPE_CHUNK` UTF-16 units without breaking characters.
pub fn typing_chunks(text: &str) -> Vec<Vec<u16>> {
    let mut chunks: Vec<Vec<u16>> = Vec::new();
    for c in text.chars() {
        let mut units = [0u16; 2];
        let units = c.encode_utf16(&mut units);
        match chunks.last_mut() {
            Some(last) if last.len() + units.len() <= TYPE_CHUNK => last.extend_from_slice(units),
            _ => chunks.push(units.to_vec()),
        }
    }
    chunks
}

/// Types text where the caret is without touching the clipboard. `may` is asked before every piece.
/// The error is how many bytes of the text (from the start) were typed after all.
pub fn type_text(text: &str, may: &mut dyn FnMut(usize) -> bool) -> Result<(), usize> {
    let chunks = typing_chunks(text);
    steps(&chunks, may, |chunk| {
        // Without modifiers: the dictation key may be held down at this time.
        let sent = press(0, 0, Some(chunk), Duration::ZERO);
        std::thread::sleep(TYPE_PAUSE);
        sent
    })
    .map_err(|done| chunks[..done].iter().map(|c| String::from_utf16_lossy(c).len()).sum())
}

/// Presses Delete `times` times, asking `may` before each. The error is how many times it was pressed after all.
pub fn press_delete(times: usize, may: &mut dyn FnMut(usize) -> bool) -> Result<(), usize> {
    steps(0..times, may, |_| {
        let sent = press(KEY_DELETE, 0, None, Duration::ZERO);
        std::thread::sleep(DELETE_PAUSE);
        sent
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_text_is_typed_in_pieces() {
        let chunks = typing_chunks(&"я".repeat(45));
        assert_eq!(chunks.iter().map(Vec::len).collect::<Vec<_>>(), [20, 20, 5]);
    }

    #[test]
    fn a_long_edit_stops_as_soon_as_it_may_not_go_on() {
        let mut done = Vec::new();
        let result = steps(0..10, &mut |step| step < 3, |n| {
            done.push(n);
            true
        });
        assert_eq!((result, done), (Err(3), vec![0, 1, 2]));
    }
}
