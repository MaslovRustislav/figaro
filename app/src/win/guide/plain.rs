//! The plain drawings of the set-up: the keyboard with the keys to press, the corner with
//! Esc and Figaro's pointer beside it, and where Figaro is found once it is ready.
use super::super::look::{med, reg};
use super::super::{art, kit};
use super::dots::{CREAM, ORANGE};
use crate::keys::{keycode, ESCAPE};
use eframe::egui::{pos2, vec2, Align2, Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};

const INK: Color32 = Color32::from_rgb(0x1c, 0x16, 0x13);
const LETTER: Color32 = Color32::from_rgb(0x5d, 0x51, 0x49);
const CASE: Color32 = Color32::from_rgb(0x3a, 0x32, 0x2d);
const SIDE: Color32 = Color32::from_rgb(0xb9, 0xac, 0xa2);
const HOT_SIDE: Color32 = Color32::from_rgb(0x8f, 0x34, 0x10);
/// Around a key that is down.
const GLOW: Color32 = Color32::from_rgb(0xff, 0xc9, 0xa8);
const DESK: Color32 = Color32::from_rgb(0x2b, 0x25, 0x22);
const DARK: Color32 = Color32::from_rgb(0x15, 0x11, 0x0f);

/// One key, and the whole keyboard, before it is scaled.
const UNIT: f32 = 46.0;
const BOARD: (f32, f32) = (14.5 * UNIT + 24.0, 288.0);

struct Cap {
    word: &'static str,
    wide: f32,
    /// As `keys::keycode` has it.
    key: Option<u16>,
}

fn rows(mac: bool) -> [Vec<Cap>; 6] {
    let hot = |word: &'static str, wide: f32, key: &str| Cap { word, wide, key: keycode(key) };
    let letters = |all: &'static str| all.split(' ').map(|word| Cap { word, wide: 1.0, key: keycode(word) });
    let on = |here: &'static str, windows: &'static str| if mac { here } else { windows };
    let mut first = vec![hot(on("esc", "Esc"), 1.5, "esc")];
    first.extend(letters("F1 F2 F3 F4 F5 F6 F7 F8 F9 F10 F11 F12"));
    first.push(hot(on("", "Del"), 1.0, "del"));
    let mut second: Vec<Cap> = letters("` 1 2 3 4 5 6 7 8 9 0 - =").collect();
    second.push(hot(on("⌫", "←"), 1.5, "backspace"));
    let mut third = vec![hot(on("⇥", "Tab"), 1.5, "tab")];
    third.extend(letters("Q W E R T Y U I O P [ ] \\"));
    let mut fourth = vec![hot(on("⇪", "Caps"), 1.75, "capslock")];
    fourth.extend(letters("A S D F G H J K L ; '"));
    fourth.push(hot(on("↩", "Enter"), 1.75, "return"));
    let mut fifth = vec![hot(on("⇧", "Shift"), 2.25, "shift")];
    fifth.extend(letters("Z X C V B N M , . /"));
    fifth.push(hot(on("⇧", "Shift"), 2.25, "right_shift"));
    let sixth = if mac {
        vec![hot("fn", 1.0, "fn"), hot("⌃", 1.0, "ctrl"), hot("⌥", 1.0, "alt"), hot("⌘", 1.25, "cmd"), hot("", 5.0, "space"), hot("⌘", 1.25, "right_cmd"), hot("⌥", 1.0, "right_alt")]
    } else {
        vec![hot("Ctrl", 1.25, "ctrl"), hot("Fn", 1.0, ""), hot("Win", 1.0, "win"), hot("Alt", 1.0, "alt"), hot("", 5.0, "space"), hot("Alt", 1.0, "right_alt"), hot("Ctrl", 1.25, "right_ctrl")]
    };
    [first, second, third, fourth, fifth, sixth]
}

