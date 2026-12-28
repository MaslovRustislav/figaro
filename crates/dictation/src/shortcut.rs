//! A keyboard shortcut: modifiers only (⌥, for example) or modifiers with an ordinary key.
use crate::gesture::Input;
use lang::{tr, trf};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    #[default]
    Either,
    Left,
    Right,
}

/// Which modifiers are pressed, with their side. Filled in from the flags of a macOS event.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub left_control: bool,
    pub right_control: bool,
    pub left_option: bool,
    pub right_option: bool,
    pub left_shift: bool,
    pub right_shift: bool,
    pub left_command: bool,
    pub right_command: bool,
    pub function: bool,
}

impl Mods {
    pub fn from_flags(flags: u64) -> Mods {
        // The low bits of CGEvent flags tell the left key from the right one.
        let mut m = Mods {
            left_control: flags & 0x1 != 0,
            right_control: flags & 0x2000 != 0,
            left_shift: flags & 0x2 != 0,
            right_shift: flags & 0x4 != 0,
            left_command: flags & 0x8 != 0,
            right_command: flags & 0x10 != 0,
            left_option: flags & 0x20 != 0,
            right_option: flags & 0x40 != 0,
            function: flags & 0x80_0000 != 0,
        };
        // Some event sources do not set the side bit: then we take the key for the left one.
        if flags & 0x4_0000 != 0 && !(m.left_control || m.right_control) {
            m.left_control = true;
        }
        if flags & 0x8_0000 != 0 && !(m.left_option || m.right_option) {
            m.left_option = true;
        }
        if flags & 0x2_0000 != 0 && !(m.left_shift || m.right_shift) {
            m.left_shift = true;
        }
        if flags & 0x10_0000 != 0 && !(m.left_command || m.right_command) {
            m.left_command = true;
        }
        m
    }

