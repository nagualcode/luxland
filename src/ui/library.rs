//! The preset, written in the sky, and the list behind it.

use super::Ctx;
use super::controls;
use super::paint::*;
use crate::params::KEYS;
use crate::params::LuxlandParamsParamId as P;
use crate::presets::{self, Preset};
use egui::{Align2, Rect, Sense, Ui, pos2, vec2};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use truce::prelude::*;
use truce_core::editor::PluginContextReadF32;

/// The factory presets as the host sees them (0..1), and which of them the
/// controls are set to. Comparing takes a while, so it is only done again
/// when a control has moved.
pub(crate) struct Shelf {
    values: Vec<Vec<(P, f32)>>,
    seen: u64,
    pub cur: Option<usize>,
    /// The last one that was current.
    pub last: Option<usize>,
}

impl Shelf {
    pub fn new(infos: &[ParamInfo]) -> Self {
        let norm = |id: P, plain: f64| {
            let raw: u32 = id.into();
            infos.iter().find(|i| i.id == raw).map_or(0.0, |i| i.range.normalize(plain) as f32)
        };
        let values = presets::library().iter().map(|p| KEYS.iter().zip(&p.values).map(|((_, id), v)| (*id, norm(*id, *v))).collect()).collect();
        Self { values, seen: 0, cur: None, last: None }
    }

    pub fn look(&mut self, ctx: &Ctx) {
        let sum = KEYS.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, (_, id)| (h ^ u64::from(ctx.get_param(*id).to_bits())).wrapping_mul(0x0100_0000_01b3));
        if sum == self.seen {
            return;
        }
        self.seen = sum;
        self.cur = self.values.iter().position(|p| p.iter().all(|(id, v)| (ctx.get_param(*id) - v).abs() < 2e-3));
        self.last = self.cur.or(self.last);
    }

    fn load(&self, ctx: &Ctx, i: usize) {
        for (id, v) in &self.values[i] {
            ctx.automate(*id, f64::from(*v));
        }
        silence(ctx);
    }
}

/// Another piano, or none: nothing rings on.
fn silence(ctx: &Ctx) {
    ctx.params().ui.preset_epoch.fetch_add(1, Ordering::Relaxed);
}

/// The shelf of this editor, up to date.
pub(crate) fn shelf(ui: &Ui, ctx: &Ctx) -> Arc<Mutex<Shelf>> {
    let id = egui::Id::new("luxland-shelf");
    let kept = ui.ctx().data(|d| d.get_temp::<Arc<Mutex<Shelf>>>(id));
    let shelf = kept.unwrap_or_else(|| {
        let s = Arc::new(Mutex::new(Shelf::new(&ctx.params().param_infos())));
        ui.ctx().data_mut(|d| d.insert_temp(id, s.clone()));
        s
    });
    if let Ok(mut s) = shelf.lock() {
        s.look(ctx);
    }
    shelf
}

pub(crate) fn open_id() -> egui::Id {
    egui::Id::new("luxland-presets-open")
}

pub(crate) fn is_open(ui: &Ui) -> bool {
    #[cfg(test)]
    if super::tests::OPEN.load(Ordering::Relaxed) {
        return true;
    }
    ui.ctx().data(|d| d.get_temp(open_id())).unwrap_or(false)
}

pub(crate) fn header(ui: &mut Ui, ctx: &Ctx, k: Look, r: Rect, shelf: &mut Shelf) {
    let h = k.h;
    let cy = r.center().y;
    let tall = r.height();
    let edge = (22.0 * k.s).min(0.04 * r.width());
    // Right side first: what is left goes to the name and the presets.
    let mut right = r.right() - edge;
    {
        let font = k.light(15.0);
        let w = width_of(ui.painter(), "Panic", font.clone());
        let b = Rect::from_min_max(pos2(right - w - 8.0, r.top()), pos2(right + 8.0, r.bottom()));
        let resp = ui.interact(b, ui.id().with("panic"), Sense::click());
        if resp.clicked() {
            silence(ctx);
        }
        let hot = resp.hovered() || resp.is_pointer_button_down_on();
        text(ui.painter(), k, pos2(right, cy), Align2::RIGHT_CENTER, "Panic", font, if hot { h.sun } else { h.sky_dim }, w + 4.0);
        right -= w + 12.0;
    }
    {
        let side = (34.0 * k.s).max(32.0);
        let b = Rect::from_min_max(pos2(right - side, r.top()), pos2(right, r.bottom()));
        controls::hour(ui, ctx, k, b);
        right = b.left();
    }
    let mut left = r.left() + edge;
    let font = k.light(19.0);
    if right - left - width_of(ui.painter(), "Luxland", font.clone()) > 250.0 {
        left = text(ui.painter(), k, pos2(left, cy), Align2::LEFT_CENTER, "Luxland", font, h.sky_dim, 300.0).right() + 14.0;
    } else {
        left -= 10.0;
    }

    // Presets: back, name, on.
    let lib = presets::library();
    let side = (30.0 * k.s).max(30.0);
    let w = (right - left).min(300.0 * k.s + 2.0 * side);
    // Centred in the window when the neighbours allow it.
    let x0 = (r.center().x - 0.5 * w).clamp(left, (right - w).max(left));
    let open = is_open(ui);
    for (key, x, by, dir) in [("prev", x0, lib.len().max(1) - 1, -1.0), ("next", x0 + w - side, 1, 1.0)] {
        let b = Rect::from_min_size(pos2(x, r.top()), vec2(side, tall));
        let resp = ui.interact(b, ui.id().with(key), Sense::click());
        if resp.clicked() && !lib.is_empty() {
            shelf.load(ctx, shelf.last.map_or(0, |c| (c + by) % lib.len()));
            shelf.look(ctx);
        }
        chevron(ui.painter(), b.center(), dir, 5.0 * k.s.max(1.0), 1.6, if resp.hovered() { h.sky_ink } else { h.sky_dim });
    }
    let line_box = Rect::from_min_max(pos2(x0 + side, r.top()), pos2(x0 + w - side, r.bottom()));
    let resp = ui.interact(line_box, ui.id().with("presets"), Sense::click());
    if resp.clicked() {
        ui.ctx().data_mut(|d| d.insert_temp(open_id(), !open));
    }
    let title = shelf.last.map_or("Elsewhere", |i| lib[i].name.as_str());
    let col = if resp.hovered() || open { h.sun } else { h.sky_ink };
    let room = line_box.width() - 12.0;
    let t = text(ui.painter(), k, pos2(line_box.center().x, cy), Align2::CENTER_CENTER, title, fit(ui.painter(), title, k.medium(17.0), room), col, room);
    if shelf.cur.is_none() && shelf.last.is_some() {
        // Not quite as it was: a dot.
        ui.painter().circle_filled(pos2(t.right() + 6.0, t.top() + 0.34 * t.height()), 2.0, h.sun);
    }
}

