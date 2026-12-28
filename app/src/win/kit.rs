//! The rows, cards, switches and pills every page is made of.
//!
//! A page is one column. `Rows` walks down it: a caption, then the rows of a card, then
//! a note under the card. What is pressed is applied at once: no page has a "Save".
use super::art::{self, Icon, Logo};
use super::look::*;
use eframe::egui::{self, pos2, vec2, Align2, Color32, CursorIcon, FontId, Galley, Id, Painter, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui};
use std::sync::Arc;

/// How far below the middle of a line's box the middle of its capitals lies.
fn below_middle(g: &Galley) -> f32 {
    let Some(row) = g.rows.first() else { return 0.0 };
    let (Some(glyph), Some(section)) = (row.glyphs.first(), g.job.sections.first()) else { return 0.0 };
    row.pos.y + glyph.pos.y - 0.71 * section.format.font_id.size / 2.0 - row.size.y / 2.0
}

/// One line with its letters in the middle of `at`'s height, cut with dots to `room`. Gives its width.
pub fn line(p: &Painter, at: Pos2, align: Align2, text: &str, font: FontId, ink: Color32, room: f32) -> f32 {
    let mut job = egui::text::LayoutJob::simple(text.replace('\n', " "), font, ink, room.max(1.0));
    job.wrap = egui::text::TextWrapping { max_width: room.max(1.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    let g = p.layout_job(job);
    let size = g.size();
    let x = align.anchor_size(at, size).left();
    p.galley(pos2(x, at.y - size.y / 2.0 - below_middle(&g)), g, ink);
    size.x
}

pub fn width(p: &Painter, text: &str, font: FontId) -> f32 {
    p.layout_no_wrap(text.to_string(), font, Color32::WHITE).size().x
}

/// An area that can be pressed, under the name a screen reader says.
pub fn press(ui: &Ui, r: Rect, id: Id, name: &str) -> Response {
    let resp = ui.interact(r, id, Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    resp
}

/// Lit under the pointer, darker while pressed, ringed while the keyboard is on it.
pub fn shade(p: &Painter, r: Rect, round: impl Into<egui::CornerRadius> + Copy, resp: &Response, look: &Look) {
    if resp.hovered() || resp.is_pointer_button_down_on() {
        p.rect_filled(r, round, look.hover);
    }
    if resp.is_pointer_button_down_on() {
        p.rect_filled(r, round, Color32::from_black_alpha(26));
    }
    if resp.has_focus() {
        p.rect_stroke(r, round, Stroke::new(2.0, look.accent), StrokeKind::Inside);
    }
}

/// What stands between `**` is heavier.
fn heavier(text: &str, font: FontId, ink: Color32, room: f32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = room;
    for (k, part) in text.split("**").enumerate().filter(|(_, p)| !p.is_empty()) {
        let font_id = if k % 2 == 1 { med(font.size) } else { font.clone() };
        job.append(part, 0.0, egui::TextFormat { font_id, color: ink, ..Default::default() });
    }
    job
}

fn eased(ui: &Ui, id: Id, on: bool) -> f32 {
    let t = ui.ctx().animate_bool_with_time(id, on, 0.18);
    1.0 - (1.0 - t).powi(3)
}

fn switch(ui: &Ui, r: Rect, id: Id, on: bool, look: &Look) {
    let (p, half) = (ui.painter(), r.height() / 2.0);
    let k = eased(ui, id, on);
    p.rect_filled(r, half, look.off.lerp_to_gamma(look.accent, k));
    p.circle_filled(pos2(egui::lerp(r.left() + half..=r.right() - half, k), r.center().y), 8.5, Color32::WHITE);
}

/// What stands at the right of a row.
#[derive(Clone, Copy)]
pub enum Tail<'a> {
    None,
    Switch(bool),
    /// A value in a pill with an arrow: a press opens the choices.
    Pick(&'a str),
    Button(&'a str),
    /// The one thing to press on the page, filled with the accent.
    Main(&'a str),
    /// Opens what is under the row, or closes it.
    Fold(bool),
    /// The one in use.
    Used(&'a str),
    /// The choices themselves, and which of them is chosen.
    Segments(&'a [&'a str], usize),
    /// Plain words.
    Value(&'a str),
    /// A button filled as far as the work has come.
    Going(&'a str, f32),
}

pub enum Lead {
    Icon(Icon),
    /// An icon that says how it went by its colour.
    Mark(Icon, Color32),
    Logo(Logo),
}

pub struct Row<'a> {
    pub lead: Lead,
    pub title: &'a str,
    pub note: &'a str,
    /// The note in a colour of its own: something is wrong.
    pub ink: Option<Color32>,
    pub tail: Tail<'a>,
    /// A small round button before the tail, and what it does in words.
    pub extra: Option<(Icon, &'a str)>,
}

impl<'a> Row<'a> {
    pub fn new(lead: Lead, title: &'a str, note: &'a str, tail: Tail<'a>) -> Row<'a> {
        Row { lead, title, note, ink: None, tail, extra: None }
    }

    pub fn ink(mut self, ink: Option<Color32>) -> Row<'a> {
        self.ink = ink;
        self
    }

    pub fn extra(mut self, extra: Option<(Icon, &'a str)>) -> Row<'a> {
        self.extra = extra;
        self
    }
}

pub struct Pressed {
    pub row: bool,
    pub segment: Option<usize>,
    pub extra: bool,
    pub resp: Response,
}

/// The gap between choices in a row of them.
const SEGMENT_PAD: f32 = 12.0;

fn tail_width(p: &Painter, tail: Tail) -> f32 {
    match tail {
        Tail::None => 0.0,
        Tail::Fold(_) => 22.0,
        Tail::Switch(_) => SWITCH.0,
        Tail::Pick(v) => width(p, v, med(BODY)) + 2.0 * PILL_PAD + 17.0,
        Tail::Button(v) | Tail::Main(v) => width(p, v, med(BODY)) + 2.0 * PILL_PAD,
        Tail::Used(v) => width(p, v, reg(BODY)) + 22.0,
        Tail::Value(v) => width(p, v, reg(NOTE)),
        Tail::Going(v, _) => width(p, v, med(BODY)) + 2.0 * PILL_PAD,
        Tail::Segments(all, _) => segments_width(p, all),
    }
}

/// What `Rows::chat_card` shows.
pub struct ChatCard<'a> {
    pub title: &'a str,
    pub text: &'a str,
    pub logos: &'a [Logo],
    /// The programs the logos leave out.
    pub who: &'a str,
    pub steps: [&'a str; 3],
    /// Over the message.
    pub label: &'a str,
    pub message: &'a str,
    pub button: &'a str,
    /// Just copied.
    pub done: bool,
}

pub struct Rows {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub look: Look,
}

impl Rows {
    fn next(&mut self, h: f32) -> Rect {
        let r = Rect::from_min_size(pos2(self.x, self.y), vec2(self.w, h));
        self.y += h;
        r
    }

    pub fn caption(&mut self, ui: &Ui, text: &str) {
        self.y += 14.0;
        let r = self.next(24.0);
        line(ui.painter(), pos2(r.left() + PAD, r.center().y), Align2::LEFT_CENTER, text, reg(SMALL), self.look.gray, self.w - 2.0 * PAD);
    }

    pub fn note(&mut self, ui: &Ui, text: &str) {
        self.note_in(ui, text, self.look.gray);
    }

    pub fn note_in(&mut self, ui: &Ui, text: &str, ink: Color32) {
        let g = ui.painter().layout(text.to_string(), reg(SMALL), ink, self.w - 2.0 * PAD);
        self.y += 6.0;
        let h = g.size().y;
        ui.painter().galley(pos2(self.x + PAD, self.y), g, ink);
        self.y += h + 4.0;
    }

    /// Plain words inside a card, under the row they belong to.
    pub fn text(&mut self, ui: &Ui, text: &str, last: bool) {
        let g = ui.painter().layout(text.to_string(), reg(SMALL), self.look.gray, self.w - 2.0 * PAD);
        let r = self.next(g.size().y + 20.0);
        ui.painter().rect_filled(r, corners(false, last), self.look.card);
        ui.painter().galley(r.min + vec2(PAD, 10.0), g, self.look.gray);
        if !last {
            ui.painter().hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0, self.look.border));
        }
    }

    pub fn gap(&mut self) {
        self.y += 10.0;
    }

    /// What a page is for, large, with a line or two under it. No card.
    pub fn hero(&mut self, ui: &Ui, title: &str, text: &str) {
        let p = ui.painter();
        let t = p.layout(title.to_string(), med(22.0), self.look.text, self.w - 2.0 * PAD);
        let g = p.layout(text.to_string(), reg(BODY), self.look.gray, self.w - 2.0 * PAD);
        self.y += 6.0;
        let r = self.next(t.size().y + 8.0 + g.size().y + 6.0);
        p.galley(pos2(r.left() + PAD, r.top()), t.clone(), self.look.text);
        p.galley(pos2(r.left() + PAD, r.top() + t.size().y + 8.0), g, self.look.gray);
    }

    /// The way through a chat as one card of its own: what it is and for which programs, the
    /// three steps, the first message as a chat would show it, and one wide button that copies
    /// it. True: the button was pressed now.
    pub fn chat_card(&mut self, ui: &Ui, c: &ChatCard) -> bool {
        const IN: f32 = 22.0;
        const BUTTON: f32 = 42.0;
        let look = self.look;
        let p = ui.painter();
        let room = self.w - 2.0 * IN;
        let title = p.layout(c.title.to_string(), med(17.0), look.text, room);
        let text = p.layout(c.text.to_string(), reg(NOTE), look.gray, room);
        // the steps side by side, each under its number
        let col = (room - 2.0 * 16.0) / 3.0;
        let steps: Vec<Arc<Galley>> = c.steps.iter().map(|t| p.layout(t.to_string(), reg(NOTE), look.text, col - 32.0)).collect();
        let steps_h = steps.iter().map(|g| g.size().y).fold(22.0, f32::max);
        // the message as a chat bubble, its first lines
        let mut job = egui::text::LayoutJob::simple(c.message.to_string(), reg(NOTE), look.text, room - 28.0);
        job.wrap = egui::text::TextWrapping { max_width: room - 28.0, max_rows: 3, break_anywhere: false, overflow_character: Some('…') };
        let bubble = p.layout_job(job);
        let h = IN + title.size().y + 6.0 + text.size().y + 14.0 + 28.0 + 18.0 + steps_h + 18.0 + 16.0 + bubble.size().y + 20.0 + 14.0 + BUTTON + IN;
        self.y += 6.0;
        let r = self.next(h);
        p.rect_filled(r, CARD_RADIUS, look.card);
        let x = r.left() + IN;
        let mut y = r.top() + IN;
        p.galley(pos2(x, y), title.clone(), look.text);
        y += title.size().y + 6.0;
        p.galley(pos2(x, y), text.clone(), look.gray);
        y += text.size().y + 14.0;
        // who it is for: the logos, then the rest in words
        let mut lx = x + 14.0;
        for l in c.logos {
            art::logo(p, *l, pos2(lx, y + 14.0), 28.0, look.dark);
            lx += 34.0;
        }
        line(p, pos2(lx - 4.0, y + 14.0), Align2::LEFT_CENTER, c.who, reg(SMALL), look.gray, room - (lx - x));
        y += 28.0 + 18.0;
        for (k, g) in steps.iter().enumerate() {
            let sx = x + k as f32 * (col + 16.0);
            let dot = pos2(sx + 11.0, y + 11.0);
            p.circle_filled(dot, 11.0, look.accent);
            line(p, dot, Align2::CENTER_CENTER, &(k + 1).to_string(), med(SMALL), Color32::WHITE, 20.0);
            p.galley(pos2(sx + 32.0, y + 11.0 - g.rows.first().map_or(g.size().y, |r| r.size.y) / 2.0), g.clone(), look.text);
        }
        y += steps_h + 18.0;
        line(p, pos2(x, y + 6.0), Align2::LEFT_CENTER, c.label, reg(SMALL), look.gray, room);
        y += 16.0;
        let plate = Rect::from_min_size(pos2(x, y), vec2(room, bubble.size().y + 20.0));
        p.rect_filled(plate, 14.0, look.field);
        p.galley(plate.min + vec2(14.0, 10.0), bubble, look.text);
        y += plate.height() + 14.0;
        let b = Rect::from_min_size(pos2(x, y), vec2(room, BUTTON));
        let resp = press(ui, b, ui.scope_id().with("chat-card"), c.button);
        p.rect_filled(b, BUTTON / 2.0, look.accent);
        shade(p, b, BUTTON / 2.0, &resp, &look);
        if c.done {
            let w = width(p, c.button, med(BODY));
            art::icon(p, Icon::Check, pos2(b.center().x - w / 2.0 - 12.0, b.center().y), 16.0, Color32::WHITE);
        }
        line(p, b.center(), Align2::CENTER_CENTER, c.button, med(BODY), Color32::WHITE, room);
        resp.clicked()
    }

    /// A field with its name over it. True: what is in it may be kept, as the person has left it.
    pub fn field(&mut self, ui: &mut Ui, name: &str, hint: &str, text: &mut String, secret: bool, place: (bool, bool)) -> bool {
        let look = self.look;
        let r = self.next(76.0);
        let p = ui.painter().clone();
        p.rect_filled(r, corners(place.0, place.1), look.card);
        if !place.1 {
            p.hline(r.left() + PAD..=r.right(), r.bottom() - 0.5, Stroke::new(1.0, look.border));
        }
        line(&p, pos2(r.left() + PAD, r.top() + 19.0), Align2::LEFT_CENTER, name, reg(BODY), look.text, r.width() - 2.0 * PAD);
        let plate = Rect::from_min_size(pos2(r.left() + PAD, r.top() + 34.0), vec2(r.width() - 2.0 * PAD, 30.0));
        let id = ui.scope_id().with(("field", name));
        p.rect_filled(plate, 9.0, look.field);
        let inner = plate.shrink2(vec2(10.0, 0.0));
        let edit = egui::TextEdit::singleline(text).id(id).password(secret).hint_text(egui::RichText::new(hint).color(look.gray)).frame(egui::Frame::NONE).font(reg(NOTE)).text_color(look.text).align(Align2::LEFT_CENTER).margin(0.0).min_size(inner.size());
        let resp = ui.put(inner, edit);
        let (ink, w) = if resp.has_focus() { (look.accent, 2.0) } else { (look.border, 1.0) };
        p.rect_stroke(plate, 9.0, Stroke::new(w, ink), StrokeKind::Inside);
        resp.lost_focus()
    }

    /// Large buttons side by side, as in the menu bar panel: an icon, what it is about, how it is now.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn tiles(&mut self, ui: &Ui, all: &[(Icon, &str, &str, bool)]) -> Option<usize> {
        const GAP: f32 = 10.0;
        let look = self.look;
        self.y += 14.0;
        let r = self.next(98.0);
        let w = (r.width() - GAP * (all.len() as f32 - 1.0)) / all.len() as f32;
        let mut hit = None;
        for (k, (icon, name, value, on)) in all.iter().enumerate() {
            let t = Rect::from_min_size(pos2(r.left() + k as f32 * (w + GAP), r.top()), vec2(w, r.height()));
            let p = ui.painter();
            let b = press(ui, t, ui.scope_id().with(("tile", k)), &format!("{}: {}", name, value));
            p.rect_filled(t, CARD_RADIUS, look.card);
            shade(p, t, CARD_RADIUS, &b, &look);
            let c = pos2(t.left() + 32.0, t.top() + 30.0);
            p.circle_filled(c, 17.0, if *on { look.accent } else { look.pill });
            art::icon(p, *icon, c, 20.0, if *on { Color32::WHITE } else { look.text });
            line(p, pos2(t.left() + PAD, t.bottom() - 35.0), Align2::LEFT_CENTER, name, reg(SMALL), look.gray, w - 2.0 * PAD);
            line(p, pos2(t.left() + PAD, t.bottom() - 18.0), Align2::LEFT_CENTER, value, med(BODY), look.text, w - 2.0 * PAD);
            if b.clicked() {
                hit = Some(k);
            }
        }
        hit
    }

    /// A small line under the row it belongs to: a mark where that row has its tile, the words
    /// (heavier between `**`), what is wrong under them, and a value at the right. Such lines
    /// stand close together, with no rules between them. `place`: the first and the last of
    /// them, and the last in the card.
    pub fn item(&mut self, ui: &Ui, mark: Option<(Icon, Color32)>, text: &str, note: &str, value: &str, place: (bool, bool, bool)) {
        let (look, p) = (self.look, ui.painter());
        let left = PAD + TILE + 14.0;
        let value_w = if value.is_empty() { 0.0 } else { width(p, value, reg(SMALL)) + 14.0 };
        let room = self.w - left - PAD - value_w;
        let words = p.layout_job(heavier(text, reg(NOTE), look.text, room));
        let note = (!note.is_empty()).then(|| p.layout(note.to_string(), reg(SMALL), look.gray, room));
        let (above, below) = (if place.0 { 12.0 } else { 4.0 }, if place.1 { 14.0 } else { 4.0 });
        let h = words.size().y;
        let r = self.next(above + h + note.as_ref().map_or(0.0, |g| 1.0 + g.size().y) + below);
        p.rect_filled(r, corners(false, place.2), look.card);
        let first = words.rows.first().map_or(h, |r| r.size.y);
        let y = r.top() + above + first / 2.0;
        match mark {
            Some((i, ink)) => art::icon(p, i, pos2(r.left() + PAD + TILE / 2.0, y), 15.0, ink),
            None => drop(p.circle_filled(pos2(r.left() + PAD + TILE / 2.0, y), 2.0, look.gray)),
        }
        if !value.is_empty() {
            line(p, pos2(r.right() - PAD, y), Align2::RIGHT_CENTER, value, reg(SMALL), look.gray, 200.0);
        }
        p.galley(pos2(r.left() + left, r.top() + above), words, look.text);
        if let Some(g) = note {
            p.galley(pos2(r.left() + left, r.top() + above + h + 1.0), g, look.gray);
        }
        if place.1 && !place.2 {
            p.hline(r.left() + left..=r.right(), r.bottom() - 0.5, Stroke::new(1.0, look.border));
        }
    }

    /// The name of a group of such lines.
    pub fn head(&mut self, ui: &Ui, text: &str) {
        let r = self.next(34.0);
        ui.painter().rect_filled(r, 0.0, self.look.card);
        line(ui.painter(), pos2(r.left() + PAD + TILE + 14.0, r.bottom() - 13.0), Align2::LEFT_CENTER, text, med(BODY), self.look.text, self.w - 2.0 * PAD - TILE);
    }

    /// Words inside a card.
    pub fn prose(&mut self, ui: &Ui, text: &str, place: (bool, bool)) {
        let g = ui.painter().layout(text.to_string(), reg(NOTE), self.look.text, self.w - 2.0 * PAD);
        let r = self.next(g.size().y + 20.0);
        ui.painter().rect_filled(r, corners(place.0, place.1), self.look.card);
        ui.painter().galley(r.min + vec2(PAD, 10.0), g, self.look.text);
        if !place.1 {
            ui.painter().hline(r.left() + PAD..=r.right(), r.bottom() - 0.5, Stroke::new(1.0, self.look.border));
        }
    }

    /// One row of a card; `place` is whether it is its first and its last.
    pub fn row(&mut self, ui: &Ui, row: Row, place: (bool, bool)) -> Pressed {
        let look = self.look;
        let p = ui.painter();
        let (mark, gap) = match row.lead {
            Lead::Icon(_) | Lead::Mark(..) => (TILE, 14.0),
            Lead::Logo(_) => (LOGO, 12.0),
        };
        let text_x = self.x + PAD + mark + gap;
        let tail_w = tail_width(p, row.tail);
        let extra_w = if row.extra.is_some() { PILL_H + 8.0 } else { 0.0 };
        let room = (self.x + self.w - PAD - tail_w - extra_w - 14.0 - text_x).max(80.0);
        let note: Option<Arc<Galley>> = (!row.note.is_empty()).then(|| p.layout(row.note.to_string(), reg(SMALL), row.ink.unwrap_or(look.gray), room));
        let words = 18.0 + note.as_ref().map_or(0.0, |g| 3.0 + g.size().y);
        let least = match row.lead {
            Lead::Logo(_) => LOGO_ROW,
            Lead::Icon(_) | Lead::Mark(..) => 54.0,
        };
        let r = self.next((words + if note.is_some() { 22.0 } else { 0.0 }).max(least));
        let round = corners(place.0, place.1);
        p.rect_filled(r, round, look.card);

        let id = ui.scope_id().with(("row", row.title));
        let whole = !matches!(row.tail, Tail::None | Tail::Button(_) | Tail::Main(_) | Tail::Segments(..) | Tail::Used(_) | Tail::Value(_) | Tail::Going(..));
        let resp = if whole { press(ui, r, id, row.title) } else { ui.interact(r, id, Sense::hover()) };
        if whole {
            shade(p, r, round, &resp, &look);
        }
        if !place.1 {
            p.hline(text_x..=r.right(), r.bottom() - 0.5, Stroke::new(1.0, look.border));
        }
        let c = pos2(r.left() + PAD + mark / 2.0, r.center().y);
        match row.lead {
            Lead::Icon(i) => {
                p.rect_filled(Rect::from_center_size(c, vec2(TILE, TILE)), TILE_RADIUS, look.pill);
                art::icon(p, i, c, 18.0, look.text);
            }
            Lead::Mark(i, ink) => {
                p.rect_filled(Rect::from_center_size(c, vec2(TILE, TILE)), TILE_RADIUS, ink.gamma_multiply(0.18));
                art::icon(p, i, c, 18.0, ink);
            }
            Lead::Logo(l) => art::logo(p, l, c, LOGO, look.dark),
        }
        let top = r.center().y - words / 2.0;
        line(p, pos2(text_x, top + 9.0), Align2::LEFT_CENTER, row.title, reg(BODY), look.text, room);
        if let Some(g) = note {
            p.galley(pos2(text_x, top + 21.0), g, look.gray);
        }

        let mut out = Pressed { row: whole && resp.clicked(), segment: None, extra: false, resp };
        let (right, cy) = (r.right() - PAD, r.center().y);
        let pill = Rect::from_min_max(pos2(right - tail_w, cy - PILL_H / 2.0), pos2(right, cy + PILL_H / 2.0));
        if let Some((icon, name)) = row.extra {
            let c = pos2(pill.left() - 8.0 - PILL_H / 2.0, cy);
            let r = Rect::from_center_size(c, vec2(PILL_H, PILL_H));
            let b = press(ui, r, id.with("extra"), &format!("{}: {}", name, row.title)).on_hover_text(name);
            p.rect_filled(r, PILL_H / 2.0, look.pill);
            shade(p, r, PILL_H / 2.0, &b, &look);
            art::icon(p, icon, c, 18.0, look.text);
            out.extra = b.clicked();
        }
        match row.tail {
            Tail::None => {}
            Tail::Value(v) => {
                line(p, pos2(right, cy), Align2::RIGHT_CENTER, v, reg(NOTE), look.gray, 400.0);
            }
            Tail::Going(v, part) => {
                let b = press(ui, pill, id.with("button"), &format!("{}: {}", v, row.title));
                filling(p, pill, v, part, 400.0, Some(&b), &look);
                out.row = b.clicked();
            }
            Tail::Switch(on) => {
                switch(ui, Rect::from_min_size(pos2(right - SWITCH.0, cy - SWITCH.1 / 2.0), vec2(SWITCH.0, SWITCH.1)), id.with("switch"), on, &look);
                out.resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, row.title));
            }
            Tail::Fold(open) => art::turned(p, Icon::Chevron, pos2(right - 8.0, cy), 20.0, if open { std::f32::consts::FRAC_PI_2 } else { 0.0 }, look.gray),
            Tail::Pick(v) => {
                p.rect_filled(pill, PILL_H / 2.0, look.pill);
                line(p, pos2(pill.left() + PILL_PAD, cy), Align2::LEFT_CENTER, v, med(BODY), look.text, 400.0);
                art::turned(p, Icon::Chevron, pos2(right - PILL_PAD - 4.0, cy), 16.0, std::f32::consts::FRAC_PI_2, look.gray);
            }
            Tail::Button(v) => {
                let b = press(ui, pill, id.with("button"), &format!("{}: {}", v, row.title));
                p.rect_filled(pill, PILL_H / 2.0, look.pill);
                shade(p, pill, PILL_H / 2.0, &b, &look);
                line(p, pill.center(), Align2::CENTER_CENTER, v, med(BODY), look.text, 400.0);
                out.row = b.clicked();
            }
            Tail::Main(v) => {
                let b = press(ui, pill, id.with("button"), &format!("{}: {}", v, row.title));
                p.rect_filled(pill, PILL_H / 2.0, look.accent);
                shade(p, pill, PILL_H / 2.0, &b, &look);
                line(p, pill.center(), Align2::CENTER_CENTER, v, med(BODY), Color32::WHITE, 400.0);
                out.row = b.clicked();
            }
            Tail::Used(v) => {
                let w = line(p, pos2(right, cy), Align2::RIGHT_CENTER, v, reg(BODY), look.accent, 400.0);
                art::icon(p, Icon::Check, pos2(right - w - 12.0, cy), 16.0, look.accent);
            }
            Tail::Segments(all, chosen) => out.segment = segments(ui, Rect::from_center_size(pill.center(), vec2(tail_w, 36.0)), id, all, chosen, &look),
        }
        out
    }
}

#[derive(Clone, Copy)]
pub enum Weight {
    Main,
    Quiet,
    /// Filled as far as the work has come.
    Progress(f32),
}

/// A button filled as far as the work has come: that part has the main button's colours, the words too.
fn filling(p: &Painter, r: Rect, text: &str, part: f32, room: f32, resp: Option<&Response>, look: &Look) {
    let round = r.height() / 2.0;
    let edge = r.left() + r.width() * part.clamp(0.0, 1.0);
    let sides = [(r.with_max_x(edge), look.accent, Color32::WHITE), (r.with_min_x(edge), look.pill, look.text)];
    let within = |side: Rect| p.with_clip_rect(p.clip_rect().intersect(side));
    for (side, ground, _) in sides {
        within(side).rect_filled(r, round, ground);
    }
    if let Some(b) = resp {
        shade(p, r, round, b, look);
    }
    for (side, _, ink) in sides {
        line(&within(side), r.center(), Align2::CENTER_CENTER, text, med(BODY), ink, room);
    }
}

/// A button as wide as `r`.
pub fn button(ui: &Ui, r: Rect, text: &str, weight: Weight, can: bool, look: &Look) -> bool {
    let (p, round, room) = (ui.painter(), r.height() / 2.0, r.width() - 16.0);
    let b = can.then(|| press(ui, r, ui.scope_id().with(("button", text)), text));
    let (ground, ink) = match weight {
        Weight::Main => (look.accent, Color32::WHITE),
        Weight::Quiet => (look.card, look.text),
        Weight::Progress(part) => {
            filling(p, r, text, part, room, b.as_ref(), look);
            return b.is_some_and(|b| b.clicked());
        }
    };
    p.rect_filled(r, round, ground);
    if matches!(weight, Weight::Quiet) {
        p.rect_stroke(r, round, Stroke::new(1.0, look.border), StrokeKind::Inside);
    }
    if let Some(b) = &b {
        shade(p, r, round, b, look);
    }
    line(p, r.center(), Align2::CENTER_CENTER, text, med(BODY), ink, room);
    b.is_some_and(|b| b.clicked())
}

pub fn segments_width(p: &Painter, all: &[&str]) -> f32 {
    all.iter().map(|v| width(p, v, med(BODY)) + 2.0 * SEGMENT_PAD).sum()
}

/// Choices in a capsule: the chosen one lies on a plate that slides to the next.
pub fn segments(ui: &Ui, r: Rect, id: Id, all: &[&str], chosen: usize, look: &Look) -> Option<usize> {
    let p = ui.painter();
    p.rect_stroke(r, r.height() / 2.0, Stroke::new(1.0, look.border), StrokeKind::Inside);
    let mut x = r.left();
    let cells: Vec<Rect> = all
        .iter()
        .map(|v| {
            let w = width(p, v, med(BODY)) + 2.0 * SEGMENT_PAD;
            x += w;
            Rect::from_min_max(pos2(x - w, r.top()), pos2(x, r.bottom()))
        })
        .collect();
    let at = |what: &str, v: f32| ui.ctx().animate_value_with_time(id.with(what), v, 0.18);
    let plate = cells.get(chosen)?.shrink(3.0);
    // from the left edge of the capsule, so that scrolling does not set it moving
    let (left, w) = (r.left() + at("left", plate.left() - r.left()), at("width", plate.width()));
    p.rect_filled(Rect::from_min_size(pos2(left, plate.top()), vec2(w, plate.height())), plate.height() / 2.0, look.pill);
    let mut hit = None;
    for (k, (cell, v)) in cells.iter().zip(all).enumerate() {
        let b = press(ui, *cell, id.with(k), v);
        if b.has_focus() {
            p.rect_stroke(cell.shrink(3.0), plate.height() / 2.0, Stroke::new(2.0, look.accent), StrokeKind::Inside);
        }
        if b.clicked() && k != chosen {
            hit = Some(k);
        }
        line(p, cell.center(), Align2::CENTER_CENTER, v, med(BODY), look.text, 400.0);
    }
    hit
}

/// The choices of a `Tail::Pick` row, opened by a press on it.
pub fn choices(row: &Pressed, look: &Look, all: &[String], chosen: Option<usize>) -> Option<usize> {
    let mut hit = None;
    egui::Popup::menu(&row.resp).align(egui::RectAlign::BOTTOM_END).gap(2.0).width(260.0).frame(egui::Frame::new().fill(look.card).corner_radius(12).stroke(Stroke::new(1.0, look.border)).inner_margin(5)).show(|ui| {
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        for (k, v) in all.iter().enumerate() {
            let (r, _) = ui.allocate_exact_size(vec2(260.0, 32.0), Sense::hover());
            let b = press(ui, r, ui.scope_id().with(("choice", k)), v);
            shade(ui.painter(), r, 8.0, &b, look);
            line(ui.painter(), pos2(r.left() + 10.0, r.center().y), Align2::LEFT_CENTER, v, reg(BODY), look.text, 215.0);
            if chosen == Some(k) {
                art::icon(ui.painter(), Icon::Check, pos2(r.right() - 16.0, r.center().y), 16.0, look.accent);
            }
            if b.clicked() {
                hit = Some(k);
                ui.close();
            }
        }
    });
    hit
}

/// The search field: its word in the middle until it is used.
pub fn search(ui: &mut Ui, r: Rect, hint: &str, text: &mut String, look: &Look) {
    let id = ui.scope_id().with("search");
    ui.painter().rect_filled(r, r.height() / 2.0, look.field);
    ui.painter().rect_stroke(r, r.height() / 2.0, Stroke::new(1.0, look.border), StrokeKind::Inside);
    if ui.interact(r, id.with("plate"), Sense::CLICK).on_hover_cursor(CursorIcon::Text).clicked() {
        ui.memory_mut(|m| m.request_focus(id));
    }
    let resting = text.is_empty() && !ui.memory(|m| m.has_focus(id));
    let left = if resting { r.center().x - (width(ui.painter(), hint, reg(NOTE)) + 24.0) / 2.0 } else { r.left() + 10.0 };
    art::icon(ui.painter(), Icon::Search, pos2(left + 8.0, r.center().y), 15.0, look.gray);
    if text.is_empty() {
        line(ui.painter(), pos2(left + 22.0, r.center().y), Align2::LEFT_CENTER, hint, reg(NOTE), look.gray, r.width());
    }
    let inner = Rect::from_min_max(pos2(r.left() + 32.0, r.top()), pos2(r.right() - 28.0, r.bottom()));
    ui.put(inner, egui::TextEdit::singleline(text).id(id).frame(egui::Frame::NONE).font(reg(NOTE)).text_color(look.text).align(egui::Align2::LEFT_CENTER).margin(0.0).min_size(inner.size()));
    if !text.is_empty() {
        let c = pos2(r.right() - 15.0, r.center().y);
        let b = press(ui, Rect::from_center_size(c, vec2(22.0, 22.0)), id.with("clear"), crate::tr!("Clear"));
        ui.painter().circle_filled(c, 7.0, look.gray);
        art::icon(ui.painter(), Icon::Close, c, 10.0, look.field);
        if b.clicked() {
            text.clear();
        }
    }
}

/// The plate floating at the foot of the section list while a new version waits: green, with a wave
/// of light passing over its words now and then. `busy`, while it is being fetched and put in place,
/// it shows a ring going round instead. Centred on `bottom`, the middle of its lower edge.
pub fn update_plate(ui: &Ui, bottom: Pos2, words: &str, busy: bool) -> bool {
    const H: f32 = 36.0;
    const SIDE: f32 = 16.0;
    const EVERY: f64 = 4.0;
    const PASS: f32 = 1.1;
    let p = ui.painter();
    let w = if busy { 56.0 } else { width(p, words, med(BODY)) + 2.0 * SIDE };
    let r = Rect::from_min_size(bottom - vec2(w / 2.0, H), vec2(w, H));
    let round = H / 2.0;
    p.rect_filled(r, round, UPDATE_GREEN);
    let time = ui.input(|i| i.time);
    let b = press(ui, r, ui.scope_id().with("update-plate"), words);
    if busy {
        let a = (time * 5.0) as f32;
        let c = r.center();
        let pts: Vec<Pos2> = (0..=20).map(|k| {
            let t = a + k as f32 / 20.0 * std::f32::consts::PI * 1.4;
            c + vec2(t.cos(), t.sin()) * 8.0
        }).collect();
        p.add(egui::Shape::line(pts, Stroke::new(2.0, Color32::WHITE)));
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(30));
        return false;
    }
    let into = time.rem_euclid(EVERY) as f32;
    if into < PASS {
        // a soft band of light crossing from left to right, kept inside the plate
        let x = r.left() - 30.0 + (r.width() + 60.0) * into / PASS;
        let band = Rect::from_min_max(pos2(x - 18.0, r.top()), pos2(x + 18.0, r.bottom())).intersect(r.shrink(1.0));
        p.with_clip_rect(r.shrink(1.0)).rect_filled(band, round, Color32::WHITE.gamma_multiply(0.18));
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(30));
    } else {
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(EVERY - into as f64));
    }
    shade(p, r, round, &b, &Look::new(true));
    line(p, r.center(), Align2::CENTER_CENTER, words, med(BODY), Color32::WHITE, w);
    b.clicked()
}

/// The green of a version waiting to be installed.
pub const UPDATE_GREEN: Color32 = Color32::from_rgb(0x5B, 0xB0, 0x5B);
