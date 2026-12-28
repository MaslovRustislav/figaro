//! The two lists of System Settings that a program is dragged into, and how this copy of
//! Figaro gets there. The small window beside them is `win/beside.rs`.

use std::sync::atomic::{AtomicBool, Ordering};

/// The lists of System Settings that take a program dragged into them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum List {
    Accessibility,
    Screen,
}

impl List {
    /// As System Settings calls it: in the system's language, not the program's. Other names
    /// than the English ones are under `allow.list_names`.
    pub fn name(self, russian: bool) -> &'static str {
        let en = match self {
            List::Accessibility => "Accessibility",
            List::Screen => "Screen & System Audio Recording",
        };
        if russian { lang::lookup_in(lang::Lang::Russian, "allow.list_names", en).unwrap_or(en) } else { en }
    }

    /// The page of System Settings, and the list's name for `tccutil`.
    fn pane(self) -> (&'static str, &'static str) {
        match self {
            List::Accessibility => ("Privacy_Accessibility", "Accessibility"),
            List::Screen => ("Privacy_ScreenCapture", "ScreenCapture"),
        }
    }

    pub fn given(self) -> bool {
        let p = crate::desktop::permissions();
        match self {
            List::Accessibility => p.accessibility,
            List::Screen => p.screen || SCREEN.load(Ordering::Relaxed),
        }
    }
}

/// The lists whose entry this run has already removed and entered anew.
static RESET: std::sync::Mutex<Vec<List>> = std::sync::Mutex::new(Vec::new());

/// Run from where macOS keeps it apart (a download not moved yet): permissions and updates
/// then belong to a copy in a hidden folder that changes, so it is moved to Applications first.
pub fn apart() -> bool {
    crate::identity::bundle_path().is_some_and(|p| {
        let p = p.display().to_string();
        p.contains("/AppTranslocation/") || p.contains("/Downloads/")
    })
}

/// Screen Recording as a fresh process sees it: this one is told only after a restart.
static SCREEN: AtomicBool = AtomicBool::new(false);

pub fn screen_seen(given: bool) {
    SCREEN.store(given, Ordering::Relaxed);
}

/// The button “Allow”: enters this copy into the list. An entry left by a copy with another
/// signature keeps its switch on and gives nothing, and dragging the program in does not
/// replace it. So while there is no access our entry is removed first, and macOS enters this
/// copy anew and shows its own request, whose button opens System Settings: opening them here
/// as well would put two windows with instructions on the screen at once.
///
/// Only once in a run: a second press, after the person has turned the switch on and macOS
/// has not told this process yet, would wipe the very entry they just turned on. Every later
/// press only opens the list.
pub fn request(list: List) {
    std::thread::spawn(move || {
        let given = match list {
            List::Accessibility => list.given(),
            List::Screen => crate::home::screen_now(),
        };
        let first = !RESET.lock().unwrap().contains(&list);
        if !given && first {
            RESET.lock().unwrap().push(list);
            // a bare binary has no entry of its own: it would wipe that of the installed program
            let asked = if crate::identity::bundle_path().is_some() {
                crate::desktop::re_register(list.pane().1);
                true
            } else {
                false
            };
            if asked {
                return;
            }
        }
        open(list);
    });
}

/// Opens the list in System Settings.
pub fn open(list: List) {
    crate::desktop::open_privacy_settings(list.pane().0);
}
