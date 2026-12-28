//! The key held to speak, or several together: whatever the person pressed when asked for it.
//! Codes are those of `keys::keycode` on both systems.
use crate::{keys, tr, trf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Either,
    Left,
    Right,
}

/// Modifiers, an ordinary key, or both. The side is told apart only for one modifier alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HoldKey {
    pub control: bool,
    pub option: bool,
    pub shift: bool,
    pub command: bool,
    pub function: bool,
    pub side: Side,
    pub key: Option<u16>,
}

/// The left and the right key of Ctrl, Alt, Shift and Command (the Windows key on a PC).
const CONTROL: (u16, u16) = (59, 62);
const OPTION: (u16, u16) = (58, 61);
const SHIFT: (u16, u16) = (56, 60);
const COMMAND: (u16, u16) = (55, 54);
const FN: u16 = 63;
const CAPS: u16 = 57;
const SPACE: u16 = 49;
const TAB: u16 = 48;
const RETURN: u16 = 36;

/// The names of the ordinary keys, as `keys::keycode` knows them.
const NAMED: &str = "a b c d e f g h i j k l m n o p q r s t u v w x y z 0 1 2 3 4 5 6 7 8 9 - = [ ] \\ ; ' , . / ` f1 f2 f3 f4 f5 f6 f7 f8 f9 f10 f11 f12 f13 f14 f15 f16 f17 f18 f19 f20 space tab return backspace home end pageup pagedown del help left right up down";

const NONE: HoldKey = HoldKey { control: false, option: false, shift: false, command: false, function: false, side: Side::Either, key: None };

impl HoldKey {
    pub const RIGHT_ALT: HoldKey = HoldKey { option: true, side: Side::Right, ..NONE };
    #[cfg(target_os = "macos")]
    pub const LEFT_ALT: HoldKey = HoldKey { option: true, side: Side::Left, ..NONE };
    #[cfg(target_os = "macos")]
    pub const FN: HoldKey = HoldKey { function: true, ..NONE };

