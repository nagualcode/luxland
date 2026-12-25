//! Paint: the three hours, the lettering, and the few shapes there are.

use egui::{Align2, Color32, FontFamily, FontId, Painter, Pos2, Rect, Shape, Stroke, vec2};
use std::sync::Arc;

/// A subset of Outfit (assets/font/Outfit-OFL.txt).
const LIGHT: &[u8] = include_bytes!("../../assets/font/Outfit-Light.ttf");
const MEDIUM: &[u8] = include_bytes!("../../assets/font/Outfit-Medium.ttf");
const FACES: [(&str, &[u8]); 2] = [("luxland-light", LIGHT), ("luxland-medium", MEDIUM)];

const fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

/// What the light is like.
pub struct Hour {
    pub sky: Color32,
    /// Lettering in the sky, and the same a step back.
    pub sky_ink: Color32,
    pub sky_dim: Color32,
    /// The furthest hill, one on the way, and the nearest.
    pub far: Color32,
    pub mid: Color32,
    pub near: Color32,
    pub ground: Color32,
    pub ink: Color32,
    pub dim: Color32,
    /// The path a sun has not taken.
    pub faint: Color32,
    pub sun: Color32,
    /// A ridge with a note on it.
    pub lit: Color32,
}

pub const HOURS: [Hour; 3] = [
    // Day.
    Hour {
        sky: rgb(0xF6F1E7),
        sky_ink: rgb(0x1C352F),
        sky_dim: rgb(0x5D7069),
        far: rgb(0xE3E7DB),
        mid: rgb(0x8FAF9F),
        near: rgb(0x2C5349),
        ground: rgb(0x1C352F),
        ink: rgb(0xF6F1E7),
        dim: rgb(0xBCCBC1),
        faint: rgb(0x47645B),
        sun: rgb(0xF0643C),
        lit: rgb(0xFFD36B),
    },
    // Dusk.
    Hour {
        sky: rgb(0xF7CDA8),
        sky_ink: rgb(0x3A1B3C),
        sky_dim: rgb(0x7C4A58),
        far: rgb(0xEFB096),
        mid: rgb(0xB0637A),
        near: rgb(0x4B2650),
        ground: rgb(0x2C1734),
        ink: rgb(0xFCE9D8),
        dim: rgb(0xD3B3B8),
        faint: rgb(0x66425F),
        sun: rgb(0xEE4B3E),
        lit: rgb(0xFFDF9B),
    },
    // Night.
    Hour {
        sky: rgb(0x0C1322),
        sky_ink: rgb(0xE4EBF5),
        sky_dim: rgb(0x8C9BB4),
        far: rgb(0x16213A),
        mid: rgb(0x1B2C4B),
        near: rgb(0x0E182B),
        ground: rgb(0x080D18),
        ink: rgb(0xE4EBF5),
        dim: rgb(0x9FADC4),
        faint: rgb(0x2C3A55),
        sun: rgb(0xF4EFD9),
        lit: rgb(0x9FD0FF),
    },
];

/// Sizes and colours every drawing needs.
#[derive(Clone, Copy)]
pub struct Look {
    /// The whole window: lettering is kept inside it.
    pub safe: Rect,
    /// Size of the controls, 1 = as drawn.
    pub s: f32,
    pub h: &'static Hour,
    /// The lettering is loaded.
    pub letters: bool,
}

impl Look {
    fn font(&self, face: usize, size: f32) -> FontId {
        let size = (size * self.s).max(12.0);
        if self.letters { FontId::new(size, FontFamily::Name(FACES[face].0.into())) } else { FontId::proportional(0.92 * size) }
    }
    pub fn light(&self, size: f32) -> FontId {
        self.font(0, size)
    }
    pub fn medium(&self, size: f32) -> FontId {
        self.font(1, size)
    }
}

/// Load the lettering once; it is there from the next pass on.
pub fn load_letters(ctx: &egui::Context) -> bool {
    let family = FontFamily::Name(FACES[0].0.into());
    if ctx.fonts(|f| f.definitions().families.contains_key(&family)) {
        return true;
    }
    let id = egui::Id::new("luxland-font");
    if !ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false) {
        let mut defs = ctx.fonts(|f| f.definitions().clone());
        for (name, data) in FACES {
            defs.font_data.insert(name.into(), Arc::new(egui::FontData::from_static(data)));
            // Whatever the subset lacks comes from the standard faces.
            let mut chain = vec![name.to_owned()];
            chain.extend(defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default());
            defs.families.insert(FontFamily::Name(name.into()), chain);
        }
        ctx.set_fonts(defs);
        ctx.data_mut(|d| d.insert_temp(id, true));
        // Lay this very frame out again with the face in place.
        ctx.request_discard("lettering");
    }
    false
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

pub fn fade(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (255.0 * a.clamp(0.0, 1.0)) as u8)
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Text no wider than `room` (cut with an ellipsis), pushed inside the
/// window. Returns its rectangle.
pub fn text(pt: &Painter, k: Look, at: Pos2, align: Align2, s: &str, font: FontId, col: Color32, room: f32) -> Rect {
    let mut job = egui::text::LayoutJob::simple_singleline(s.to_owned(), font, col);
    job.wrap.max_width = room.max(8.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    let g = pt.layout_job(job);
    let mut r = align.anchor_size(at, g.size());
    let safe = k.safe.shrink(2.0);
    r = r.translate(vec2((safe.left() - r.left()).max(0.0) + (safe.right() - r.right()).min(0.0), (safe.top() - r.top()).max(0.0) + (safe.bottom() - r.bottom()).min(0.0)));
    pt.galley(r.min, g, col);
    r
}

pub fn width_of(pt: &Painter, s: &str, font: FontId) -> f32 {
    pt.layout_no_wrap(s.to_owned(), font, Color32::WHITE).size().x
}

/// The same lettering, smaller if the words would not fit otherwise.
pub fn fit(pt: &Painter, s: &str, font: FontId, room: f32) -> FontId {
    let w = width_of(pt, s, font.clone());
    if w <= room { font } else { FontId { size: (font.size * room / w).floor().max(11.0), ..font } }
}

/// A drawn line.
pub fn line(pt: &Painter, pts: Vec<Pos2>, w: f32, col: Color32) {
    pt.add(Shape::line(pts, Stroke::new(w, col)));
}

/// `n` + 1 points of a curve given over 0..1.
pub fn curve(n: usize, f: impl Fn(f32) -> Pos2) -> Vec<Pos2> {
    (0..=n).map(|i| f(i as f32 / n as f32)).collect()
}

pub fn chevron(pt: &Painter, c: Pos2, dir: f32, r: f32, w: f32, col: Color32) {
    line(pt, vec![c + vec2(-0.5 * dir * r, -r), c + vec2(0.5 * dir * r, 0.0), c + vec2(-0.5 * dir * r, r)], w, col);
}