/// The keyboard from `at`, `k` times its size. `lit`: the keys in Figaro's colour; `down`: those
/// pressed now, sunk into it with a light ring around.
fn board(p: &Painter, at: Pos2, k: f32, mac: bool, lit: &[u16], down: &[u16]) {
    let place = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(at + vec2(x, y) * k, vec2(w, h) * k);
    p.rect_filled(place(0.0, 0.0, BOARD.0, BOARD.1), 18.0 * k, CASE);
    let mut y = 12.0;
    for (n, row) in rows(mac).into_iter().enumerate() {
        let high = if n == 0 { 36.0 } else { 44.0 };
        let mut x = 12.0;
        for cap in row {
            let sunk = cap.key.is_some_and(|key| down.contains(&key));
            let on = sunk || cap.key.is_some_and(|key| lit.contains(&key));
            let w = cap.wide * UNIT - 4.0;
            p.rect_filled(place(x + 2.0, y + 5.0, w, high - 5.0), 7.0 * k, if on { HOT_SIDE } else { SIDE });
            let top = place(x + 2.0, y + if sunk { 5.0 } else { 2.0 }, w, high - 5.0);
            p.rect_filled(top, 7.0 * k, if on { ORANGE } else { CREAM });
            if sunk {
                p.rect_stroke(top.expand(2.5 * k), 9.0 * k, Stroke::new(3.5 * k, GLOW), StrokeKind::Middle);
            }
            let (font, ink) = if on { (med(17.0 * k), Color32::WHITE) } else { (reg(14.0 * k), LETTER) };
            kit::line(p, top.center(), Align2::CENTER_CENTER, cap.word, font, ink, top.width());
            x += cap.wide * UNIT;
        }
        if n == 5 {
            for (key, dx, dy, h, way) in [("left", 0.0, 0.0, high, vec2(-1.0, 0.0)), ("up", 1.0, 0.0, high / 2.0, vec2(0.0, -1.0)), ("down", 1.0, high / 2.0 - 1.0, high / 2.0, vec2(0.0, 1.0)), ("right", 2.0, 0.0, high, vec2(1.0, 0.0))] {
                let on = keycode(key).is_some_and(|key| lit.contains(&key) || down.contains(&key));
                p.rect_filled(place(x + dx * UNIT + 2.0, y + dy + 5.0, UNIT - 4.0, h - 5.0), 6.0 * k, if on { HOT_SIDE } else { SIDE });
                let top = place(x + dx * UNIT + 2.0, y + dy + 2.0, UNIT - 4.0, h - 5.0);
                p.rect_filled(top, 6.0 * k, if on { ORANGE } else { CREAM });
                let (c, side) = (top.center(), way.rot90());
                p.add(Shape::convex_polygon(vec![c + way * 4.0 * k, c + (side * 4.0 - way * 3.0) * k, c - (side * 4.0 + way * 3.0) * k], if on { Color32::WHITE } else { LETTER }, Stroke::NONE));
            }
        }
        y += high + 2.0;
    }
}

/// The whole keyboard in the middle of the field.
pub fn keyboard(p: &Painter, area: Rect, mac: bool, lit: &[u16], down: &[u16]) {
    let k = (area.width() * 0.91 / BOARD.0).min(area.height() * 0.8 / BOARD.1);
    board(p, area.center() - vec2(BOARD.0, BOARD.1) * k / 2.0, k, mac, lit, down);
}

/// The corner with Esc, near, and Figaro's pointer going about its work beside it; `t` is
/// how long it works, None: it was stopped at `t`.
pub fn stop(p: &Painter, area: Rect, mac: bool, t: f32, down: bool, word: &str) {
    let k = area.height() / 404.0;
    board(p, area.min + vec2(70.0, 88.0) * k, 2.15 * k, mac, &[ESCAPE], if down { &[ESCAPE] } else { &[] });
    let way = vec2((t * 1.7).sin() * 34.0, (t * 2.3).sin() * 26.0);
    // to the right of Esc, which stays in sight
    let tip = area.min + (vec2(430.0, 196.0) + way) * k;
    pointer(p, tip, 1.5 * k);
    let w = kit::width(p, word, med(20.0 * k)) + 52.0 * k;
    let pill = Rect::from_min_size(tip + vec2(46.0, 66.0) * k, vec2(w, 52.0 * k));
    p.rect(pill, 26.0 * k, DARK, Stroke::new(3.0 * k, CREAM), StrokeKind::Inside);
    kit::line(p, pill.center(), Align2::CENTER_CENTER, word, med(20.0 * k), CREAM, w);
}

fn pointer(p: &Painter, tip: Pos2, k: f32) {
    let at = |x: f32, y: f32| tip + vec2(x, y) * k;
    let (a, b, c, d) = (at(0.0, 0.0), at(0.0, 54.0), at(15.0, 41.0), at(38.0, 39.0));
    p.add(Shape::closed_line(vec![a, b, c, d], Stroke::new(9.0 * k, DARK)));
    // the shape is not convex: two halves of it are
    p.add(Shape::convex_polygon(vec![a, c, b], CREAM, Stroke::new(1.0, CREAM)));
    p.add(Shape::convex_polygon(vec![a, d, c], CREAM, Stroke::new(1.0, CREAM)));
}