    /// What was pressed together, or why it cannot be held to speak.
    pub fn pressed(codes: &[u16], windows: bool) -> Result<HoldKey, &'static str> {
        let mut codes = codes.to_vec();
        if windows && codes.contains(&OPTION.1) {
            // many layouts press the left Ctrl along with the right Alt (AltGr)
            codes.retain(|c| *c != CONTROL.0);
        }
        let has = |c: u16| codes.contains(&c);
        let any = |(l, r): (u16, u16)| has(l) || has(r);
        let plain: Vec<u16> = codes.iter().copied().filter(|c| !keys::is_modifier(*c)).collect();
        if has(CAPS) {
            return Err(tr!("Caps Lock switches the letters: take another key"));
        }
        if plain.len() > 1 {
            return Err(tr!("These are too many keys: take fewer"));
        }
        let mut k = HoldKey { control: any(CONTROL), option: any(OPTION), shift: any(SHIFT), command: any(COMMAND), function: has(FN), side: Side::Either, key: plain.first().copied() };
        if k.key.is_none() && codes.len() == 1 && !k.function {
            k.side = if [CONTROL.0, OPTION.0, SHIFT.0, COMMAND.0].contains(&codes[0]) { Side::Left } else { Side::Right };
        }
        match k.problem(windows) {
            Some(why) => Err(why),
            None => Ok(k),
        }
    }

    fn problem(self, windows: bool) -> Option<&'static str> {
        if windows && self.command {
            return Some(tr!("Windows keeps the Win key for itself: take another one"));
        }
        let key = self.key?;
        let function = (1..=20).any(|n| keys::keycode(&format!("f{n}")) == Some(key));
        let line = key == SPACE && self.option && !self.command && self.control != self.shift;
        if key == keys::ESCAPE {
            Some(tr!("Esc stops Figaro: take another key"))
        } else if line && (windows || self.shift) {
            Some(tr!("These keys open the line to type in: take others"))
        } else if !function && !self.control && !self.option && !self.command {
            Some(if windows { tr!("This key types as usual: add Ctrl or Alt to it") } else { tr!("This key types as usual: add ⌃ or ⌥ to it") })
        } else if (self.modifiers() == 1 && !function && if windows { self.control } else { self.command })
            || (windows && self.modifiers() == 1 && self.option && [SPACE, TAB, RETURN, 118].contains(&key))
        {
            Some(tr!("Programs use these keys themselves: take others"))
        } else {
            None
        }
    }

    fn modifiers(self) -> usize {
        [self.control, self.option, self.shift, self.command, self.function].into_iter().filter(|m| *m).count()
    }

    fn families(self) -> impl Iterator<Item = (u16, u16)> {
        [(self.control, CONTROL), (self.option, OPTION), (self.shift, SHIFT), (self.command, COMMAND), (self.function, (FN, FN))].into_iter().filter(|(on, _)| *on).map(|(_, keys)| keys)
    }

    /// The keys to show: of a combination the left ones.
    pub fn codes(self) -> Vec<u16> {
        let alone = self.modifiers() == 1 && self.key.is_none();
        let mut all: Vec<u16> = self
            .families()
            .flat_map(|(l, r)| match self.side {
                Side::Either if alone => vec![l, r],
                Side::Right => vec![r],
                _ => vec![l],
            })
            .collect();
        all.extend(self.key);
        all
    }

    /// Every key that may be a part of it.
    #[cfg(target_os = "windows")]
    pub fn every_code(self) -> Vec<u16> {
        self.families().flat_map(|(l, r)| if self.side == Side::Either { vec![l, r] } else { self.codes() }).chain(self.key).collect()
    }

    /// Held at this moment, in whatever program.
    pub fn down(self) -> bool {
        let down = crate::desktop::key_down_now;
        let held = self.families().all(|(l, r)| match self.side {
            Side::Either => down(l) || down(r),
            Side::Left => down(l),
            Side::Right => down(r),
        });
        // a key kept from the other programs is not down for Windows itself
        #[cfg(target_os = "windows")]
        let kept = crate::desktop::talk_key::down();
        #[cfg(not(target_os = "windows"))]
        let kept = false;
        held && self.key.is_none_or(|k| kept || down(k))
    }

    /// In a sentence: "hold …".
    pub fn name(self) -> String {
        self.name_on(cfg!(target_os = "windows"))
    }

    pub fn name_on(self, windows: bool) -> String {
        if self.key.is_none() && self.modifiers() == 1 {
            let word = match (windows, self.side) {
                (true, Side::Right) if self.option => tr!("right Alt"),
                (true, Side::Right) if self.control => tr!("right Ctrl"),
                (true, Side::Right) if self.shift => tr!("right Shift"),
                (true, Side::Left) if self.option => tr!("left Alt"),
                (true, Side::Left) if self.control => tr!("left Ctrl"),
                (true, Side::Left) if self.shift => tr!("left Shift"),
                (false, Side::Left) if self.option => tr!("left ⌥ Option"),
                (false, Side::Right) if self.option => tr!("right ⌥ Option"),
                (false, Side::Either) if self.option => "⌥ Option",
                (false, Side::Right) if self.command => tr!("right ⌘ Command"),
                (false, _) if self.function => "fn",
                _ => "",
            };
            if !word.is_empty() {
                return word.into();
            }
        }
        let signs = if windows { ["Ctrl", "Alt", "Shift", "Win", "Fn"] } else { ["⌃", "⌥", "⇧", "⌘", "fn"] };
        let on = [self.control, self.option, self.shift, self.command, self.function];
        let mut parts: Vec<String> = signs.into_iter().zip(on).filter(|(_, on)| *on).map(|(s, _)| s.to_string()).collect();
        parts.extend(self.key.map(word));
        let all = parts.join(if windows { "+" } else { "\u{a0}" });
        match self.side {
            Side::Either => all,
            Side::Left => trf!("left {text}", text = all),
            Side::Right => trf!("right {text}", text = all),
        }
    }

    /// By itself, as on a button.
    pub fn title(self) -> String {
        let name = self.name();
        let mut c = name.chars();
        // “fn” is written small on the key
        if self.function {
            return name;
        }
        c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
    }

    /// The name in the settings of Windows and in `FIGARO_EAR_KEY`: `right_alt`, `ctrl+alt+f8`.
    #[cfg(any(target_os = "windows", test))]
    pub fn id(self) -> String {
        let right = if self.side == Side::Right { "right_" } else { "" };
        let mut parts: Vec<String> = [(self.control, "ctrl"), (self.option, "alt"), (self.shift, "shift")].into_iter().filter(|(on, _)| *on).map(|(_, n)| format!("{right}{n}")).collect();
        parts.extend(self.key.and_then(named).map(String::from));
        parts.join("+")
    }

    #[cfg(any(target_os = "windows", test))]
    pub fn of(id: &str) -> Option<HoldKey> {
        let id = id.trim().to_lowercase();
        let codes = id.split('+').map(|n| keys::keycode(n.trim().trim_start_matches("left_"))).collect::<Option<Vec<u16>>>()?;
        HoldKey::pressed(&codes, true).ok().filter(|k| !k.function)
    }
}

