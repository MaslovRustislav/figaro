//! The dictation key in any app: a macOS event tap on its own thread.
//! Needs Accessibility. Keys are not written down or saved anywhere.
use super::ffi::*;
use crate::shortcut::{cancel_mods_match, Mods, RawEvent, Shortcut};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

/// The mark of our own key presses (⌘V), so as not to take them for the user's.
pub const OWN_EVENT_MARK: i64 = 0x4449_4b54;

const LEFT_MOUSE_DOWN: u32 = 1;
const RIGHT_MOUSE_DOWN: u32 = 3;
/// The middle and side buttons: a click with them also moves the caret or inserts text.
const OTHER_MOUSE_DOWN: u32 = 25;
const KEY_DOWN: u32 = 10;
const KEY_UP: u32 = 11;
const FLAGS_CHANGED: u32 = 12;
const FIELD_AUTOREPEAT: u32 = 8;
const FIELD_KEYCODE: u32 = 9;
const FIELD_USER_DATA: u32 = 42;
const DISABLED_BY_TIMEOUT: u32 = 0xFFFF_FFFE;
const DISABLED_BY_USER: u32 = 0xFFFF_FFFF;

/// What the tap needs to know in order not to pass our keys on to the app.
#[derive(Clone, Default)]
pub struct Rules {
    pub trigger: Shortcut,
    pub cancel: Shortcut,
    /// A dictation is going on: the cancel key belongs to it then.
    pub recording: bool,
    /// Dictation is turned off, or a new shortcut is being recorded in the window.
    pub paused: bool,
    /// Keys whose press the app did not get: it must not get their repeats and release either.
    swallowed: Vec<u16>,
}

impl Rules {
    /// Whether to keep the event from going on to the app. Swallowing, once begun, is carried through to the release,
    /// whatever happens meanwhile to the modifiers, the rules or the pause.
    fn swallow(&mut self, event: &RawEvent) -> bool {
        match *event {
            RawEvent::KeyDown { key, repeat: true, .. } => self.swallowed.contains(&key),
            RawEvent::KeyDown { key, mods, .. } => {
                // A new press: the last release of this key may not have reached us.
                self.swallowed.retain(|k| *k != key);
                let cancel = self.recording && self.cancel.key == Some(key) && cancel_mods_match(&self.cancel, &self.trigger, mods);
                let trigger = self.trigger.key == Some(key) && self.trigger.modifiers_match(mods);
                let ours = !self.paused && (cancel || trigger);
                if ours {
                    self.swallowed.push(key);
                }
                ours
            }
            RawEvent::KeyUp { key } => match self.swallowed.iter().position(|k| *k == key) {
                Some(i) => {
                    self.swallowed.remove(i);
                    true
                }
                None => false,
            },
            RawEvent::Flags(_) | RawEvent::Mouse => false,
        }
    }
}

/// Whether the text or the caret in the app could have changed after this event.
fn touches_text(event: &RawEvent, swallowed: bool) -> bool {
    !swallowed && matches!(event, RawEvent::KeyDown { .. } | RawEvent::Mouse)
}

struct Context {
    rules: Arc<Mutex<Rules>>,
    sink: Sender<RawEvent>,
    /// The number of the person's last input. It grows right here, before the event reaches the app, and does not
    /// depend on the pause: it decides whether what was typed may be erased.
    input: Arc<AtomicU64>,
    tap: AtomicPtr<c_void>,
}

unsafe extern "C" fn callback(_proxy: *mut c_void, kind: u32, event: CGEventRef, user: *mut c_void) -> CGEventRef {
    // SAFETY: `user` is the Context, which lives as long as the thread runs.
    let context = unsafe { &*(user as *const Context) };
    if kind == DISABLED_BY_TIMEOUT || kind == DISABLED_BY_USER {
        // While the tap was stopped, input may have passed us by.
        context.input.fetch_add(1, Ordering::SeqCst);
        let tap = context.tap.load(Ordering::SeqCst);
        if !tap.is_null() {
            unsafe { CGEventTapEnable(tap, true) };
        }
        return event;
    }
    if unsafe { CGEventGetIntegerValueField(event, FIELD_USER_DATA) } == OWN_EVENT_MARK {
        return event;
    }
    let mods = Mods::from_flags(unsafe { CGEventGetFlags(event) });
    let key = unsafe { CGEventGetIntegerValueField(event, FIELD_KEYCODE) } as u16;
    let raw = match kind {
        KEY_DOWN => RawEvent::KeyDown { key, mods, repeat: unsafe { CGEventGetIntegerValueField(event, FIELD_AUTOREPEAT) } != 0 },
        KEY_UP => RawEvent::KeyUp { key },
        FLAGS_CHANGED => RawEvent::Flags(mods),
        LEFT_MOUSE_DOWN | RIGHT_MOUSE_DOWN | OTHER_MOUSE_DOWN => RawEvent::Mouse,
        _ => return event,
    };
    let swallow = context.rules.lock().is_ok_and(|mut rules| rules.swallow(&raw));
    if touches_text(&raw, swallow) {
        context.input.fetch_add(1, Ordering::SeqCst);
    }
    // Events go to the dictation on pause too: it decides what to do with them.
    let _ = context.sink.send(raw);
    if swallow {
        std::ptr::null_mut()
    } else {
        event
    }
}