/// Where Figaro is found: the menu bar on a Mac, beside the clock on Windows.
pub fn home(p: &Painter, area: Rect, mac: bool) {
    let k = area.height() / 404.0;
    let o = pos2(area.center().x - 380.0 * k, area.top());
    let at = |x: f32, y: f32| o + vec2(x, y) * k;
    let line = Stroke::new(3.4 * k, INK);
    let signs = |x: f32, y: f32| {
        // the network
        for r in [20.0, 11.0] {
            let arc = (0..=12).map(|i| {
                let a = (-135.0 + i as f32 * 7.5_f32).to_radians();
                at(x + a.cos() * r, y + 11.0 + a.sin() * r)
            });
            p.add(Shape::line(arc.collect(), line));
        }
        p.circle_filled(at(x, y + 9.0), 3.4 * k, INK);
        // the battery
        let full = Rect::from_center_size(at(x + 76.0, y), vec2(44.0, 22.0) * k);
        p.rect_stroke(full, 6.0 * k, line, StrokeKind::Middle);
        p.rect_filled(Rect::from_min_max(full.min + vec2(5.0, 5.0) * k, full.max - vec2(10.0, 5.0) * k), 2.0 * k, INK);
        p.rect_filled(Rect::from_center_size(at(x + 102.0, y), vec2(3.0, 8.0) * k), 1.0, INK);
        kit::line(p, at(x + 132.0, y), Align2::LEFT_CENTER, "9:41", med(27.0 * k), INK, 200.0 * k);
    };
    let (ring, way) = if mac {
        let round = |r: f32| CornerRadius { nw: (r * k) as u8, ..CornerRadius::ZERO };
        p.rect_filled(Rect::from_min_max(at(60.0, 84.0), area.max), round(28.0), DESK);
        p.rect_filled(Rect::from_min_max(at(60.0, 84.0), pos2(area.right(), at(0.0, 172.0).y)), round(28.0), CREAM);
        let lit = crate::overlay::dots::still(crate::overlay::dots::Dots::Ready);
        let (rows, cols) = (lit.len() as f32, lit[0].len() as f32);
        for (y, row) in lit.iter().enumerate() {
            for (x, on) in row.iter().enumerate().filter(|(_, on)| **on > 0.5) {
                p.circle_filled(at(305.0 + (x as f32 - (cols - 1.0) / 2.0) * 4.4, 128.0 + (y as f32 - (rows - 1.0) / 2.0) * 4.4), 1.8 * k * on, INK);
            }
        }
        art::icon(p, art::Icon::Search, at(410.0, 128.0), 36.0 * k, INK);
        signs(494.0, 128.0);
        (Rect::from_center_size(at(305.0, 128.0), vec2(94.0, 64.0) * k), 1.0)
    } else {
        let edge = at(700.0, 0.0).x;
        let corner = CornerRadius { nw: super::ROUND, ..CornerRadius::ZERO };
        p.rect_filled(Rect::from_min_max(area.min, pos2(edge, at(0.0, 232.0).y)), corner, DESK);
        p.rect_filled(Rect::from_min_max(pos2(area.left(), at(0.0, 232.0).y), pos2(edge, at(0.0, 320.0).y)), 0.0, CREAM);
        p.add(Shape::line(vec![at(232.0, 282.0), at(244.0, 270.0), at(256.0, 282.0)], line));
        art::face(p, at(324.0, 276.0), 58.0 * k);
        signs(428.0, 276.0);
        (Rect::from_center_size(at(324.0, 276.0), vec2(84.0, 72.0) * k), -1.0)
    };
    p.rect_stroke(ring, 16.0 * k, Stroke::new(5.0 * k, ORANGE), StrokeKind::Middle);
    // an arrow from the empty side
    let tip = ring.center() + vec2(0.0, way * (ring.height() / 2.0 + 30.0 * k));
    let arrow = Stroke::new(9.0 * k, ORANGE);
    p.add(Shape::line(vec![tip, tip + vec2(0.0, way * 62.0 * k)], arrow));
    p.add(Shape::line(vec![tip + vec2(-22.0 * k, way * 24.0 * k), tip, tip + vec2(22.0 * k, way * 24.0 * k)], arrow));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_is_as_wide_as_the_keyboard() {
        for mac in [true, false] {
            for (n, row) in rows(mac).iter().enumerate() {
                // three units are the arrows
                let w: f32 = row.iter().map(|c| c.wide).sum::<f32>() + if n == 5 { 3.0 } else { 0.0 };
                assert!((w - 14.5).abs() <= 0.5, "row {n}: {w}");
            }
        }
    }
}
