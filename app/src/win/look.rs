//! The colours and sizes of the window.
use eframe::egui::{Color32, CornerRadius, FontId};

const fn c(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

#[derive(Clone, Copy)]
pub struct Look {
    pub dark: bool,
    /// Behind the page.
    pub page: Color32,
    /// The list and the cards.
    pub card: Color32,
    pub text: Color32,
    pub gray: Color32,
    pub accent: Color32,
    /// The chosen row of the list.
    pub select: Color32,
    pub border: Color32,
    /// Pills, and the tile behind an icon.
    pub pill: Color32,
    pub field: Color32,
    /// A switch that is off.
    pub off: Color32,
    pub hover: Color32,
    pub red: Color32,
}

impl Look {
    pub fn new(dark: bool) -> Look {
        if dark {
            Look {
                dark,
                page: c(0x141414),
                card: c(0x1f1f1f),
                text: Color32::WHITE,
                gray: c(0x8c8c8c),
                accent: c(0x4170ff),
                select: c(0x4170ff),
                border: c(0x3b3b3b),
                pill: c(0x3b3b3b),
                field: c(0x2e2e2e),
                off: c(0x828282),
                hover: Color32::from_rgba_unmultiplied_const(255, 255, 255, 20),
                red: c(0xfa5252),
            }
        } else {
            Look {
                dark,
                page: c(0xf1f5f9),
                card: Color32::WHITE,
                text: Color32::BLACK,
                gray: c(0x6f7780),
                accent: c(0x4263eb),
                select: c(0x4c6ef5),
                border: c(0xdee2e6),
                pill: c(0xe9ecef),
                field: c(0xf1f3f5),
                off: c(0x868e96),
                hover: Color32::from_rgba_unmultiplied_const(0, 0, 0, 23),
                red: c(0xe03131),
            }
        }
    }
}

pub const WARN: Color32 = c(0xd98a1f);
pub const GOOD: Color32 = c(0x2ea04a);
pub const TILE_GRAY: Color32 = c(0x8e8e93);
pub const TILE_BLUE: Color32 = c(0x3e8ef0);
pub const TILE_GREEN: Color32 = c(0x5fc96b);
pub const TILE_TEAL: Color32 = c(0x2f9e8f);
pub const TILE_ORANGE: Color32 = c(0xe8622c);

/// The list of sections: wider in a large window.
pub fn list_w(window: f32) -> f32 {
    (window * 0.22).clamp(300.0, 380.0)
}
/// The widest a page's column gets.
pub const COLUMN: f32 = 600.0;
pub const PAGE_SIDE: f32 = 24.0;
pub const BAR_H: f32 = 50.0;
pub const PAD: f32 = 16.0;
pub const ROW: f32 = 40.0;
pub const LOGO_ROW: f32 = 50.0;
pub const LOGO: f32 = 34.0;
pub const TILE: f32 = 26.0;
pub const TILE_RADIUS: u8 = 7;
pub const CARD_RADIUS: u8 = 18;
pub const PILL_H: f32 = 30.0;
pub const PILL_PAD: f32 = 14.0;
pub const SWITCH: (f32, f32) = (36.0, 20.0);

pub const BODY: f32 = 14.0;
pub const NOTE: f32 = 13.0;
pub const SMALL: f32 = 12.0;

pub fn reg(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn med(size: f32) -> FontId {
    FontId::new(size, eframe::egui::FontFamily::Name("medium".into()))
}

/// Only the ends of a group are round.
pub fn corners(first: bool, last: bool) -> CornerRadius {
    let (top, bottom) = (if first { CARD_RADIUS } else { 0 }, if last { CARD_RADIUS } else { 0 });
    CornerRadius { nw: top, ne: top, sw: bottom, se: bottom }
}
