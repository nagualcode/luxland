//! The plan: what stands on the ground, and where, in a window of any size.

use crate::params::LuxlandParamsParamId as P;
use egui::{Rect, pos2, vec2};

/// One sun: what it sets, and where on its way it is at rest (`None`: it
/// rises from nothing).
pub struct Item {
    pub id: P,
    pub name: &'static str,
    pub noon: Option<f32>,
}

const fn item(id: P, name: &'static str, noon: Option<f32>) -> Item {
    Item { id, name, noon }
}

pub const COUNT: usize = 9;

/// What one reaches for.
pub const FRONT: [Item; COUNT] = [
    item(P::Body, "Body", Some(0.5)),
    item(P::Bright, "Bright", Some(0.5)),
    item(P::Punch, "Punch", Some(0.5)),
    item(P::Release, "Release", Some(0.5)),
    item(P::Chorus, "Chorus", None),
    item(P::Phaser, "Phaser", None),
    item(P::Tremolo, "Tremolo", None),
    item(P::Space, "Space", None),
    item(P::Volume, "Volume", None),
];

/// What goes with it, one under each: behind the dots.
pub const BACK: [Item; COUNT] = [
    item(P::Lamp, "Lamp", None),
    item(P::Stretch, "Stretch", Some(0.5)),
    item(P::Touch, "Touch", Some(0.5)),
    item(P::BendRange, "Bend", None),
    item(P::ChorusRate, "Rate", None),
    item(P::PhaserRate, "Rate", None),
    item(P::TremoloRate, "Rate", None),
    item(P::Decay, "Decay", None),
    item(P::A4, "Pitch", Some(0.5)),
];

pub struct Plan {
    pub header: Rect,
    /// Sky and hills. The sky goes on behind the header.
    pub land: Rect,
    /// Who lives here, and with whom.
    pub names: Rect,
    pub cells: Vec<(&'static Item, Rect)>,
    pub s: f32,
}

const HEADER: f32 = 46.0;
const NAMES: f32 = 54.0;
pub const CELL_W: f32 = 82.0;
pub const CELL_H: f32 = 72.0;
/// A cell is never smaller than a finger.
pub const MIN_CELL: f32 = 48.0;
const MARGIN: f32 = 22.0;

/// `more`: the second row is wanted.
pub fn plan(win: Rect, more: bool) -> Plan {
    let (w, h) = (win.width(), win.height());
    // As large as the window is large, whatever its shape; the header has to
    // get along with the width, the ground with the height.
    let s = (w * h / (960.0 * 560.0)).sqrt().min(w / 430.0).min(h / 330.0).clamp(0.82, 1.7);
    let header = Rect::from_min_size(win.min, vec2(w, (HEADER * s).min(0.14 * h).max(38.0)));
    let names_h = (NAMES * s).min(0.15 * h).max(42.0);
    let margin = (MARGIN * s).min(0.04 * w);
    let inner = w - 2.0 * margin;
    // Nine in a line, or five and four, or three times three.
    let across = [9usize, 5, 3].into_iter().find(|n| inner / *n as f32 >= (0.86 * CELL_W * s).max(MIN_CELL)).unwrap_or(3);
    let lines = COUNT.div_ceil(across);
    let room = h - header.height() - names_h - 0.5 * margin;
    // The land is what it is all about: it keeps a good third of the window
    // before the second row may stand next to the first.
    let tall = CELL_H * s;
    let least = (0.36 * h).max(110.0);
    let both = more && room - 2.0 * lines as f32 * tall >= least;
    let rows = if both { 2 * lines } else { lines };
    let cell_h = tall.min((room - 0.24 * h) / rows as f32).max(MIN_CELL.min((room - 40.0).max(20.0) / rows as f32));
    let ground = names_h + rows as f32 * cell_h + 0.5 * margin;
    let land = Rect::from_min_max(win.min, pos2(win.right(), win.bottom() - ground));
    let names = Rect::from_min_size(pos2(win.left() + margin, land.bottom()), vec2(inner, names_h));
    let mut cells = Vec::with_capacity(2 * COUNT);
    // Wide windows: no wider than a hand likes to travel.
    let wide = (inner / across as f32).min(1.35 * CELL_W * s);
    let mut lay = |items: &'static [Item; COUNT], from: usize, step: usize| {
        for (i, it) in items.iter().enumerate() {
            let (line, place) = (i / across, i % across);
            let here = if line == lines - 1 { COUNT - line * across } else { across };
            let x0 = win.center().x - 0.5 * here as f32 * wide;
            let at = pos2(x0 + place as f32 * wide, names.bottom() + (from + line * step) as f32 * cell_h);
            cells.push((it, Rect::from_min_size(at, vec2(wide, cell_h))));
        }
    };
    if both {
        lay(&FRONT, 0, 2);
        lay(&BACK, 1, 2);
    } else {
        lay(if more { &BACK } else { &FRONT }, 0, 1);
    }
    Plan { header, land, names, cells, s }
}