/// The name of an ordinary key in `NAMED`.
fn named(code: u16) -> Option<&'static str> {
    NAMED.split(' ').find(|n| keys::keycode(n) == Some(code))
}

/// The key as it is written on the keyboard.
fn word(code: u16) -> String {
    match named(code) {
        Some("space") => tr!("Space").into(),
        Some("return") => "Enter".into(),
        Some("left") => "←".into(),
        Some("right") => "→".into(),
        Some("up") => "↑".into(),
        Some("down") => "↓".into(),
        Some("pageup") => "Page Up".into(),
        Some("pagedown") => "Page Down".into(),
        // the key of the Mac's Help is Insert on a PC
        Some("help") => "Insert".into(),
        Some(n) => {
            let mut c = n.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
        }
        None => "?".into(),
    }
}

/// The keys as they are pressed now, in words.
pub fn words(codes: &[u16], windows: bool) -> String {
    let has = |(l, r): (u16, u16)| codes.contains(&l) || codes.contains(&r);
    let k = HoldKey { control: has(CONTROL), option: has(OPTION), shift: has(SHIFT), command: has(COMMAND), function: codes.contains(&FN), ..NONE };
    let one = codes.len() == 1 && k.modifiers() == 1 && !k.function;
    let side = match codes {
        [c] if one => if [CONTROL.0, OPTION.0, SHIFT.0, COMMAND.0].contains(c) { Side::Left } else { Side::Right },
        _ => Side::Either,
    };
    let signs = HoldKey { side, ..k }.name_on(windows);
    let plain = codes.iter().filter(|c| !keys::is_modifier(**c) || **c == CAPS).map(|c| if *c == CAPS { "Caps Lock".into() } else { word(*c) });
    std::iter::once(signs).filter(|s| !s.is_empty()).chain(plain).collect::<Vec<_>>().join(if windows { "+" } else { "\u{a0}" })
}

/// Waits for the person to press what they want to hold: takes all that was down together
/// once everything is let go.
#[derive(Default)]
pub struct Capture {
    /// All that has been down since the first key.
    all: Vec<u16>,
    now: Vec<u16>,
}

impl Capture {
    /// `down`: the keys held at this moment. What was pressed, once it is let go.
    pub fn feed(&mut self, down: Vec<u16>) -> Option<Vec<u16>> {
        for c in &down {
            if !self.all.contains(c) {
                self.all.push(*c);
            }
        }
        self.now = down;
        if !self.now.is_empty() {
            return None;
        }
        // these alone walk about the window, and Esc is not for this
        Some(std::mem::take(&mut self.all)).filter(|all| !matches!(all[..], [] | [TAB] | [RETURN] | [SPACE] | [keys::ESCAPE]))
    }

    /// Looks at the keyboard now; nothing is taken while another window is in front.
    pub fn look(&mut self, focused: bool) -> Option<Vec<u16>> {
        if !focused {
            *self = Capture::default();
            return None;
        }
        // the code of the Mac's left Command is the left Ctrl once more on Windows
        let twice = |c: u16| cfg!(target_os = "windows") && c == COMMAND.0;
        let known = |c: u16| keys::is_modifier(c) || c == keys::ESCAPE || named(c).is_some();
        let mut down: Vec<u16> = (0..=126).filter(|c| known(*c) && !twice(*c) && crate::desktop::key_down_now(*c)).collect();
        if cfg!(target_os = "windows") && (down.contains(&OPTION.1) || self.all.contains(&OPTION.1)) {
            // many layouts press the left Ctrl along with the right Alt (AltGr)
            down.retain(|c| *c != CONTROL.0);
            self.all.retain(|c| *c != CONTROL.0);
        }
        self.feed(down)
    }

    /// Pressed so far.
    pub fn seen(&self) -> &[u16] {
        &self.all
    }

    pub fn down(&self) -> &[u16] {
        &self.now
    }

    /// As it is with these keys down, for a picture.
    pub fn demo(codes: &[u16]) -> Capture {
        Capture { all: codes.to_vec(), now: codes.to_vec() }
    }
}

