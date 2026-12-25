//! What one can take hold of.
//!
//! Every control is a sun on its way across: up and to the right for more,
//! Shift for small steps, a double click for where it was. Its name gives
//! way to its value while a hand is near. The two residents are written out,
//! and the balance between them is a line from one name to the other.

use super::Ctx;
use super::paint::*;
use super::plan::Item;
use crate::dsp::atlas::TONES;
use crate::params::LuxlandParamsParamId as P;
use crate::params::NAMES;
use egui::{Align2, Pos2, Rect, Response, Sense, Ui, Vec2, pos2, vec2};
use std::f32::consts::PI;
use truce::prelude::*;
use truce_core::editor::PluginContextReadF32;

pub fn enum_index(ctx: &Ctx, id: P, count: usize) -> usize {
    ((ctx.get_param(id) * (count - 1) as f32).round() as usize).min(count - 1)
}

pub fn set_enum(ctx: &Ctx, id: P, idx: usize, count: usize) {
    ctx.automate(id, idx as f64 / (count - 1) as f64);
}

fn default_norm(ctx: &Ctx, id: P) -> f64 {
    let raw: u32 = id.into();
    ctx.params().param_infos().into_iter().find(|i| i.id == raw).map_or(0.0, |i| i.range.normalize(i.default_plain))
}

/// How far the pointer has moved. Taking hold needs a few points of travel
/// before it counts as a drag: they are not lost.
fn moved(ui: &Ui, resp: &Response) -> Vec2 {
    if resp.drag_started() { ui.input(|i| i.pointer.press_origin().zip(i.pointer.latest_pos())).map_or(Vec2::ZERO, |(a, b)| b - a) } else { resp.drag_delta() }
}

/// A drag edits `id`: `full` points from one end to the other.
fn drag_param(ui: &Ui, ctx: &Ctx, resp: &Response, id: P, along: Vec2, full: f32) {
    let raw_id = resp.id.with("raw");
    if resp.drag_started() {
        ctx.begin_edit(id);
        ui.ctx().data_mut(|d| d.insert_temp(raw_id, ctx.get_param(id)));
    }
    if resp.dragged() {
        let full = if ui.input(|i| i.modifiers.shift) { 6.0 * full } else { full };
        let raw: f32 = ui.ctx().data(|d| d.get_temp(raw_id)).unwrap_or_else(|| ctx.get_param(id));
        let d = moved(ui, resp);
        let raw = (raw + (d.x * along.x - d.y * along.y) / full).clamp(0.0, 1.0);
        ui.ctx().data_mut(|d| d.insert_temp(raw_id, raw));
        ctx.set_param(id, f64::from(raw));
    }
    if resp.drag_stopped() {
        ctx.end_edit(id);
    }
    if resp.double_clicked() {
        ctx.automate(id, default_norm(ctx, id));
    }
}

/// Rates that have nothing to set the pace of.
fn idle(ctx: &Ctx, id: P) -> bool {
    let same = |p: P| u32::from(p) == u32::from(id);
    let off = |p: P| ctx.get_param(p) < 0.004;
    same(P::ChorusRate) && off(P::Chorus) || same(P::PhaserRate) && off(P::Phaser) || same(P::TremoloRate) && off(P::Tremolo) || same(P::Decay) && off(P::Space)
}

pub fn sun(ui: &Ui, ctx: &Ctx, k: Look, item: &Item, cell: Rect) {
    let h = k.h;
    let resp = ui.interact(cell, ui.id().with(("sun", u32::from(item.id))), Sense::click_and_drag());
    drag_param(ui, ctx, &resp, item.id, vec2(0.6, 1.0), 180.0);
    let hot = resp.hovered() || resp.dragged();
    let off = idle(ctx, item.id);
    let v = ctx.get_param(item.id);
    let pt = ui.painter();
    let name = (15.0 * k.s).max(13.0);
    // Path and name stay together in the middle of the cell.
    let rx = (27.0 * k.s).min(0.36 * cell.width());
    let ry = (0.70 * rx).min(cell.height() - name - 16.0).max(6.0);
    let tall = ry + 9.0 * k.s + name;
    let base = pos2(cell.center().x, cell.center().y - 0.5 * tall + ry + 2.0 * k.s);
    let at = |u: f32| base + vec2(-rx * (PI * u).cos(), -ry * (PI * u).sin());
    let w = (1.6 * k.s).clamp(1.3, 2.6);
    line(pt, curve(40, at), w, h.faint);
    let from = item.noon.unwrap_or(0.0);
    if (v - from).abs() > 0.004 && !off {
        line(pt, curve(32, |u| at(lerp(from, v, u))), w, if hot { h.ink } else { h.dim });
    }
    if item.noon.is_some() {
        // Noon has a mark: that is how it was measured.
        let c = at(0.5) - vec2(0.0, 4.5 * k.s);
        pt.circle_filled(c, 0.7 * w, if (v - 0.5).abs() < 0.004 { h.dim } else { h.faint });
    }
    let r = (5.2 * k.s).clamp(4.6, 9.0) * if hot { 1.25 } else { 1.0 };
    pt.circle_filled(at(v), r, if off { h.faint } else { h.sun });
    let label = pos2(cell.center().x, base.y + 7.0 * k.s);
    let room = cell.width() - 4.0;
    if hot {
        let value = ctx.format_param(item.id);
        text(pt, k, label, Align2::CENTER_TOP, &value, fit(pt, &value, k.medium(15.0), room), h.ink, room);
    } else {
        text(pt, k, label, Align2::CENTER_TOP, item.name, fit(pt, item.name, k.light(15.0), room), if off { mix(h.dim, h.ground, 0.4) } else { h.dim }, room);
    }
}