    pub fn control(&self) -> bool {
        self.left_control || self.right_control
    }
    pub fn option(&self) -> bool {
        self.left_option || self.right_option
    }
    pub fn shift(&self) -> bool {
        self.left_shift || self.right_shift
    }
    pub fn command(&self) -> bool {
        self.left_command || self.right_command
    }
    pub fn any(&self) -> bool {
        self.control() || self.option() || self.shift() || self.command() || self.function
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Shortcut {
    pub control: bool,
    pub option: bool,
    pub shift: bool,
    pub command: bool,
    pub function: bool,
    /// The macOS virtual code of the ordinary key, if there is one.
    pub key: Option<u16>,
    #[serde(default)]
    pub side: Side,
}

pub const KEY_ESCAPE: u16 = 53;

/// The bits of CGEvent flags that tell the left key from the right one.
const SIDE_BITS: u64 = 0x1 | 0x2 | 0x4 | 0x8 | 0x10 | 0x20 | 0x40 | 0x2000;

/// Whether the modifier is pressed on the required side; `family` is the left and right keys.
fn on_side(side: Side, (left, right): (bool, bool)) -> bool {
    match side {
        Side::Either => left || right,
        Side::Left => left,
        Side::Right => right,
    }
}

impl Shortcut {
    /// ⌥ on either side, the default.
    pub fn option_only() -> Shortcut {
        Shortcut { option: true, ..Default::default() }
    }

    pub fn escape() -> Shortcut {
        Shortcut { key: Some(KEY_ESCAPE), ..Default::default() }
    }

    pub fn modifier_count(&self) -> usize {
        [self.control, self.option, self.shift, self.command, self.function].iter().filter(|m| **m).count()
    }

    pub fn is_modifier_only(&self) -> bool {
        self.key.is_none()
    }

    /// Whether exactly these modifiers (and the required side) are pressed. The key is checked separately.
    pub fn modifiers_match(&self, m: Mods) -> bool {
        // macOS itself adds Fn to the arrows and F-keys, so with an ordinary key it is not checked.
        let function_ok = self.function == m.function || (self.key.is_some() && !self.function);
        if self.control != m.control()
            || self.option != m.option()
            || self.shift != m.shift()
            || self.command != m.command()
            || !function_ok
        {
            return false;
        }
        match self.side {
            Side::Either => true,
            Side::Left => !(m.right_control || m.right_option || m.right_shift || m.right_command),
            Side::Right => !(m.left_control || m.left_option || m.left_shift || m.left_command),
        }
    }

    /// All needed modifiers are pressed on the required side (and perhaps extra ones too).
    pub fn modifiers_contained(&self, m: Mods) -> bool {
        let held = |wanted: bool, family: (bool, bool)| !wanted || on_side(self.side, family);
        held(self.control, (m.left_control, m.right_control))
            && held(self.option, (m.left_option, m.right_option))
            && held(self.shift, (m.left_shift, m.right_shift))
            && held(self.command, (m.left_command, m.right_command))
            && (!self.function || m.function)
    }

    /// Whether the shortcut is being held, by flags read from the system right now. If they do not show which
    /// side is pressed, the side is not checked: otherwise the right key would count as released.
    pub fn still_held(&self, flags: u64) -> bool {
        let shortcut = if flags & SIDE_BITS == 0 { Shortcut { side: Side::Either, ..self.clone() } } else { self.clone() };
        shortcut.modifiers_contained(Mods::from_flags(flags))
    }

    /// The key symbols in order, for drawing them as keycaps.
    pub fn caps(&self) -> Vec<String> {
        let mut caps = Vec::new();
        if self.function {
            caps.push("fn".to_string());
        }
        if self.control {
            caps.push("⌃".to_string());
        }
        if self.option {
            caps.push("⌥".to_string());
        }
        if self.shift {
            caps.push("⇧".to_string());
        }
        if self.command {
            caps.push("⌘".to_string());
        }
        if let Some(key) = self.key {
            caps.push(key_name(key));
        }
        caps
    }

    pub fn label(&self) -> String {
        let text = self.caps().join(if self.key.is_some_and(|k| key_name(k).len() > 1) { " " } else { "" });
        match self.side {
            Side::Either => text,
            Side::Left => trf!("left {text}", text = text),
            Side::Right => trf!("right {text}", text = text),
        }
    }

    /// Why this shortcut does not suit dictation.
    pub fn problem(&self) -> Option<&'static str> {
        match self.key {
            None if self.modifier_count() == 0 => Some(tr!("Add a modifier")),
            None => None,
            Some(KEY_ESCAPE) => Some(tr!("Esc cancels dictation")),
            Some(key) => {
                let bare = !self.control && !self.option && !self.command;
                if bare && !is_function_key(key) {
                    return Some(tr!("Add a modifier"));
                }
                let only_command = self.command && !self.control && !self.option && !self.shift;
                // Space, Tab, Q, W, C, V, X, Z, A.
                if only_command && [49, 48, 12, 13, 8, 9, 7, 6, 0].contains(&key) {
                    return Some(tr!("macOS uses this shortcut"));
                }
                if key_name(key).starts_with('#') {
                    return Some(tr!("This key is not supported"));
                }
                None
            }
        }
    }
}

fn is_function_key(key: u16) -> bool {
    [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111, 105, 107, 113, 106, 64, 79, 80, 90].contains(&key)
}

/// The name of a key by its virtual code (ANSI layout).
pub fn key_name(key: u16) -> String {
    let name = match key {
        0 => "A", 11 => "B", 8 => "C", 2 => "D", 14 => "E", 3 => "F", 5 => "G", 4 => "H", 34 => "I", 38 => "J",
        40 => "K", 37 => "L", 46 => "M", 45 => "N", 31 => "O", 35 => "P", 12 => "Q", 15 => "R", 1 => "S",
        17 => "T", 32 => "U", 9 => "V", 13 => "W", 7 => "X", 16 => "Y", 6 => "Z",
        29 => "0", 18 => "1", 19 => "2", 20 => "3", 21 => "4", 23 => "5", 22 => "6", 26 => "7", 28 => "8", 25 => "9",
        49 => "Space", 36 => "↩", 48 => "⇥", 51 => "⌫", 53 => "Esc", 50 => "`", 27 => "-", 24 => "=",
        33 => "[", 30 => "]", 42 => "\\", 41 => ";", 39 => "'", 43 => ",", 47 => ".", 44 => "/",
        123 => "←", 124 => "→", 125 => "↓", 126 => "↑",
        122 => "F1", 120 => "F2", 99 => "F3", 118 => "F4", 96 => "F5", 97 => "F6", 98 => "F7", 100 => "F8",
        101 => "F9", 109 => "F10", 103 => "F11", 111 => "F12", 105 => "F13", 107 => "F14", 113 => "F15",
        106 => "F16", 64 => "F17", 79 => "F18", 80 => "F19", 90 => "F20",
        other => return format!("#{other}"),
    };
    name.to_string()
}

/// A keyboard or mouse event as the system sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RawEvent {
    Flags(Mods),
    KeyDown { key: u16, mods: Mods, repeat: bool },
    KeyUp { key: u16 },
    Mouse,
}

/// Turns the system's events into what [`crate::gesture::Gesture`] understands.
#[derive(Debug, Default)]
pub struct Matcher {
    active: bool,
    /// A foreign modifier was held: dictation does not start until all are released.
    tainted: bool,
}

