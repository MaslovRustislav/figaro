//! The command language the model speaks: one command per line.
//! `move X,Y [SPEED]`, `moveX,Y`, `click [left|right|middle]`,
//! `scrollDY[,DX]`, `sleep[MS]`, `wait TIMESTAMP`, `confirm MS X,Y`, `release`, ...

use crate::{tr, trf};
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}

impl Button {
    pub fn parse(s: &str) -> Option<Button> {
        match s.to_ascii_lowercase().as_str() {
            "" | "left" => Some(Button::Left),
            "right" => Some(Button::Right),
            "middle" => Some(Button::Middle),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Button::Left => "left",
            Button::Right => "right",
            Button::Middle => "middle",
        }
    }
}

/// A coordinate in picture pixels: absolute, or relative when written with + or -.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Coord {
    Abs(f64),
    Rel(f64),
}

/// What `set` brings a control to.
#[derive(Clone, Debug, PartialEq)]
pub enum To {
    /// A slider's or a stepper's value, in its own units.
    Value(f64),
    /// A check box or a switch.
    On(bool),
    /// A folder in a tree, a section: its contents shown or not.
    Open(bool),
    /// A row of a list.
    Selected,
    /// What a text field says, in place of what it said; the item a pop-up list shows.
    Text(String),
}

impl fmt::Display for To {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            To::Value(v) => write!(f, "{}", v),
            To::On(on) => write!(f, "{}", if *on { "on" } else { "off" }),
            To::Open(open) => write!(f, "{}", if *open { "open" } else { "closed" }),
            To::Selected => write!(f, "selected"),
            To::Text(t) => write!(f, "to {}", t.replace('\n', "\\n")),
        }
    }
}