// ---------------------------------------------------------------------------
// Who lives here
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Who {
    First,
    Second,
}

fn choosing_id() -> egui::Id {
    egui::Id::new("luxland-choosing")
}

/// The list of residents is open, for this one of the two.
pub fn choosing(ui: &Ui) -> Option<Who> {
    #[cfg(test)]
    if super::tests::CHOOSING.load(std::sync::atomic::Ordering::Relaxed) {
        return Some(Who::First);
    }
    ui.ctx().data(|d| d.get_temp::<Option<Who>>(choosing_id())).flatten()
}

fn choose(ui: &Ui, who: Option<Who>) {
    ui.ctx().data_mut(|d| d.insert_temp(choosing_id(), who));
}

fn drawer_id() -> egui::Id {
    egui::Id::new("luxland-more")
}

/// The second row is out.
pub fn drawer(ui: &Ui) -> bool {
    #[cfg(test)]
    if super::tests::MORE.load(std::sync::atomic::Ordering::Relaxed) {
        return true;
    }
    ui.ctx().data(|d| d.get_temp(drawer_id())).unwrap_or(false)
}

/// The line of names, the dots for the second row, and the list if one of
/// the two is being chosen.
pub fn names(ui: &mut Ui, ctx: &Ctx, k: Look, r: Rect, below: Rect) {
    let h = k.h;
    let tone = enum_index(ctx, P::Tone, TONES);
    let second = enum_index(ctx, P::Second, TONES + 1).checked_sub(1);
    let open = choosing(ui);
    let cy = r.center().y + 0.04 * r.height();
    // The dots keep to the right, and leave as much room on the left.
    let side = (44.0 * k.s).max(40.0);
    {
        let b = Rect::from_min_max(pos2(r.right() - side, r.top()), r.max);
        let resp = ui.interact(b, ui.id().with("more"), Sense::click());
        let more = drawer(ui);
        if resp.clicked() {
            ui.ctx().data_mut(|d| d.insert_temp(drawer_id(), !more));
            choose(ui, None);
        }
        let col = if resp.hovered() || more { h.ink } else { h.dim };
        for i in 0..3 {
            let d = (i as f32 - 1.0) * 7.0 * k.s;
            ui.painter().circle_filled(pos2(b.right() - 12.0 * k.s, cy) + if more { vec2(0.0, d) } else { vec2(d, 0.0) }, 1.7 * k.s, col);
        }
    }
    let inner = r.shrink2(vec2(side + 4.0, 0.0));
    let line_w = (0.16 * inner.width()).clamp(44.0, 130.0 * k.s);
    let gap = 14.0 * k.s;
    let most = 0.5 * (inner.width() - if second.is_some() { line_w } else { 40.0 * k.s }) - gap;
    let write = |s: &str| fit(ui.painter(), s, k.light(25.0), most);
    let a = NAMES[tone];
    let fa = write(a);
    let wa = width_of(ui.painter(), a, fa.clone());
    let b = second.map_or("+", |t| NAMES[t]);
    let fb = if second.is_some() { write(b) } else { k.light(25.0) };
    let wb = width_of(ui.painter(), b, fb.clone());
    let mid = if second.is_some() { line_w + 2.0 * gap } else { gap };
    let x0 = inner.center().x - 0.5 * (wa + mid + wb);
    let boxes = [
        (Who::First, Rect::from_min_max(pos2(x0 - gap, r.top()), pos2(x0 + wa + 0.5 * gap, r.bottom())), a, fa),
        (Who::Second, Rect::from_min_max(pos2(x0 + wa + mid - 0.5 * gap, r.top()), pos2(x0 + wa + mid + wb + gap, r.bottom())), b, fb),
    ];
    for (who, b, s, font) in boxes {
        let resp = ui.interact(b, ui.id().with(("who", who == Who::First)), Sense::click());
        if resp.clicked() {
            choose(ui, if open == Some(who) { None } else { Some(who) });
        }
        let x = if who == Who::First { b.left() + gap } else { b.left() + 0.5 * gap };
        let plus = who == Who::Second && second.is_none();
        let col = if resp.hovered() || open == Some(who) {
            h.lit
        } else if plus {
            h.dim
        } else {
            h.ink
        };
        text(ui.painter(), k, pos2(x, cy), Align2::LEFT_CENTER, s, font, col, b.width());
    }
    if second.is_some() {
        // From one to the other: how much of the second.
        let (from, to) = (pos2(x0 + wa + gap, cy + 2.0 * k.s), pos2(x0 + wa + gap + line_w, cy + 2.0 * k.s));
        let hold = Rect::from_min_max(pos2(from.x - 2.0, r.top()), pos2(to.x + 2.0, r.bottom()));
        let resp = ui.interact(hold, ui.id().with("blend"), Sense::click_and_drag());
        drag_param(ui, ctx, &resp, P::Blend, vec2(1.0, 0.5), line_w);
        let hot = resp.hovered() || resp.dragged();
        let v = ctx.get_param(P::Blend);
        let w = (1.6 * k.s).clamp(1.3, 2.6);
        line(ui.painter(), vec![from, to], w, h.faint);
        let c = pos2(lerp(from.x, to.x, v), from.y);
        line(ui.painter(), vec![from, c], w, if hot { h.ink } else { h.dim });
        ui.painter().circle_filled(c, (5.2 * k.s).clamp(4.6, 9.0) * if hot { 1.25 } else { 1.0 }, h.sun);
    }
    if let Some(who) = open {
        list(ui, ctx, k, below, who, if who == Who::First { Some(tone) } else { second });
    }
}