impl Matcher {
    pub fn reset(&mut self) {
        self.active = false;
        self.tainted = false;
    }

    /// The shortcut counts as pressed.
    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn feed(&mut self, event: RawEvent, trigger: &Shortcut, cancel: &Shortcut) -> Option<Input> {
        match event {
            RawEvent::Flags(m) => {
                if !m.any() {
                    self.tainted = false;
                } else if !partial(trigger, m) {
                    self.tainted = true;
                }
                if self.active {
                    if !trigger.modifiers_contained(m) {
                        self.active = false;
                        return Some(Input::TriggerUp);
                    }
                    let extra = trigger.is_modifier_only() && !trigger.modifiers_match(m);
                    return extra.then_some(Input::Other);
                }
                if trigger.is_modifier_only() && trigger.modifiers_match(m) && !self.tainted {
                    self.active = true;
                    return Some(Input::TriggerDown);
                }
                // A foreign modifier interrupts the wait for the second press.
                let foreign = m.any() && !trigger.modifiers_contained(m) && !partial(trigger, m);
                foreign.then_some(Input::Other)
            }
            RawEvent::KeyDown { key, mods, repeat } => {
                if repeat {
                    return None;
                }
                if cancel.key == Some(key) && cancel_mods_match(cancel, trigger, mods) {
                    return Some(Input::Cancel);
                }
                if trigger.key == Some(key) && trigger.modifiers_match(mods) {
                    self.active = true;
                    return Some(Input::TriggerDown);
                }
                Some(Input::Other)
            }
            RawEvent::KeyUp { key } => {
                if self.active && trigger.key == Some(key) {
                    self.active = false;
                    return Some(Input::TriggerUp);
                }
                None
            }
            RawEvent::Mouse => Some(Input::Other),
        }
    }
}

/// Only some of the shortcut's modifiers are pressed (and on the required side): the person is still pressing it.
fn partial(s: &Shortcut, m: Mods) -> bool {
    let fits = |wanted: bool, (left, right): (bool, bool)| {
        (!left || (wanted && s.side != Side::Right)) && (!right || (wanted && s.side != Side::Left))
    };
    fits(s.control, (m.left_control, m.right_control))
        && fits(s.option, (m.left_option, m.right_option))
        && fits(s.shift, (m.left_shift, m.right_shift))
        && fits(s.command, (m.left_command, m.right_command))
        && (!m.function || s.function)
}