impl To {
    pub fn parse(s: &str) -> Result<To, String> {
        let s = s.trim();
        if let Some(t) = s.strip_prefix("to").filter(|t| t.is_empty() || t.starts_with(char::is_whitespace)) {
            return Ok(To::Text(t.trim().replace("\\n", "\n")));
        }
        Ok(match s.to_ascii_lowercase().as_str() {
            "on" => To::On(true),
            "off" => To::On(false),
            "open" => To::Open(true),
            "closed" => To::Open(false),
            "selected" => To::Selected,
            n => To::Value(n.parse::<f64>().ok().filter(|v| v.is_finite()).ok_or("Use set X,Y with a number, on, off, open, closed or selected, or set X,Y to TEXT for a field or a pop-up list.")?),
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Move { x: Coord, y: Coord, speed: Option<f64> },
    /// `at`: picture pixels to click at; without it, where the pointer is.
    Click { button: Button, count: u32, at: Option<(f64, f64)> },
    /// The control at a point brought to a state through Accessibility, without the pointer.
    Set { x: f64, y: f64, to: To },
    Down(Button),
    Up { button: Button, at: Option<(f64, f64)> },
    Text(String),
    Key(Vec<String>),
    Hold(Vec<String>),
    Release,
    Scroll { dy: i32, dx: i32 },
    Sleep(u64),
    Wait(f64),
    Angle(f64),
    Confirm { ms: u64, x: f64, y: f64 },
    ConfirmCancel,
    Inspect,
    /// An item of the front app's menu bar pressed by its names, top first:
    /// `menu File > New`. A single name is looked for in every menu.
    Menu(Vec<String>),
    Hotkey(String),
    Say(String),
    Done(String),
    Hangup,
}

impl fmt::Display for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let c = |c: &Coord| match c {
            Coord::Abs(v) => trim(*v).to_string(),
            Coord::Rel(v) if *v >= 0.0 => format!("+{}", trim(*v)),
            Coord::Rel(v) => trim(*v).to_string(),
        };
        match self {
            Command::Move { x, y, speed } => match speed {
                Some(s) => write!(f, "move {},{} {}", c(x), c(y), trim(*s)),
                None => write!(f, "move {},{}", c(x), c(y)),
            },
            Command::Click { button, count, at } => {
                write!(f, "click")?;
                if let Some((x, y)) = at {
                    write!(f, " {},{}", trim(*x), trim(*y))?;
                }
                if at.is_none() || *button != Button::Left {
                    write!(f, " {}", button.name())?;
                }
                if *count > 1 {
                    if at.is_some() && *button == Button::Left {
                        write!(f, " left")?;
                    }
                    write!(f, " {}", count)?;
                }
                Ok(())
            }
            Command::Set { x, y, to } => write!(f, "set {},{} {}", trim(*x), trim(*y), to),
            Command::Down(b) => write!(f, "down {}", b.name()),
            Command::Up { at: Some((x, y)), .. } => write!(f, "up {},{}", trim(*x), trim(*y)),
            Command::Up { button, .. } => write!(f, "up {}", button.name()),
            Command::Text(t) => write!(f, "text {}", t.replace('\n', "\\n")),
            Command::Key(k) => write!(f, "key {}", k.join("+")),
            Command::Hold(k) => write!(f, "hold {}", k.join("+")),
            Command::Release => write!(f, "release"),
            Command::Scroll { dy, dx } if *dx != 0 => write!(f, "scroll {},{}", dy, dx),
            Command::Scroll { dy, .. } => write!(f, "scroll {}", dy),
            Command::Sleep(ms) => write!(f, "sleep {}", ms),
            Command::Wait(t) => write!(f, "wait {}", t),
            Command::Angle(a) => write!(f, "angle {}", trim(*a)),
            Command::Confirm { ms, x, y } => write!(f, "confirm {} {},{}", ms, trim(*x), trim(*y)),
            Command::ConfirmCancel => write!(f, "confirm cancel"),
            Command::Inspect => write!(f, "inspect"),
            Command::Menu(path) => write!(f, "menu {}", path.join(" > ")),
            Command::Hotkey(h) => write!(f, "hotkey {}", h),
            Command::Say(t) => write!(f, "say {}", t),
            Command::Done(t) => write!(f, "done {}", t),
            Command::Hangup => write!(f, "hangup"),
        }
    }
}

fn trim(v: f64) -> String {
    if v.fract() == 0.0 {
        format!("{}", v as i64)
    } else {
        format!("{:.2}", v)
    }
}

/// Estimated: a bare `sleep` pauses for half a second.
pub const DEFAULT_SLEEP_MS: u64 = 500;

/// `File > New`, `File → New`, `«File» > «New…»`: the names of a menu path.
pub fn menu_path(s: &str) -> Result<Vec<String>, String> {
    let s = s.replace('→', ">").replace("->", ">");
    let path: Vec<String> = s.split('>').map(|p| p.trim().trim_matches(|c| matches!(c, '«' | '»' | '"' | '“' | '”')).trim().to_string()).collect();
    if path.iter().any(|p| p.is_empty()) {
        return Err("Use menu NAME > NAME, as the menu bar shows them: menu File > New.".into());
    }
    Ok(path)
}

/// Strip a leading word (case-insensitive). Supports both `move 1,2` and `move1,2`.
/// A trailing «(…)» after a pointer step: a note, not a part of the step.
fn without_note(line: &str) -> &str {
    let t = line.trim_end();
    match t.strip_suffix(')').and_then(|_| t.rfind(" (")) {
        Some(i) => t[..i].trim_end(),
        None => line,
    }
}

fn strip_word<'a>(line: &'a str, word: &str) -> Option<&'a str> {
    if line.len() < word.len() || !line.is_char_boundary(word.len()) {
        return None;
    }
    let (head, tail) = line.split_at(word.len());
    if !head.eq_ignore_ascii_case(word) {
        return None;
    }
    let next = tail.chars().next();
    match next {
        None => Some(""),
        Some(c) if c.is_whitespace() || c == ':' => Some(tail.trim_start_matches(':').trim()),
        Some(c) if c.is_ascii_digit() || c == '+' || c == '-' || c == '.' => Some(tail.trim()),
        _ => None,
    }
}

