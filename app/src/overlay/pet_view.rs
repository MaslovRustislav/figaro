//! How the face at hand looks on Windows: a plate with its face, with words or a line to type
//! in, on a see-through window that is always as large as the unfolded line. Nothing here
//! asks the system anything; `pet_win` decides where the window is and what it shows.

use super::figure::{self, Figure, PAD};
use super::hand::{self, Form, BARS, CROSS, INSET, KNOB, MARGIN, ROUND, SIZE, SMALL, TALL, WIDE};
use crate::logo;
use crate::tr;
use cpui::{Bitmap, Color, FontWeight, IconName, Key, Rect, Response, Style, Theme, Ui};

/// The window: the plate at its largest, and the margin round it.
pub const WINDOW: (f64, f64) = (WIDE + 2.0 * MARGIN, TALL + SIZE - 18.0 + 2.0 * MARGIN);
const FONT: f64 = 15.0;

/// What is on the window now.
pub struct Show<'a> {
    pub form: Form,
    /// The corner of the window with the face: the right one, the lower one.
    pub far: (bool, bool),
    /// The face, made ready by `portrait`.
    pub face: &'a Bitmap,
    /// It hears and has a button to end that.
    pub hears: bool,
    pub level: f64,
    /// Seconds, for the bars.
    pub t: f64,
    pub words: &'a str,
    /// 0: out of sight.
    pub alpha: f64,
    /// The line has just been unfolded: it takes the keyboard.
    pub fresh: bool,
}

/// What was pressed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Press {
    Send,
    Fold,
    Talk,
    Hush,
    /// The mouse went down on the face or the plate.
    Grab,
    /// Pressed and let go there.
    Tap,
}

/// The colours: dark on any wallpaper, as the face is always the same. The plate is solid:
/// Windows does not blur what is behind such a window, and bare text would show through.
pub fn theme() -> Theme {
    let white = Color::hex(0xffffff);
    Theme { foreground: white, muted_foreground: white.alpha(0.5), selection: orange().alpha(0.6), ..Theme::dark().with_accent(orange()) }
}

fn rgb([r, g, b]: [f32; 3]) -> Color {
    Color::hex((r as u32) << 16 | (g as u32) << 8 | b as u32)
}

fn orange() -> Color {
    rgb(logo::ORANGE)
}

/// The picture of the face for a screen with `scale` pixels a point.
pub fn portrait(f: &Figure, scale: f64) -> Bitmap {
    let (w, h, mut px) = figure::render(f, scale as f32);
    super::draw::unpremultiply(&mut px);
    Bitmap::from_rgba(w as u32, h as u32, px).expect("a square RGBA picture")
}

fn at(x: f64, y: f64, w: f64, h: f64) -> Style {
    Style::row().absolute().left(x as f32).top(y as f32).w(w as f32).h(h as f32)
}

fn touched(r: &Response) -> Option<Press> {
    match (r.pressed(), r.clicked()) {
        (true, _) => Some(Press::Grab),
        (_, true) => Some(Press::Tap),
        _ => None,
    }
}

/// A round button; true when it was pressed and let go.
fn knob(ui: &mut Ui<'_>, (x, y, side): (f64, f64, f64), icon: (IconName, f32), (behind, front): (Color, Color), alpha: f64, says: &str) -> bool {
    let mut clicked = false;
    ui.container(at(x, y, side, side).opacity(alpha as f32)).children(|ui| {
        let side = side as f32;
        let r = ui.canvas(side, side).focusable().aria_role(cpui::accesskit::Role::Button).aria_label(says).rounded(side / 2.0).paint(|p| {
            let lit = if p.response().hovered() { behind.mix(Color::hex(0xffffff), 0.14) } else { behind };
            p.rounded(Rect::new(0.0, 0.0, side, side), side / 2.0, lit);
            let gap = (side - icon.1) / 2.0;
            let inner = Rect::new(gap, gap, icon.1, icon.1);
            if icon.0 == IconName::Stop {
                p.rounded(inner, 2.0, front); // the library's is an outline
            } else {
                p.icon(icon.0, inner, front);
            }
        });
        clicked = r.clicked();
        ui.tooltip(&r, says);
    });
    clicked
}