/// Esc must cancel also while the dictation key is still pressed.
pub fn cancel_mods_match(cancel: &Shortcut, trigger: &Shortcut, m: Mods) -> bool {
    let ok = |wanted: bool, from_trigger: bool, family: (bool, bool)| {
        if wanted && !on_side(cancel.side, family) {
            return false;
        }
        // Every pressed key must be explained by the cancel shortcut itself or by the held dictation key.
        let explained = |side: Side| (wanted && cancel.side != side) || (from_trigger && trigger.side != side);
        (!family.0 || explained(Side::Right)) && (!family.1 || explained(Side::Left))
    };
    // An extra Fn does no harm: macOS itself adds it to the arrows and F-keys.
    (!cancel.function || m.function)
        && ok(cancel.control, trigger.control, (m.left_control, m.right_control))
        && ok(cancel.option, trigger.option, (m.left_option, m.right_option))
        && ok(cancel.shift, trigger.shift, (m.left_shift, m.right_shift))
        && ok(cancel.command, trigger.command, (m.left_command, m.right_command))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn option_matches_either_side_but_not_with_extra_modifier() {
        let s = Shortcut::option_only();
        assert!(s.modifiers_match(Mods::from_flags(0x8_0000 | 0x40)));
        assert!(s.modifiers_match(Mods::from_flags(0x8_0000 | 0x20)));
        assert!(!s.modifiers_match(Mods::from_flags(0x8_0000 | 0x20 | 0x2 | 0x2_0000)));
    }

    #[test]
    fn right_side_only() {
        let s = Shortcut { side: Side::Right, ..Shortcut::option_only() };
        assert!(s.modifiers_match(Mods::from_flags(0x40)));
        assert!(!s.modifiers_match(Mods::from_flags(0x20)));
    }

    #[test]
    fn matcher_follows_option_and_escape() {
        let (trigger, cancel) = (Shortcut::option_only(), Shortcut::escape());
        let option = Mods::from_flags(0x8_0000 | 0x20);
        let mut m = Matcher::default();
        assert_eq!(m.feed(RawEvent::Flags(option), &trigger, &cancel), Some(Input::TriggerDown));
        let esc = RawEvent::KeyDown { key: KEY_ESCAPE, mods: option, repeat: false };
        assert_eq!(m.feed(esc, &trigger, &cancel), Some(Input::Cancel));
        assert_eq!(m.feed(RawEvent::Flags(Mods::default()), &trigger, &cancel), Some(Input::TriggerUp));
    }

    #[test]
    fn leftover_of_another_chord_does_not_start() {
        let (trigger, cancel) = (Shortcut::option_only(), Shortcut::escape());
        let option = Mods::from_flags(0x8_0000 | 0x20);
        let shift_option = Mods::from_flags(0x8_0000 | 0x20 | 0x2_0000 | 0x2);
        let mut m = Matcher::default();
        m.feed(RawEvent::Flags(shift_option), &trigger, &cancel);
        assert_eq!(m.feed(RawEvent::Flags(option), &trigger, &cancel), None);
        m.feed(RawEvent::Flags(Mods::default()), &trigger, &cancel);
        assert_eq!(m.feed(RawEvent::Flags(option), &trigger, &cancel), Some(Input::TriggerDown));
    }

    const LEFT_OPTION: u64 = 0x8_0000 | 0x20;
    const RIGHT_OPTION: u64 = 0x8_0000 | 0x40;
    const BOTH_OPTIONS: u64 = 0x8_0000 | 0x20 | 0x40;
    const FN: u64 = 0x80_0000;

    fn flags(value: u64) -> RawEvent {
        RawEvent::Flags(Mods::from_flags(value))
    }

    #[test]
    fn releasing_the_required_side_ends_the_hold() {
        let trigger = Shortcut { side: Side::Right, ..Shortcut::option_only() };
        let cancel = Shortcut::escape();
        let mut m = Matcher::default();
        assert_eq!(m.feed(flags(RIGHT_OPTION), &trigger, &cancel), Some(Input::TriggerDown));
        assert_eq!(m.feed(flags(BOTH_OPTIONS), &trigger, &cancel), Some(Input::Other));
        assert_eq!(m.feed(flags(LEFT_OPTION), &trigger, &cancel), Some(Input::TriggerUp));
        assert!(!m.is_active());
    }

    #[test]
    fn a_wrong_side_key_taints_the_chord() {
        let trigger = Shortcut { side: Side::Right, ..Shortcut::option_only() };
        let cancel = Shortcut::escape();
        let mut m = Matcher::default();
        assert_eq!(m.feed(flags(LEFT_OPTION), &trigger, &cancel), Some(Input::Other));
        m.feed(flags(BOTH_OPTIONS), &trigger, &cancel);
        assert_ne!(m.feed(flags(RIGHT_OPTION), &trigger, &cancel), Some(Input::TriggerDown));
        assert!(!m.is_active());
        m.feed(flags(0), &trigger, &cancel);
        assert_eq!(m.feed(flags(RIGHT_OPTION), &trigger, &cancel), Some(Input::TriggerDown));
    }

    #[test]
    fn flags_without_a_side_do_not_release_the_right_key() {
        let trigger = Shortcut { side: Side::Right, ..Shortcut::option_only() };
        assert!(trigger.still_held(0x8_0000));
        assert!(trigger.still_held(RIGHT_OPTION));
        assert!(!trigger.still_held(LEFT_OPTION));
        assert!(!trigger.still_held(0));
    }

    #[test]
    fn cancel_needs_its_fn_and_its_side() {
        let trigger = Shortcut::option_only();
        let with_fn = Shortcut { function: true, ..Shortcut::escape() };
        assert!(!cancel_mods_match(&with_fn, &trigger, Mods::default()));
        assert!(cancel_mods_match(&with_fn, &trigger, Mods::from_flags(FN)));
        // Fn added by the system does not hinder an ordinary cancel.
        assert!(cancel_mods_match(&Shortcut::escape(), &trigger, Mods::from_flags(FN)));

        let plain = Shortcut::default();
        let right = Shortcut { option: true, side: Side::Right, ..Shortcut::escape() };
        assert!(cancel_mods_match(&right, &plain, Mods::from_flags(RIGHT_OPTION)));
        assert!(!cancel_mods_match(&right, &plain, Mods::from_flags(LEFT_OPTION)));
        assert!(!cancel_mods_match(&right, &plain, Mods::from_flags(BOTH_OPTIONS)));
        // The left one is held as the dictation key: it does not hinder the cancel.
        let held = Shortcut { side: Side::Left, ..Shortcut::option_only() };
        assert!(cancel_mods_match(&right, &held, Mods::from_flags(BOTH_OPTIONS)));
    }

    #[test]
    fn bare_letter_is_refused() {
        assert!(Shortcut { key: Some(0), ..Default::default() }.problem().is_some());
        assert!(Shortcut { key: Some(96), ..Default::default() }.problem().is_none());
    }
}