fn parse_coord(s: &str) -> Result<Coord, String> {
    let s = s.trim();
    let (rel, num) = if let Some(r) = s.strip_prefix('+') {
        (true, r)
    } else if s.starts_with('-') {
        (true, s)
    } else {
        (false, s)
    };
    let v: f64 = num.trim().parse().map_err(|_| trf!("not a number: {}", s))?;
    if !v.is_finite() {
        return Err(tr!("a coordinate must be a finite number").into());
    }
    Ok(if rel { Coord::Rel(v) } else { Coord::Abs(v) })
}

fn parse_point(s: &str) -> Result<(f64, f64), String> {
    let (a, b) = s.split_once(',').ok_or(tr!("expected X,Y"))?;
    let x: f64 = a.trim().parse().map_err(|_| tr!("X is not a number").to_string())?;
    let y: f64 = b.trim().parse().map_err(|_| tr!("Y is not a number").to_string())?;
    if !x.is_finite() || !y.is_finite() {
        return Err(tr!("coordinates must be finite").into());
    }
    Ok((x, y))
}

fn keys(s: &str) -> Result<Vec<String>, String> {
    let ks: Vec<String> = s
        .split(|c: char| c == '+' || c.is_whitespace())
        .filter(|k| !k.is_empty())
        .map(|k| k.to_ascii_lowercase())
        .collect();
    if ks.is_empty() {
        return Err(tr!("a key name is needed").into());
    }
    for k in &ks {
        if crate::keys::keycode(k).is_none() {
            return Err(trf!("unknown key “{}”; for plain text use text", k));
        }
    }
    Ok(ks)
}

/// An optional `X,Y` in absolute picture pixels at the start of a click.
fn click_point<'a, I: Iterator<Item = &'a str>>(p: &mut std::iter::Peekable<I>) -> Result<Option<(f64, f64)>, String> {
    let Some(tok) = p.peek() else { return Ok(None) };
    let Some((a, b)) = tok.split_once(',') else { return Ok(None) };
    let err = || "Use click X,Y with two absolute coordinates in picture pixels.".to_string();
    let x: f64 = a.trim().parse().map_err(|_| err())?;
    let y: f64 = b.trim().parse().map_err(|_| err())?;
    if !x.is_finite() || !y.is_finite() || x < 0.0 || y < 0.0 || a.starts_with('+') || b.starts_with('+') {
        return Err(err());
    }
    p.next();
    Ok(Some((x, y)))
}