/// Starts the tap. `false`: the system refused (no permission). `input` grows with every press and click that
/// reached the app.
pub fn start(rules: Arc<Mutex<Rules>>, sink: Sender<RawEvent>, input: Arc<AtomicU64>, alive: Arc<AtomicBool>) -> bool {
    let (ready_tx, ready_rx) = std::sync::mpsc::channel();
    let spawned = std::thread::Builder::new().name("dictation-hotkey".into()).spawn(move || {
        let context = Box::into_raw(Box::new(Context { rules, sink, input, tap: AtomicPtr::new(std::ptr::null_mut()) }));
        let mask = [LEFT_MOUSE_DOWN, RIGHT_MOUSE_DOWN, OTHER_MOUSE_DOWN, KEY_DOWN, KEY_UP, FLAGS_CHANGED].iter().fold(0u64, |m, k| m | (1 << k));
        // SAFETY: the usual sequence of creating a tap; the context is not freed while the loop runs.
        unsafe {
            // A session tap, at the head of the chain, with the right to hold an event back.
            let tap = CGEventTapCreate(1, 0, 0, mask, callback, context as *mut c_void);
            if tap.is_null() {
                drop(Box::from_raw(context));
                let _ = ready_tx.send(false);
                return;
            }
            (*context).tap.store(tap, Ordering::SeqCst);
            let source = CFMachPortCreateRunLoopSource(std::ptr::null(), tap, 0);
            CFRunLoopAddSource(CFRunLoopGetCurrent(), source, kCFRunLoopCommonModes);
            CGEventTapEnable(tap, true);
            alive.store(true, Ordering::SeqCst);
            let _ = ready_tx.send(true);
            CFRunLoopRun();
            alive.store(false, Ordering::SeqCst);
        }
    });
    spawned.is_ok() && ready_rx.recv().unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMMAND: u64 = 0x10_0000 | 0x8;

    fn rules() -> Rules {
        let trigger = Shortcut { command: true, key: Some(40), ..Default::default() };
        Rules { trigger, cancel: Shortcut::escape(), ..Default::default() }
    }

    fn down(flags: u64, repeat: bool) -> RawEvent {
        RawEvent::KeyDown { key: 40, mods: Mods::from_flags(flags), repeat }
    }

    #[test]
    fn repeats_and_release_follow_the_swallowed_press() {
        let mut r = rules();
        assert!(r.swallow(&down(COMMAND, false)));
        // ⌘ was released before the letter.
        assert!(r.swallow(&down(0, true)));
        assert!(r.swallow(&RawEvent::KeyUp { key: 40 }));
        assert!(!r.swallow(&down(0, false)));
        assert!(!r.swallow(&RawEvent::KeyUp { key: 40 }));
    }

    #[test]
    fn a_pause_does_not_leave_a_key_half_pressed() {
        let mut r = rules();
        assert!(r.swallow(&down(COMMAND, false)));
        r.paused = true;
        assert!(r.swallow(&down(COMMAND, true)));
        assert!(r.swallow(&RawEvent::KeyUp { key: 40 }));
        assert!(!r.swallow(&down(COMMAND, false)));
        r.paused = false;
        assert!(!r.swallow(&RawEvent::KeyUp { key: 40 }));
    }

    #[test]
    fn repeats_of_a_key_the_app_received_are_not_taken_away() {
        let mut r = rules();
        assert!(!r.swallow(&down(0, false)));
        assert!(!r.swallow(&down(COMMAND, true)));
    }

    #[test]
    fn typing_during_a_pause_still_counts() {
        let mut r = rules();
        r.paused = true;
        let event = down(COMMAND, false);
        let swallowed = r.swallow(&event);
        assert!(touches_text(&event, swallowed));
        assert!(!touches_text(&RawEvent::Flags(Mods::default()), false));
        assert!(!touches_text(&down(COMMAND, false), true));
    }
}