/// All of them, on the ground where the suns were.
fn list(ui: &mut Ui, ctx: &Ctx, k: Look, r: Rect, who: Who, cur: Option<usize>) {
    let h = k.h;
    let back = ui.interact(r, ui.id().with("list"), Sense::click_and_drag());
    if back.clicked() {
        choose(ui, None);
    }
    let r = r.shrink2(vec2((22.0 * k.s).min(0.04 * r.width()), 0.0));
    let n = TONES + usize::from(who == Who::Second);
    // The columns that leave each name the most room.
    let widest = NAMES.iter().map(|s| width_of(ui.painter(), s, k.light(15.5))).fold(0.0, f32::max);
    let across = [8usize, 6, 4, 3, 2].into_iter().find(|c| r.width() / *c as f32 >= widest + 10.0).unwrap_or(2);
    let lines = n.div_ceil(across);
    let tall = ((r.height() - 6.0) / lines as f32).min(44.0 * k.s);
    let wide = (r.width() / across as f32).min(190.0 * k.s);
    let left = r.center().x - 0.5 * wide * across as f32;
    let top = r.top() + 0.42 * (r.height() - tall * lines as f32);
    for i in 0..n {
        let b = Rect::from_min_size(pos2(left + (i % across) as f32 * wide, top + (i / across) as f32 * tall), vec2(wide, tall));
        let resp = ui.interact(b, ui.id().with(("resident", i)), Sense::click());
        let tone = if who == Who::Second { i.checked_sub(1) } else { Some(i) };
        let on = tone == cur;
        let name = tone.map_or("Nobody", |t| NAMES[t]);
        let col = if on {
            h.lit
        } else if resp.hovered() {
            h.ink
        } else {
            h.dim
        };
        let font = fit(ui.painter(), name, k.light(15.5), wide - 6.0);
        text(ui.painter(), k, b.center(), Align2::CENTER_CENTER, name, font, col, wide - 6.0);
        if resp.clicked() {
            match who {
                Who::First => set_enum(ctx, P::Tone, i, TONES),
                Who::Second => set_enum(ctx, P::Second, i, TONES + 1),
            }
            choose(ui, None);
        }
    }
}

// ---------------------------------------------------------------------------
// What time it is
// ---------------------------------------------------------------------------

/// A small sun, half of one, or a moon; a click moves the clock on.
pub fn hour(ui: &Ui, ctx: &Ctx, k: Look, b: Rect) {
    let h = k.h;
    let resp = ui.interact(b, ui.id().with("hour"), Sense::click());
    let now = enum_index(ctx, P::Hour, 3);
    if resp.clicked() {
        set_enum(ctx, P::Hour, (now + 1) % 3, 3);
    }
    let c: Pos2 = b.center();
    let r = 6.2 * k.s.max(0.95);
    let pt = ui.painter();
    let col = if resp.hovered() { h.sky_ink } else { h.sky_dim };
    match now {
        0 => {
            pt.circle_filled(c, r, col);
        }
        1 => {
            let half = pt.with_clip_rect(Rect::from_min_max(b.min, pos2(b.right(), c.y)));
            half.circle_filled(c + vec2(0.0, 0.3 * r), r, col);
            line(pt, vec![c + vec2(-1.7 * r, 0.0), c + vec2(1.7 * r, 0.0)], 1.4, col);
        }
        _ => {
            pt.circle_filled(c, r, col);
            pt.circle_filled(c + vec2(0.52 * r, -0.30 * r), 0.86 * r, h.sky);
        }
    }
}
