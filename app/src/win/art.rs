//! The window's fonts, icons, logos and the face, each made into a texture once.
use eframe::egui::{self, epaint::text::VariationCoords, pos2, vec2, Color32, ColorImage, Context, FontData, FontDefinitions, FontFamily, Id, Painter, Pos2, Rect, TextureHandle, TextureOptions};
use resvg::{tiny_skia, usvg};
use std::sync::Arc;

macro_rules! icons {
    ($($name:ident = $file:literal),+ $(,)?) => {
        // some are only on the pages of the Mac
        #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        pub enum Icon { $($name),+ }
        impl Icon {
            fn svg(self) -> &'static [u8] {
                match self { $(Icon::$name => include_bytes!(concat!("../../assets/icons/", $file, ".svg"))),+ }
            }
            #[cfg(test)]
            const ALL: &'static [Icon] = &[$(Icon::$name),+];
        }
    };
}

icons! {
    Search = "search",
    Settings = "settings",
    Mic = "mic",
    Laptop = "laptop",
    Lock = "lock",
    Update = "update",
    Check = "check",
    Chevron = "chevron",
    Close = "close",
    Filters = "filters",
    Clock = "clock",
    Chats = "chats",
    Pencil = "pencil",
    Stop = "stop",
    Eye = "eye",
    Info = "info",
    File = "file",
    Volume = "volume",
    Play = "play",
    Speed = "speed_gauge",
    Trash = "trash",
    Globe = "globe",
    Folder = "folder",
    Server = "database",
    Tool = "tool",
    Screen = "screen_share",
    Download = "download",
    Pause = "pause",
}

const WHOLE: Rect = Rect { min: pos2(0.0, 0.0), max: pos2(1.0, 1.0) };

/// The texture kept under `key`, made by `make` the first time.
fn kept(ctx: &Context, key: impl std::hash::Hash + std::fmt::Debug, make: impl FnOnce() -> Option<ColorImage>) -> Option<TextureHandle> {
    let id = Id::unique(("figaro-art", key));
    if let Some(t) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return Some(t);
    }
    let t = ctx.load_texture(format!("{:?}", id), make()?, TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    Some(t)
}

/// An SVG as white pixels: the colour it is shown in multiplies them.
fn raster(svg: &[u8], pixels: u32) -> Option<ColorImage> {
    let tree = usvg::Tree::from_data(svg, &usvg::Options::default()).ok()?;
    let mut map = tiny_skia::Pixmap::new(pixels, pixels)?;
    let scale = pixels as f32 / tree.size().width();
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut map.as_mut());
    Some(ColorImage::new([pixels as usize; 2], map.pixels().iter().map(|p| Color32::from_white_alpha(p.alpha())).collect()))
}

/// An icon with its middle on `c`, its pixels on the screen's.
pub fn icon(p: &Painter, what: Icon, c: Pos2, size: f32, ink: Color32) {
    turned(p, what, c, size, 0.0, ink);
}

pub fn turned(p: &Painter, what: Icon, c: Pos2, size: f32, turn: f32, ink: Color32) {
    let k = p.pixels_per_point();
    let pixels = (size * k).round().max(1.0);
    let Some(t) = kept(p.ctx(), (what, pixels as u32), || raster(what.svg(), pixels as u32)) else { return };
    let min = pos2((c.x * k - pixels / 2.0).round(), (c.y * k - pixels / 2.0).round());
    let mut mesh = egui::Mesh::with_texture(t.id());
    mesh.add_rect_with_uv(Rect::from_min_size(min / k, vec2(pixels, pixels) / k), WHOLE, ink);
    if turn != 0.0 {
        mesh.rotate(egui::emath::Rot2::from_angle(turn), c);
    }
    p.add(mesh);
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Logo {
    Claude,
    Codex,
    Ollama,
}

/// A provider's logo on a round plate.
pub fn logo(p: &Painter, what: Logo, c: Pos2, d: f32, dark: bool) {
    let png: &[u8] = match (what, dark) {
        (Logo::Claude, true) => include_bytes!("../../assets/providers/dark/claude-code.png"),
        (Logo::Claude, false) => include_bytes!("../../assets/providers/light/claude-code.png"),
        (Logo::Codex, true) => include_bytes!("../../assets/providers/dark/openai-codex.png"),
        (Logo::Codex, false) => include_bytes!("../../assets/providers/light/openai-codex.png"),
        (Logo::Ollama, true) => include_bytes!("../../assets/providers/dark/ollama.png"),
        (Logo::Ollama, false) => include_bytes!("../../assets/providers/light/ollama.png"),
    };
    let t = kept(p.ctx(), (what, dark), || {
        let img = image::load_from_memory(png).ok()?.to_rgba8();
        Some(ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw()))
    });
    p.circle_filled(c, d / 2.0, if dark { Color32::from_white_alpha(18) } else { Color32::from_black_alpha(14) });
    if let Some(t) = t {
        p.image(t.id(), Rect::from_center_size(c, vec2(d, d) * 0.72), WHOLE, Color32::WHITE);
    }
}

/// Figaro's face.
pub fn face(p: &Painter, c: Pos2, size: f32) {
    let n = (size * p.pixels_per_point()).round() as u32;
    if let Some(t) = kept(p.ctx(), ("face", n), || Some(ColorImage::from_rgba_unmultiplied([n as usize; 2], crate::logo::icon_image(n).as_raw()))) {
        p.image(t.id(), Rect::from_center_size(c, vec2(size, size)), WHOLE, Color32::WHITE);
    }
}

/// The system's own text font on a Mac, Inter elsewhere and for what the system's lacks.
pub fn fonts(ctx: &Context) {
    const INTER: &[u8] = include_bytes!("../../assets/fonts/InterVariable.ttf");
    let cut = |mut font: FontData, weight: f32, size: f32, hinted: bool| {
        font.tweak.coords = VariationCoords::new([(b"wght", weight), (b"opsz", size)]);
        if !hinted {
            font.tweak.hinting = Some(false);
        }
        Arc::new(font)
    };
    let system = if cfg!(target_os = "macos") { std::fs::read("/System/Library/Fonts/SFNS.ttf").ok() } else { None };
    let mut all = FontDefinitions::default();
    let rest = all.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    for (family, name, weight) in [(FontFamily::Proportional, "regular", 400.0), (FontFamily::Name("medium".into()), "medium", 510.0)] {
        let mut order = Vec::new();
        if let Some(bytes) = &system {
            all.font_data.insert(format!("system-{}", name), cut(FontData::from_owned(bytes.clone()), weight, 17.0, false));
            order.push(format!("system-{}", name));
        }
        all.font_data.insert(format!("inter-{}", name), cut(FontData::from_static(INTER), weight, 14.0, true));
        order.push(format!("inter-{}", name));
        order.extend(rest.iter().cloned());
        all.families.insert(family, order);
    }
    ctx.set_fonts(all);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_draws() {
        for i in Icon::ALL {
            let img = raster(i.svg(), 36).unwrap_or_else(|| panic!("{:?}", i));
            assert!(img.pixels.iter().any(|p| p.a() > 200), "{:?} is empty", i);
        }
    }
}