#[cfg(target_os = "macos")]
impl From<dictation::shortcut::Shortcut> for HoldKey {
    fn from(s: dictation::shortcut::Shortcut) -> HoldKey {
        use dictation::shortcut::Side as Theirs;
        let side = match s.side {
            Theirs::Either => Side::Either,
            Theirs::Left => Side::Left,
            Theirs::Right => Side::Right,
        };
        HoldKey { control: s.control, option: s.option, shift: s.shift, command: s.command, function: s.function, side, key: s.key }
    }
}

#[cfg(target_os = "macos")]
impl From<HoldKey> for dictation::shortcut::Shortcut {
    fn from(k: HoldKey) -> dictation::shortcut::Shortcut {
        use dictation::shortcut::Side as Theirs;
        let side = match k.side {
            Side::Either => Theirs::Either,
            Side::Left => Theirs::Left,
            Side::Right => Theirs::Right,
        };
        dictation::shortcut::Shortcut { control: k.control, option: k.option, shift: k.shift, command: k.command, function: k.function, key: k.key, side }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn codes(names: &str) -> Vec<u16> {
        names.split(' ').map(|n| keys::keycode(n).unwrap()).collect()
    }

    #[test]
    fn whatever_was_pressed_is_named_and_kept() {
        lang::with(false, || {
            for (keys, name, id) in [
                ("right_alt", "right Alt", "right_alt"),
                ("ctrl right_alt", "right Alt", "right_alt"), // AltGr
                ("ctrl", "left Ctrl", "ctrl"),
                ("shift ctrl", "Ctrl+Shift", "ctrl+shift"),
                ("f9", "F9", "f9"),
                ("right_ctrl alt k", "Ctrl+Alt+K", "ctrl+alt+k"),
                ("ctrl shift space", "Ctrl+Shift+Space", "ctrl+shift+space"),
            ] {
                let k = HoldKey::pressed(&codes(keys), true).unwrap();
                assert_eq!((k.name_on(true).as_str(), k.id().as_str()), (name, id), "{keys}");
                assert_eq!(HoldKey::of(id), Some(k), "{id}");
            }
            assert_eq!(HoldKey::pressed(&codes("control option"), false).unwrap().name_on(false), "⌃\u{a0}⌥");
        });
        assert_eq!(HoldKey::of("Left_Ctrl"), HoldKey::of("ctrl"));
        for no in ["", "fn", "nothing", "a", "win"] {
            assert_eq!(HoldKey::of(no), None, "{no}");
        }
    }

    #[test]
    fn keys_that_do_something_else_are_refused() {
        for (keys, windows) in [("a", true), ("shift a", true), ("ctrl c", true), ("ctrl alt space", true), ("alt f4", true), ("alt tab", true), ("win", true), ("escape", true), ("capslock", true), ("ctrl alt a b", true), ("option shift space", false), ("cmd c", false), ("a", false)] {
            assert!(HoldKey::pressed(&codes(keys), windows).is_err(), "{keys}");
        }
    }

    #[test]
    fn a_combination_is_taken_once_it_is_let_go() {
        let mut c = Capture::default();
        assert_eq!(c.feed(vec![]), None);
        assert_eq!(c.feed(vec![59]), None);
        assert_eq!(c.feed(vec![56, 59]), None);
        // one finger comes up first
        assert_eq!(c.feed(vec![56]), None);
        assert_eq!((c.seen(), c.down()), (&[59, 56][..], &[56][..]));
        assert_eq!(c.feed(vec![]), Some(vec![59, 56]));
        assert_eq!(c.feed(vec![]), None);
        // Tab only goes from button to button
        assert_eq!(c.feed(vec![TAB]), None);
        assert_eq!(c.feed(vec![]), None);
    }

    #[test]
    fn every_key_of_the_list_has_a_code() {
        assert!(NAMED.split(' ').all(|n| keys::keycode(n).is_some()));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_key_to_hold_survives_the_settings_file() {
        use dictation::shortcut::Shortcut;
        let own = HoldKey::pressed(&codes("ctrl option k"), false).unwrap();
        for k in [HoldKey::LEFT_ALT, HoldKey::RIGHT_ALT, HoldKey::FN, own] {
            let s = Shortcut::from(k);
            assert_eq!(HoldKey::from(s.clone()), k);
            assert!(s.problem().is_none());
        }
    }
}