/// Draws it and says what was pressed and how tall the text of the line is.
pub fn view(ui: &mut Ui<'_>, s: &Show, draft: &mut String) -> (Option<Press>, f64) {
    let mut press = None;
    let mut tall = 18.0;
    if s.alpha < 0.01 {
        return (None, tall);
    }
    let Form { w, h, line, pill } = s.form;
    let (x, y) = (if s.far.0 { WINDOW.0 - MARGIN - w } else { MARGIN }, if s.far.1 { WINDOW.1 - MARGIN - h } else { MARGIN });
    let white = Color::hex(0xffffff);
    // before the field, which would take them; Shift with Return begins a new line
    if line > 0.5 {
        if !ui.input().shift && ui.take_key(Key::Enter) {
            press = Some(Press::Send);
        }
        if ui.take_key(Key::Escape) {
            press = Some(Press::Fold);
        }
    }
    ui.stack().fill().opacity(s.alpha as f32).children(|ui| {
        // the plate: everything on it but the line and the buttons is for clicking and dragging
        let round = SIZE / 2.0 + (ROUND - SIZE / 2.0) * line;
        let plate = at(x, y, w, h).rounded(round as f32).bg(Color::hex(0x1b1b1e)).border(1, white.alpha(0.14));
        let (_, body) = ui.container(plate).children_with_response(|_| {});
        press = press.or(touched(&body));

        // the picture has room for the waves round the face
        let out = INSET - PAD * SMALL / SIZE;
        let whole = SMALL * figure::SIDE / SIZE;
        ui.container(at(x + out, y + out, whole, whole)).children(|ui| {
            ui.image(s.face).size(whole as f32, whole as f32);
        });
        ui.container(at(x + INSET, y + INSET, SMALL, SMALL)).children(|ui| {
            let held = ui.canvas(SMALL as f32, SMALL as f32).aria_label("Figaro").rounded(SMALL as f32 / 2.0).paint(|_| {});
            press = press.or(touched(&held));
        });

        let left = x + INSET + SMALL + 12.0;
        let right = x + w - 10.0;
        let knobs = y + h - (SIZE + KNOB) / 2.0;
        // with the line the stop button takes the microphone's place
        let second = right - KNOB - (KNOB + 8.0) * line;
        let bars = second - 12.0 - BARS.0;
        let end = if s.hears { bars } else { second } - 12.0;

        if line > 0.5 {
            let room = (end - left).max(1.0);
            let column = at(left, y, room, h).items_center().opacity(((line - 0.5) * 2.0) as f32);
            ui.container(column).text_size(FONT as f32).children(|ui| {
                let field = ui.textarea(draft).multiline(1).max_rows(8).unframed().w_fill().placeholder(tr!("Talk or type")).aria_label(tr!("What to do")).response();
                if s.fresh {
                    ui.focus(&field);
                }
                tall = (field.rect().h as f64).clamp(18.0, TALL);
            });
        }
        if pill > 0.02 && line < 0.5 {
            let room = if s.hears { end } else { right } - left;
            ui.container(at(left, y, room.max(1.0), h).items_center().opacity(pill as f32)).children(|ui| {
                ui.text(s.words).font_weight(FontWeight::MEDIUM).truncate();
            });
        }
        if s.hears {
            ui.container(at(bars, knobs + (KNOB - BARS.1) / 2.0, BARS.0, BARS.1)).children(|ui| {
                ui.canvas(BARS.0 as f32, BARS.1 as f32).pointer_events_none().paint(|p| {
                    for k in 0..4 {
                        let high = hand::bar(k, s.level, s.t);
                        p.rounded(Rect::new(k as f32 * 7.0, ((BARS.1 - high) / 2.0) as f32, 4.0, high as f32), 2.0, white);
                    }
                });
            });
            if knob(ui, (second, knobs, KNOB), (IconName::Stop, 11.0), (white, Color::hex(0x000000)), line.max(pill), tr!("That is all, carry it out")) {
                press = Some(Press::Hush);
            }
        }
        if !s.hears && line.max(1.0 - pill) > 0.02 && knob(ui, (second, knobs, KNOB), (IconName::Mic, 16.0), (Color::hex(0x38383c), white), line.max(1.0 - pill), tr!("Speak")) {
            press = Some(Press::Talk);
        }
        if line > 0.02 {
            let ready = if draft.trim().is_empty() { 0.35 } else { 1.0 };
            if knob(ui, (right - KNOB, knobs, KNOB), (IconName::ArrowUp, 16.0), (orange(), white), line * ready, tr!("Send (Enter)")) {
                press = Some(Press::Send);
            }
            if knob(ui, (x - 6.0, y - 6.0, CROSS), (IconName::Close, 11.0), (Color::hex(0x38383d), white), line, tr!("Fold up (Esc)")) {
                press = Some(Press::Fold);
            }
        }
    });
    (press, tall)
}

/// How wide the pill's words are, with a little room to spare.
pub fn width(ui: &Ui<'_>, words: &str) -> f64 {
    ui.font_system().measure(cpui::Font::ui(ui.theme().font_size).weight(FontWeight::MEDIUM), words) as f64 + 5.0
}