/// The preset list, below the header.
pub(crate) fn browser(ui: &mut Ui, ctx: &Ctx, k: Look, below: Rect, shelf: &mut Shelf) {
    let h = k.h;
    let lib: &[Preset] = presets::library();
    // Register the veil first: widgets added later win the click.
    let veil = ui.interact(below, ui.id().with("veil"), Sense::click_and_drag());
    let mut close = veil.clicked();
    let mut cats: Vec<&str> = Vec::new();
    for p in lib {
        if !cats.contains(&p.category.as_str()) {
            cats.push(&p.category);
        }
    }
    let edge = (22.0 * k.s).min(0.04 * below.width());
    let row = (27.0 * k.s).max(26.0);
    let head = (32.0 * k.s).max(28.0);
    let tip_h = (44.0 * k.s).max(36.0);
    let inner = below.shrink2(vec2(edge, 0.0));
    let cols = (inner.width() / (165.0 * k.s.max(1.0))).floor().clamp(1.0, cats.len().max(1) as f32) as usize;
    // Each category goes to the shortest column so far.
    let mut tall = vec![0.0f32; cols];
    let mut place = Vec::new();
    for c in &cats {
        let i = (0..cols).min_by(|a, b| tall[*a].total_cmp(&tall[*b])).unwrap_or(0);
        place.push((i, tall[i]));
        tall[i] += head + row * lib.iter().filter(|p| p.category == *c).count() as f32 + 14.0 * k.s;
    }
    let content = tall.iter().copied().fold(0.0, f32::max);
    let cw = (inner.width() / cols as f32).min(230.0 * k.s);
    let wide = cw * cols as f32;
    let area = Rect::from_min_max(pos2(inner.center().x - 0.5 * wide, below.top() + 8.0), pos2(inner.center().x + 0.5 * wide, below.bottom() - tip_h));
    let mut tip = shelf.last.map_or("", |i| lib[i].comment.as_str());
    ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
        ui.set_clip_rect(area);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let (space, back) = ui.allocate_exact_size(vec2(area.width(), content.max(area.height() - 2.0)), Sense::click());
            close |= back.clicked();
            let drop = (0.35 * (area.height() - content)).max(0.0);
            let kk = Look { safe: area.expand(4000.0), ..k };
            for (cat, (col, y)) in cats.iter().zip(&place) {
                let o = space.min + vec2(*col as f32 * cw, *y + drop);
                text(ui.painter(), kk, o + vec2(4.0, 0.5 * head), Align2::LEFT_CENTER, cat, k.light(13.5), h.sky_dim, cw - 10.0);
                for (r, (i, p)) in lib.iter().enumerate().filter(|(_, p)| p.category == *cat).enumerate() {
                    let b = Rect::from_min_size(o + vec2(0.0, head + r as f32 * row), vec2(cw - 6.0, row));
                    let resp = ui.interact(b, ui.id().with(("preset", i)), Sense::click());
                    let col = if shelf.cur == Some(i) {
                        h.sun
                    } else if resp.hovered() {
                        h.sky_ink
                    } else {
                        mix(h.sky_ink, h.sky, 0.12)
                    };
                    let font = if resp.hovered() || shelf.cur == Some(i) { k.medium(16.0) } else { k.light(16.0) };
                    let room = b.width() - 6.0;
                    text(ui.painter(), kk, pos2(b.left() + 4.0, b.center().y), Align2::LEFT_CENTER, &p.name, fit(ui.painter(), &p.name, font, room), col, room);
                    if resp.hovered() {
                        tip = &p.comment;
                    }
                    if resp.clicked() {
                        shelf.load(ctx, i);
                        shelf.look(ctx);
                        close = true;
                    }
                }
            }
        });
    });
    let mut job = egui::text::LayoutJob::simple(tip.to_owned(), k.light(14.0), h.sky_dim, inner.width());
    job.halign = egui::Align::Center;
    job.wrap.max_rows = 2;
    job.wrap.overflow_character = Some('…');
    let pt = ui.painter();
    let galley = pt.layout_job(job);
    pt.galley(pos2(below.center().x, below.bottom() - 0.5 * (tip_h + galley.size().y)), galley, h.sky_dim);
    if close {
        ui.ctx().data_mut(|d| d.insert_temp(open_id(), false));
    }
}
