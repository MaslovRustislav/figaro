//! A picture of the window drawn in memory: no window opens and the screen is not touched.
use eframe::egui::{self, epaint::Primitive, ColorImage, ImageData, TextureId};
use std::collections::HashMap;

pub struct Picture {
    pub w: usize,
    pub h: usize,
    /// Premultiplied, as egui blends.
    px: Vec<[f32; 4]>,
}

fn sample(t: &ColorImage, u: f32, v: f32) -> [f32; 4] {
    let [w, h] = t.size;
    let (x, y) = ((u * w as f32 - 0.5).clamp(0.0, (w - 1) as f32), (v * h as f32 - 0.5).clamp(0.0, (h - 1) as f32));
    let (x0, y0) = (x as usize, y as usize);
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let at = |x: usize, y: usize| t.pixels[y.min(h - 1) * w + x.min(w - 1)].to_array();
    let (a, b, c, d) = (at(x0, y0), at(x0 + 1, y0), at(x0, y0 + 1), at(x0 + 1, y0 + 1));
    std::array::from_fn(|i| ((a[i] as f32 * (1.0 - fx) + b[i] as f32 * fx) * (1.0 - fy) + (c[i] as f32 * (1.0 - fx) + d[i] as f32 * fx) * fy) / 255.0)
}

/// Runs `ui` a few times, so that what is laid out on the second pass is in its place, and draws the last.
pub fn draw(size: egui::Vec2, scale: f32, setup: impl FnOnce(&egui::Context), mut ui: impl FnMut(&mut egui::Ui)) -> Picture {
    let ctx = egui::Context::default();
    setup(&ctx);
    let mut textures: HashMap<TextureId, ColorImage> = HashMap::new();
    let mut last = None;
    for pass in 0..4 {
        let mut input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)), time: Some(pass as f64), ..Default::default() };
        input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(scale);
        let out = ctx.run_ui(input, &mut ui);
        for (id, deltas) in &out.textures_delta.set {
            for d in deltas {
                let ImageData::Color(img) = &d.image;
                match (d.pos, textures.get_mut(id)) {
                    (Some([x, y]), Some(t)) => {
                        for row in 0..img.size[1] {
                            let to = (y + row) * t.size[0] + x;
                            t.pixels[to..to + img.size[0]].copy_from_slice(&img.pixels[row * img.size[0]..][..img.size[0]]);
                        }
                    }
                    _ => {
                        textures.insert(*id, (**img).clone());
                    }
                }
            }
        }
        last = Some(out.shapes);
    }
    let (w, h) = ((size.x * scale) as usize, (size.y * scale) as usize);
    let mut pic = Picture { w, h, px: vec![[0.0, 0.0, 0.0, 1.0]; w * h] };
    for job in ctx.tessellate(last.unwrap_or_default(), scale) {
        let Primitive::Mesh(mesh) = job.primitive else { continue };
        let Some(texture) = textures.get(&mesh.texture_id) else { continue };
        let clip = job.clip_rect * scale;
        for t in mesh.indices.chunks_exact(3) {
            pic.triangle([0, 1, 2].map(|k| &mesh.vertices[t[k] as usize]), scale, clip, texture);
        }
    }
    pic
}

impl Picture {
    fn triangle(&mut self, v: [&egui::epaint::Vertex; 3], scale: f32, clip: egui::Rect, texture: &ColorImage) {
        let [a, b, c] = v.map(|v| v.pos * scale);
        let cross = |a: egui::Pos2, b: egui::Pos2, p: egui::Pos2| (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
        let area = cross(a, b, c);
        if area.abs() < 1e-6 {
            return;
        }
        // an edge two triangles share belongs to one of them
        let owns = |a: egui::Pos2, b: egui::Pos2| {
            let (dx, dy) = ((b.x - a.x) * area.signum(), (b.y - a.y) * area.signum());
            dy < 0.0 || (dy == 0.0 && dx > 0.0)
        };
        let owned = [owns(b, c), owns(c, a), owns(a, b)];
        let span = |lo: f32, hi: f32, most: usize| (lo.max(0.0).floor() as usize, (hi.max(0.0).ceil() as usize).min(most));
        let (x0, x1) = span(a.x.min(b.x).min(c.x).max(clip.left()), a.x.max(b.x).max(c.x).min(clip.right()), self.w);
        let (y0, y1) = span(a.y.min(b.y).min(c.y).max(clip.top()), a.y.max(b.y).max(c.y).min(clip.bottom()), self.h);
        let ink = v.map(|v| v.color.to_array().map(|c| c as f32 / 255.0));
        for y in y0..y1 {
            for x in x0..x1 {
                let p = egui::pos2(x as f32 + 0.5, y as f32 + 0.5);
                if !clip.contains(p) {
                    continue;
                }
                let k = [cross(b, c, p) / area, cross(c, a, p) / area, cross(a, b, p) / area];
                if (0..3).any(|i| k[i] < 0.0 || (k[i] == 0.0 && !owned[i])) {
                    continue;
                }
                let mix = |f: &dyn Fn(usize) -> f32| k[0] * f(0) + k[1] * f(1) + k[2] * f(2);
                let t = sample(texture, mix(&|i| v[i].uv.x), mix(&|i| v[i].uv.y));
                let src: [f32; 4] = std::array::from_fn(|ch| t[ch] * mix(&|i| ink[i][ch]));
                let dst = &mut self.px[y * self.w + x];
                for ch in 0..4 {
                    dst[ch] = src[ch] + dst[ch] * (1.0 - src[3]);
                }
            }
        }
    }

    pub fn image(&self) -> image::RgbaImage {
        image::RgbaImage::from_fn(self.w as u32, self.h as u32, |x, y| {
            let p = self.px[y as usize * self.w + x as usize];
            image::Rgba([p[0], p[1], p[2], 1.0].map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8))
        })
    }
}
