//! The picture. Nothing in it is made up, and nothing in it can be touched.
//!
//! Twelve ridges, one behind the other: the fundamental in front, the
//! highest partials at the back. From left to right runs the keyboard. How
//! high a ridge stands over a key is how loud that part of the tone is on
//! that key when it is struck at a comfortable strength, as the atlas has
//! it: every tone is a country of its own, and two tones under the same keys
//! share one.
//!
//! A key that sounds raises its ridges and lights them, each as loud as it
//! is at that moment, so one can watch the high ones go dark first. The sun
//! stands as high as the whole is loud, and sways with the tremolo. If a
//! second tone is there, so is a second sun.

use super::Ctx;
use super::controls::enum_index;
use super::paint::*;
use crate::dsp::atlas::{TONES, atlas};
use crate::dsp::engine::{LINES, SHOWN, line_of};
use crate::dsp::{amp, voice};
use crate::params::LuxlandParamsParamId as P;
use crate::params::load_f32;
use egui::{Color32, Mesh, Pos2, Rect, Shape, Ui, pos2};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, OnceLock};
use truce_core::editor::PluginContextReadF32;

const LOW: usize = 21;
const KEYS: usize = 88;
/// A line quieter than this is dark, dB.
const DARK: f32 = -62.0;

type Ridges = [[f32; KEYS]; LINES];

/// Every tone as a country, 0 … 1.
fn countries() -> &'static Vec<Ridges> {
    static C: OnceLock<Vec<Ridges>> = OnceLock::new();
    C.get_or_init(|| (0..TONES).map(country).collect())
}

fn country(tone: usize) -> Ridges {
    let a = atlas();
    let mut raw = [[0.0f32; KEYS]; LINES];
    for key in 0..KEYS {
        for s in &a.tones[tone].zone((LOW + key) as u8).strands {
            let l = amp(voice::level(&a.at, s, 84.0));
            raw[line_of(s.height)][key] += l * l * s.power;
        }
    }
    let mut out = [[0.0; KEYS]; LINES];
    for (o, r) in out.iter_mut().zip(&raw) {
        let up: [f32; KEYS] = std::array::from_fn(|i| height(r[i].sqrt()));
        // Recipes change every few keys; a country does not.
        for (i, o) in o.iter_mut().enumerate() {
            let (mut sum, mut all) = (0.0, 0.0);
            for d in -9i32..=9 {
                let w = (-(d * d) as f32 / 11.0).exp();
                sum += w * up[(i as i32 + d).clamp(0, KEYS as i32 - 1) as usize];
                all += w;
            }
            *o = sum / all;
        }
    }
    let was = out;
    for l in 0..LINES {
        for i in 0..KEYS {
            out[l][i] = 0.5 * was[l][i] + 0.25 * (was[l.saturating_sub(1)][i] + was[(l + 1).min(LINES - 1)][i]);
        }
    }
    out
}

fn height(a: f32) -> f32 {
    ((crate::dsp::db(a) - DARK) / -DARK).clamp(0.0, 1.0)
}

/// What eases from frame to frame.
#[derive(Clone)]
struct Now {
    ridges: Ridges,
    sun: f32,
    side: f32,
    fresh: bool,
}

/// How loud each note's lines are, for this frame: key and height of light.
pub fn sounding(ctx: &Ctx) -> Vec<(f32, [f32; LINES])> {
    let sh = &ctx.params().ui;
    (0..SHOWN)
        .filter_map(|n| {
            let key = sh.key[n].load(Ordering::Relaxed);
            let light: [f32; LINES] = std::array::from_fn(|l| height(load_f32(&sh.line[n][l])));
            (key != 0 && light.iter().any(|l| *l > 0.0)).then_some((key as f32, light))
        })
        .collect()
}