pub fn parse_line(line: &str) -> Result<Command, String> {
    let lower = line.to_ascii_lowercase();
    if lower == "release" {
        return Ok(Command::Release);
    }
    if lower == "inspect" {
        return Ok(Command::Inspect);
    }
    if lower == "hangup" {
        return Ok(Command::Hangup);
    }
    if lower == "confirm cancel" || lower == "confirm.cancel" {
        return Ok(Command::ConfirmCancel);
    }
    if strip_word(line, "text").is_some() {
        // only the one space after the word goes: «text  (x)» types « (x)»
        let tail = &line["text".len()..];
        let tail = tail.strip_prefix(':').unwrap_or(tail);
        let rest = tail.strip_prefix(' ').unwrap_or(tail);
        if rest.trim().is_empty() {
            return Err(tr!("text needs some text").into());
        }
        return Ok(Command::Text(rest.replace("\\n", "\n")));
    }
    if let Some(rest) = strip_word(line, "menu") {
        return menu_path(rest).map(Command::Menu);
    }
    if let Some(rest) = strip_word(line, "say") {
        return Ok(Command::Say(rest.to_string()));
    }
    for w in ["done", "finish", "task.finish"] {
        if let Some(rest) = strip_word(line, w) {
            return Ok(Command::Done(rest.to_string()));
        }
    }
    // «click 100,128 (Slide 10 of 30)»: the planner's own note on what it aims at
    let line = if ["click", "doubleclick", "double_click", "tripleclick", "triple_click", "move"].iter().any(|w| strip_word(line, w).is_some()) { without_note(line) } else { line };
    if let Some(rest) = strip_word(line, "move") {
        let mut parts = rest.split_whitespace();
        let pt = parts.next().ok_or("Use move X,Y [SPEED].")?;
        let (a, b) = pt.split_once(',').ok_or("Use moveX,Y with two finite coordinates.")?;
        let speed = match parts.next() {
            None => None,
            Some(s) => {
                let v: f64 = s.trim_start_matches('@').parse().map_err(|_| tr!("SPEED must be a number").to_string())?;
                if !v.is_finite() || v < 1.0 {
                    return Err("Move speed must be finite and at least 1 desktop point per second.".into());
                }
                Some(v)
            }
        };
        if parts.next().is_some() {
            return Err("Use move X,Y [SPEED].".into());
        }
        return Ok(Command::Move { x: parse_coord(a)?, y: parse_coord(b)?, speed });
    }
    for (count, words) in [(2, ["doubleclick", "double_click"]), (3, ["tripleclick", "triple_click"])] {
        if let Some(rest) = strip_word(line, words[0]).or_else(|| strip_word(line, words[1])) {
            let mut p = rest.split_whitespace().peekable();
            let at = click_point(&mut p)?;
            let b = Button::parse(p.next().unwrap_or("")).ok_or("Choose left, right, or middle for a mouse button.")?;
            return Ok(Command::Click { button: b, count, at });
        }
    }
    if let Some(rest) = strip_word(line, "click") {
        let mut p = rest.split_whitespace().peekable();
        let at = click_point(&mut p)?;
        let b = Button::parse(p.next().unwrap_or("")).ok_or("Choose left, right, or middle for a mouse button.")?;
        let count = match p.next() {
            Some(n) => n.parse::<u32>().map_err(|_| tr!("the number of clicks must be whole").to_string())?.clamp(1, 3),
            None => 1,
        };
        if p.next().is_some() {
            return Err("Use click [X,Y] [left|right|middle] [COUNT].".into());
        }
        return Ok(Command::Click { button: b, count, at });
    }
    if let Some(rest) = strip_word(line, "set") {
        let (at, to) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        let (x, y) = click_point(&mut at.split_whitespace().peekable())?.ok_or("Use set X,Y VALUE.")?;
        return Ok(Command::Set { x, y, to: To::parse(to)? });
    }
    if let Some(rest) = strip_word(line, "down") {
        let b = Button::parse(rest).ok_or("Choose left, right, or middle for a mouse button.")?;
        return Ok(Command::Down(b));
    }
    if let Some(rest) = strip_word(line, "up") {
        if rest.contains(',') {
            return Ok(Command::Up { button: Button::Left, at: Some(parse_point(rest)?) });
        }
        let b = Button::parse(rest).ok_or("Use up or up X,Y.")?;
        return Ok(Command::Up { button: b, at: None });
    }
    if let Some(rest) = strip_word(line, "scroll") {
        let err = "Use scrollDY or scrollDY,DX with integer pixels.";
        let (a, b) = match rest.split_once(',') {
            Some((a, b)) => (a, Some(b)),
            None => (rest, None),
        };
        let dy: i32 = a.trim().parse().map_err(|_| err.to_string())?;
        let dx: i32 = match b {
            Some(b) => b.trim().parse().map_err(|_| err.to_string())?,
            None => 0,
        };
        return Ok(Command::Scroll { dy, dx });
    }
    if let Some(rest) = strip_word(line, "sleep") {
        if rest.is_empty() {
            return Ok(Command::Sleep(DEFAULT_SLEEP_MS));
        }
        let ms: f64 = rest.trim_end_matches("ms").trim().parse().map_err(|_| "Use sleep or sleepMILLISECONDS.".to_string())?;
        if !ms.is_finite() || ms < 0.0 {
            return Err("Duration must be a finite, non-negative number of milliseconds.".into());
        }
        return Ok(Command::Sleep(ms.min(60_000.0) as u64));
    }
    if let Some(rest) = strip_word(line, "wait") {
        let t: f64 = rest.parse().map_err(|_| "Use wait TIMESTAMP with one finite, nonnegative monotonic reference timestamp in seconds.".to_string())?;
        if !t.is_finite() || t < 0.0 {
            return Err("Use wait TIMESTAMP with one finite, nonnegative monotonic reference timestamp in seconds.".into());
        }
        if t > 1.0e9 {
            return Err("The wait timestamp is too large.".into());
        }
        return Ok(Command::Wait(t));
    }
    if let Some(rest) = strip_word(line, "angle") {
        let a: f64 = rest.parse().map_err(|_| tr!("the angle must be a number").to_string())?;
        if !(-360.0..=360.0).contains(&a) {
            return Err("Mouse angle must be between -360 and 360 degrees.".into());
        }
        return Ok(Command::Angle(a));
    }
    if let Some(rest) = strip_word(line, "confirm") {
        let mut p = rest.split_whitespace();
        let ms: u64 = p
            .next()
            .and_then(|s| s.parse().ok())
            .filter(|v| *v > 0)
            .ok_or("Use confirm MILLISECONDS X,Y with a positive duration.")?;
        let (x, y) = parse_point(p.next().ok_or("Use confirm MILLISECONDS X,Y with absolute picture coordinates.")?)?;
        return Ok(Command::Confirm { ms, x, y });
    }
    if let Some(rest) = strip_word(line, "hotkey") {
        let name = rest.to_ascii_lowercase();
        if crate::keys::symbolic_hotkey(&name).is_none() {
            return Err("Unsupported hotkey.".into());
        }
        return Ok(Command::Hotkey(name));
    }
    if let Some(rest) = strip_word(line, "hold") {
        return Ok(Command::Hold(keys(rest)?));
    }
    for w in ["key", "press", "tap"] {
        if let Some(rest) = strip_word(line, w) {
            return Ok(Command::Key(keys(rest)?));
        }
    }
    // A bare key name or combo taps it, e.g. `return` or `cmd+c`.
    if !line.contains(' ') || line.contains('+') {
        if let Ok(k) = keys(line) {
            return Ok(Command::Key(k));
        }
    }
    let verb = line.split_whitespace().next().unwrap_or(line);
    Err(format!("Unsupported command «{}»", verb))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_after_a_click_is_left_out() {
        assert_eq!(parse_line("click 100,128 (Slide 10 of 30)").unwrap(), Command::Click { button: Button::Left, count: 1, at: Some((100.0, 128.0)) });
        assert_eq!(parse_line("move 5,6 (under the menu)").unwrap(), Command::Move { x: Coord::Abs(5.0), y: Coord::Abs(6.0), speed: None });
        assert_eq!(parse_line("text (brackets)").unwrap(), Command::Text("(brackets)".into()));
    }

    #[test]
    fn parses_moves() {
        assert_eq!(
            parse_line("move 400,300").unwrap(),
            Command::Move { x: Coord::Abs(400.0), y: Coord::Abs(300.0), speed: None }
        );
        assert_eq!(
            parse_line("move400,300 5200").unwrap(),
            Command::Move { x: Coord::Abs(400.0), y: Coord::Abs(300.0), speed: Some(5200.0) }
        );
        assert_eq!(
            parse_line("move +10,-20").unwrap(),
            Command::Move { x: Coord::Rel(10.0), y: Coord::Rel(-20.0), speed: None }
        );
        assert!(parse_line("move 1,2 0.5").is_err());
    }

    #[test]
    fn parses_misc() {
        assert_eq!(parse_line("scroll-300").unwrap(), Command::Scroll { dy: -300, dx: 0 });
        assert_eq!(parse_line("scroll 120,40").unwrap(), Command::Scroll { dy: 120, dx: 40 });
        assert_eq!(parse_line("sleep").unwrap(), Command::Sleep(DEFAULT_SLEEP_MS));
        assert_eq!(parse_line("sleep250").unwrap(), Command::Sleep(250));
        assert_eq!(parse_line("click right").unwrap(), Command::Click { button: Button::Right, count: 1, at: None });
        assert_eq!(parse_line("click 512,388").unwrap(), Command::Click { button: Button::Left, count: 1, at: Some((512.0, 388.0)) });
        assert_eq!(parse_line("click 10,20 right 2").unwrap(), Command::Click { button: Button::Right, count: 2, at: Some((10.0, 20.0)) });
        assert_eq!(parse_line("doubleclick 5,6").unwrap(), Command::Click { button: Button::Left, count: 2, at: Some((5.0, 6.0)) });
        assert_eq!(parse_line("tripleclick 5,6").unwrap(), Command::Click { button: Button::Left, count: 3, at: Some((5.0, 6.0)) });
        // the spaces the text begins with are typed: only the one after the word goes
        assert_eq!(parse_line("text  (x)").unwrap(), Command::Text(" (x)".into()));
        assert_eq!(parse_line("text: a b").unwrap(), Command::Text("a b".into()));
        assert!(parse_line("text   ").is_err());
        assert!(parse_line("click +5,6").is_err());
        assert!(parse_line("click 5,x").is_err());
        assert_eq!(parse_line("set 10,20 40").unwrap(), Command::Set { x: 10.0, y: 20.0, to: To::Value(40.0) });
        for l in ["set 10,20 0.125", "set 10,20 off", "set 10,20 open", "set 10,20 selected"] {
            assert_eq!(parse_line(l).unwrap().to_string(), l);
        }
        assert_eq!(parse_line("set 10,20 to Anna  Petrova, 5").unwrap(), Command::Set { x: 10.0, y: 20.0, to: To::Text("Anna  Petrova, 5".into()) });
        assert_eq!(parse_line("set 10,20 to").unwrap(), Command::Set { x: 10.0, y: 20.0, to: To::Text(String::new()) });
        assert_eq!(parse_line("set 10,20 to a\\nb").unwrap().to_string(), "set 10,20 to a\\nb");
        for l in ["set 40", "set 10,20", "set 10,20 total", "set 10,20 loud", "set 10,20 nan", "set 10,20 40 50"] {
            assert!(parse_line(l).is_err(), "{}", l);
        }
        for l in ["click 512,388", "click 10,20 right 2", "click 5,6 left 2", "click right", "click left 3"] {
            assert_eq!(parse_line(l).unwrap().to_string(), l);
        }
        assert_eq!(parse_line("cmd+c").unwrap(), Command::Key(vec!["cmd".into(), "c".into()]));
        assert_eq!(parse_line("return").unwrap(), Command::Key(vec!["return".into()]));
        assert_eq!(parse_line("text Hello, world").unwrap(), Command::Text("Hello, world".into()));
        assert!(parse_line("angle 400").is_err());
        assert_eq!(parse_line("menu File > New Slide").unwrap(), Command::Menu(vec!["File".into(), "New Slide".into()]));
        assert_eq!(parse_line("menu «File» → «New Presentation…»").unwrap(), Command::Menu(vec!["File".into(), "New Presentation…".into()]));
        assert_eq!(parse_line("menu Undo").unwrap().to_string(), "menu Undo");
        assert!(parse_line("menu").is_err() && parse_line("menu File >").is_err());
        assert!(parse_line("fly away").is_err());
    }

    #[test]
    fn errors_are_told_in_the_language() {
        assert_eq!(parse_line("move 1,one").unwrap_err(), "not a number: one");
        lang::with(true, || assert_eq!(parse_line("move 1,one").unwrap_err(), "не число: one"));
    }
}