/// `free`: above this the sky belongs to the header. Returns whether
/// anything in it still moves.
pub fn land(ui: &Ui, ctx: &Ctx, k: Look, r: Rect, free: f32) -> bool {
    let sh = &ctx.params().ui;
    let h = k.h;
    let tone = enum_index(ctx, P::Tone, TONES);
    let second = enum_index(ctx, P::Second, TONES + 1).checked_sub(1).filter(|_| ctx.get_param(P::Blend) > 0.0);
    let blend = ctx.get_param(P::Blend);
    let id = egui::Id::new("luxland-land");
    let now = ui.ctx().data(|d| d.get_temp::<Arc<Mutex<Now>>>(id)).unwrap_or_else(|| {
        let n = Arc::new(Mutex::new(Now { ridges: countries()[tone], sun: 0.0, side: 0.0, fresh: true }));
        ui.ctx().data_mut(|d| d.insert_temp(id, n.clone()));
        n
    });
    let Ok(mut now) = now.lock() else { return false };
    let notes = sounding(ctx);
    let mut moves = !notes.is_empty();

    // Where things are going.
    let loud = notes.iter().map(|(_, l)| l.iter().map(|a| a * a).sum::<f32>()).sum::<f32>();
    let want_sun = (loud / 5.0).sqrt().min(1.0);
    let want_side = load_f32(&sh.side);
    let ease = if now.fresh { 1.0 } else { 0.16 };
    now.fresh = false;
    let lands = countries();
    for l in 0..LINES {
        for i in 0..KEYS {
            let a = lands[tone][l][i];
            let to = second.map_or(a, |t| lerp(a, a.max(lands[t][l][i]), blend));
            let d = to - now.ridges[l][i];
            now.ridges[l][i] += d * ease;
            moves |= d.abs() > 4e-3;
        }
    }
    now.sun += (want_sun - now.sun) * if want_sun > now.sun { 0.35f32.max(ease) } else { 0.10f32.max(ease) };
    now.side += (want_side - now.side) * 0.5f32.max(ease);
    moves |= (want_sun - now.sun).abs() > 3e-3 || (want_side - now.side).abs() > 3e-3;

    // Sky.
    let (w, tall) = (r.width(), r.height());
    let horizon = r.top() + 0.56 * tall;
    let pt = ui.painter().with_clip_rect(r);
    let size = (0.135 * tall).min(0.10 * w).min(0.36 * (horizon - free)).max(8.0);
    let space = ctx.get_param(P::Space);
    let suns = [Some((0.70, 1.0, 1.0)), second.map(|_| (0.33, 0.62, 0.25 + 0.75 * blend))];
    for (at, big, bright) in suns.into_iter().flatten() {
        // From half set to as high as there is sky, but no higher than looks
        // like the same sun.
        let up = (horizon - free - size - 6.0).min(2.6 * size);
        let c = pos2(r.left() + w * (at + 0.035 * now.side), horizon - lerp(0.30 * size, up, now.sun) * (0.6 + 0.4 * big));
        for i in (1..=3).rev() {
            let far = size * big * (1.0 + space * 0.5 * i as f32);
            if space > 0.01 {
                pt.circle_filled(c, far, fade(h.sun, 0.09));
            }
        }
        pt.circle_filled(c, size * big, mix(h.sky, h.sun, bright));
    }

    // Hills, the furthest first.
    let cols = ((w / 3.0) as usize).clamp(120, 640);
    let margin = 0.035 * w;
    let per_key = (w - 2.0 * margin) / (KEYS - 1) as f32;
    let key_at: Vec<f32> = (0..=cols).map(|c| (c as f32 / cols as f32 * w - margin) / per_key).collect();
    // A key is never so narrow that its light is a needle.
    let (wide, peak) = ((11.0 / per_key).max(1.35), (0.13 * tall).min(9.0 * per_key.max(8.0)));
    let pedal = sh.sustain.load(Ordering::Relaxed) != 0;
    let mut lift = vec![0.0f32; cols + 1];
    let mut mesh = Mesh::default();
    mesh.reserve_vertices(4 * (cols + 1) * LINES);
    mesh.reserve_triangles(6 * cols * LINES);
    for l in (0..LINES).rev() {
        // 0 at the horizon, 1 at one's feet.
        let near = 1.0 - l as f32 / (LINES - 1) as f32;
        let base = lerp(horizon, r.bottom() + 0.02 * tall, near.powf(1.35));
        let rise = tall * lerp(0.21, 0.33, near);
        let colour = if near < 0.5 { mix(h.far, h.mid, 2.0 * near) } else { mix(h.mid, h.near, 2.0 * near - 1.0) };
        // Light on this ridge.
        lift.fill(0.0);
        for (key, light) in &notes {
            let a = light[l];
            if a <= 0.0 {
                continue;
            }
            let x = key - LOW as f32;
            for (o, u) in lift.iter_mut().zip(&key_at) {
                let d = (u - x) / wide;
                if d.abs() < 3.0 {
                    *o = o.max(a * (-d * d).exp());
                }
            }
        }
        let ridge = &now.ridges[l];
        let y: Vec<f32> = key_at
            .iter()
            .zip(&lift)
            .map(|(u, light)| {
                let u = u.clamp(0.0, (KEYS - 1) as f32);
                let i = (u as usize).min(KEYS - 2);
                let f = u - i as f32;
                // Round, not in steps.
                let f = f * f * (3.0 - 2.0 * f);
                let land = lerp(ridge[i], ridge[i + 1], f);
                base - rise * (0.05 + 0.80 * land * land) - peak * light
            })
            .collect();
        let bottom = base + 0.30 * tall;
        let glow = 0.085 * tall;
        for (c, (y, light)) in y.iter().zip(&lift).enumerate() {
            let x = r.left() + c as f32 / cols as f32 * w;
            let mut edge = mix(colour, h.lit, (1.15 * light).min(1.0).powf(1.3));
            if pedal && l == LINES - 1 {
                edge = mix(edge, h.lit, 0.55);
            }
            let first = mesh.vertices.len() as u32;
            // Above the ridge the edge fades out: that keeps it smooth.
            mesh.colored_vertex(pos2(x, y - 0.6), Color32::from_rgba_unmultiplied(edge.r(), edge.g(), edge.b(), 0));
            mesh.colored_vertex(pos2(x, y + 0.6), edge);
            mesh.colored_vertex(pos2(x, y + 0.6 + glow), mix(colour, edge, 0.12));
            mesh.colored_vertex(pos2(x, bottom), colour);
            if c > 0 {
                for q in 0..3 {
                    let (a, b, c, d) = (first - 4 + q, first - 3 + q, first + q, first + 1 + q);
                    mesh.add_triangle(a, b, c);
                    mesh.add_triangle(b, d, c);
                }
            }
        }
    }
    pt.add(Shape::mesh(mesh));
    moves
}

/// Where a key is, for whoever wants to know.
pub fn key_x(r: Rect, key: f32) -> Pos2 {
    let margin = 0.035 * r.width();
    pos2(r.left() + margin + (key - LOW as f32) * (r.width() - 2.0 * margin) / (KEYS - 1) as f32, r.bottom())
}
