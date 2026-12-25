//! The editor as a hand meets it: pointer events in, parameters out.

use super::controls::{Who, choosing, drawer};
use super::library::{open_id, shelf};
use super::plan::{BACK, COUNT, FRONT};
use super::*;
use crate::presets;
use egui::{Pos2, vec2};
use std::sync::atomic::{AtomicBool, Ordering};
use truce::prelude::*;
use truce_core::editor::PluginContextReadF32;

/// Opens the preset list, the list of residents, the second row in the
/// pictures.
pub(crate) static OPEN: AtomicBool = AtomicBool::new(false);
pub(crate) static CHOOSING: AtomicBool = AtomicBool::new(false);
pub(crate) static MORE: AtomicBool = AtomicBool::new(false);

const SIZE: (f32, f32) = (WINDOW_W as f32, WINDOW_H as f32);
const SIZES: [(f32, f32); 17] = [
    SIZE,
    (480.0, 340.0),
    (600.0, 1000.0),
    (900.0, 900.0),
    (1400.0, 420.0),
    (820.0, 1180.0),
    (1180.0, 820.0),
    (375.0, 812.0),
    (812.0, 375.0),
    (375.0, 667.0),
    (667.0, 375.0),
    (320.0, 1180.0),
    (320.0, 320.0),
    (393.0, 852.0),
    (852.0, 393.0),
    (1920.0, 1080.0),
    (2800.0, 1900.0),
];

fn window((w, h): (f32, f32)) -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(w, h))
}

/// Whatever the window, everything is inside it, nothing overlaps, controls
/// keep a size a finger can use, and there is a landscape.
#[test]
fn the_plan_fits_every_window() {
    for size in SIZES {
        for more in [false, true] {
            let (w, h) = size;
            let win = window(size);
            let p = plan(win, more);
            let inside = win.expand(0.5);
            for (name, r) in [("header", p.header), ("land", p.land), ("names", p.names)] {
                assert!(inside.contains_rect(r) && r.height() > 0.0, "{w}x{h} {name}: {r:?}");
            }
            assert!(p.land.height() - p.header.height() >= 0.20 * h, "{w}x{h} more {more}: the land is {:.0} high", p.land.height());
            assert!(p.cells.len() == COUNT || more && p.cells.len() == 2 * COUNT, "{w}x{h}");
            for (i, (it, r)) in p.cells.iter().enumerate() {
                assert!(inside.contains_rect(*r) && r.top() >= p.names.bottom() - 0.5, "{w}x{h} {}: {r:?}", it.name);
                assert!(r.width() >= 47.5 && r.height() >= 40.0, "{w}x{h} {}: {:.0} x {:.0}", it.name, r.width(), r.height());
                assert!(p.cells[..i].iter().all(|(_, q)| !q.shrink(0.5).intersects(*r)), "{w}x{h} {} over another", it.name);
            }
        }
    }
}

/// An editor context that writes into `params`, as a host would.
fn live(params: &Arc<LuxlandParams>) -> Ctx {
    let (a, b, c, d) = (params.clone(), params.clone(), params.clone(), params.clone());
    PluginContext::from_closures(
        truce_core::editor::ClosureBridge {
            begin_edit: Box::new(|_| {}),
            set_param: Box::new(move |id, v| a.set_normalized(id, v)),
            end_edit: Box::new(|_| {}),
            request_resize: Box::new(|_, _| false),
            get_param: Box::new(move |id| b.get_normalized(id).unwrap_or(0.5)),
            get_param_plain: Box::new(move |id| c.get_plain(id).unwrap_or(0.0)),
            format_param: Box::new(move |id| d.format_value(id, d.get_plain(id).unwrap_or(0.0)).unwrap_or_default()),
            get_meter: Box::new(|_| 0.0),
            get_state: Box::new(Vec::new),
            set_state: Box::new(|_| {}),
            transport: Box::new(|| None),
        },
        params.clone() as Arc<dyn Params>,
    )
    .with_params(params.clone())
}

/// A thirtieth of a second goes by with every frame.
fn frame(egui: &egui::Context, ctx: &Ctx, events: Vec<egui::Event>) {
    let time = egui.input(|i| i.time) + 1.0 / 30.0;
    let input = egui::RawInput { screen_rect: Some(window(SIZE)), time: Some(time), events, focused: true, ..Default::default() };
    let _ = egui.run_ui(input, |ui| {
        luxland_ui(ui, ctx);
    });
}

fn button(pos: Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::default() }
}

fn click(egui: &egui::Context, ctx: &Ctx, at: Pos2) {
    frame(egui, ctx, vec![egui::Event::PointerMoved(at)]);
    frame(egui, ctx, vec![button(at, true)]);
    frame(egui, ctx, vec![button(at, false)]);
    // Long enough for the next click to be one of its own.
    for _ in 0..20 {
        frame(egui, ctx, vec![]);
    }
}

/// Press at `from`, move by `by` in steps, let go.
fn drag(egui: &egui::Context, ctx: &Ctx, from: Pos2, by: egui::Vec2) {
    frame(egui, ctx, vec![egui::Event::PointerMoved(from)]);
    frame(egui, ctx, vec![button(from, true)]);
    for i in 1..=8 {
        frame(egui, ctx, vec![egui::Event::PointerMoved(from + by * (i as f32 / 8.0))]);
    }
    frame(egui, ctx, vec![button(from + by, false)]);
    frame(egui, ctx, vec![]);
}

fn editor() -> (Arc<LuxlandParams>, Ctx, egui::Context) {
    let params = Arc::new(LuxlandParams::new());
    let ctx = live(&params);
    let egui = egui::Context::default();
    frame(&egui, &ctx, vec![]);
    frame(&egui, &ctx, vec![]);
    (params, ctx, egui)
}

/// Ask something of the editor as it is.
fn ask<T>(egui: &egui::Context, f: impl FnOnce(&egui::Ui) -> T) -> T {
    let (mut f, mut out) = (Some(f), None);
    let time = Some(egui.input(|i| i.time));
    let _ = egui.run_ui(egui::RawInput { screen_rect: Some(window(SIZE)), time, ..Default::default() }, |ui| {
        if let Some(f) = f.take() {
            out = Some(f(ui));
        }
    });
    out.expect("one pass")
}

/// Every sun can be dragged, up for more; a double click sends it back.
#[test]
fn every_sun_answers() {
    for (more, items) in [(false, &FRONT), (true, &BACK)] {
        for (i, it) in items.iter().enumerate() {
            let (params, ctx, egui) = editor();
            if more {
                let n = plan(window(SIZE), false).names;
                click(&egui, &ctx, pos2(n.right() - 12.0, n.center().y));
                assert!(ask(&egui, drawer), "the dots do not answer");
            }
            let p = plan(window(SIZE), more);
            let (found, cell) = p.cells.iter().find(|(q, _)| u32::from(q.id) == u32::from(it.id)).expect("a cell");
            assert_eq!(found.name, items[i].name);
            let factory = ctx.get_param(it.id);
            params.set_normalized(it.id.into(), 0.4);
            let start = ctx.get_param(it.id);
            drag(&egui, &ctx, cell.center(), vec2(0.0, -45.0));
            let up = ctx.get_param(it.id);
            assert!((up - start - 0.25).abs() < 0.06, "{}: {start} dragged up by 45 is {up}", it.name);
            for _ in 0..2 {
                frame(&egui, &ctx, vec![egui::Event::PointerMoved(cell.center())]);
                frame(&egui, &ctx, vec![button(cell.center(), true)]);
                frame(&egui, &ctx, vec![button(cell.center(), false)]);
            }
            assert!((ctx.get_param(it.id) - factory).abs() < 2e-3, "{} was not restored", it.name);
        }
    }
}

/// Names open the list, the list sets the tone and closes, and the line
/// between two of them is their balance.
#[test]
fn the_residents_answer() {
    let (_, ctx, egui) = editor();
    let p = plan(window(SIZE), false);
    let n = p.names;
    click(&egui, &ctx, pos2(n.center().x - 20.0, n.center().y));
    assert!(ask(&egui, choosing) == Some(Who::First), "the first name does not open the list");
    // The third line of the list, somewhere in the middle.
    let ground = Rect::from_min_max(pos2(0.0, n.bottom()), pos2(SIZE.0, SIZE.1));
    click(&egui, &ctx, ground.center());
    assert!(ask(&egui, choosing).is_none(), "the list stays open");
    assert!(ctx.get_param(P::Tone) > 0.0, "no tone was chosen");
    // The plus: somebody else.
    let mut x = n.center().x;
    while ask(&egui, choosing) != Some(Who::Second) {
        assert!(x < n.right() - 60.0, "no plus answers");
        click(&egui, &ctx, pos2(x, n.center().y));
        if ask(&egui, choosing) == Some(Who::First) {
            click(&egui, &ctx, pos2(x, n.center().y));
        }
        x += 6.0;
    }
    click(&egui, &ctx, ground.center());
    assert!(ctx.get_param(P::Second) > 0.0, "nobody moved in");
    // The line is somewhere between the names: drag it until it moves.
    let before = ctx.get_param(P::Blend);
    let mut x = 0.3 * SIZE.0;
    while (ctx.get_param(P::Blend) - before).abs() < 0.01 {
        assert!(x < 0.7 * SIZE.0, "no line answers");
        drag(&egui, &ctx, pos2(x, n.center().y), vec2(-24.0, 0.0));
        x += 11.0;
    }
    assert!(ctx.get_param(P::Blend) < before);
}

/// The clock goes round, and panic counts.
#[test]
fn the_corner_of_the_sky_answers() {
    let (params, ctx, egui) = editor();
    let cy = 0.5 * plan(window(SIZE), false).header.height();
    let epoch = params.ui.preset_epoch.load(Ordering::Relaxed);
    let edge = SIZE.0 - 24.0;
    click(&egui, &ctx, pos2(edge - 6.0, cy));
    assert_eq!(params.ui.preset_epoch.load(Ordering::Relaxed), epoch + 1, "panic does not answer");
    let mut x = edge - 50.0;
    while ctx.get_param(P::Hour) == 0.0 {
        assert!(x > edge - 110.0, "the clock does not answer");
        click(&egui, &ctx, pos2(x, cy));
        x -= 5.0;
    }
    x += 5.0;
    click(&egui, &ctx, pos2(x, cy));
    assert_eq!(ctx.get_param(P::Hour), 1.0);
    click(&egui, &ctx, pos2(x, cy));
    assert_eq!(ctx.get_param(P::Hour), 0.0);
}

fn current(egui: &egui::Context, ctx: &Ctx) -> Option<usize> {
    ask(egui, |ui| shelf(ui, ctx).lock().unwrap().cur)
}

/// The preset list opens, loads what is touched, silences the strings and
/// closes; the sky beside it closes it without loading anything.
#[test]
fn the_preset_list_answers() {
    let (params, ctx, egui) = editor();
    let open = |e: &egui::Context| e.data(|d| d.get_temp::<bool>(open_id())).unwrap_or(false);
    let cy = 0.5 * plan(window(SIZE), false).header.height();
    let name = pos2(0.5 * SIZE.0, cy);
    click(&egui, &ctx, name);
    assert!(open(&egui), "the list did not open");
    let epoch = params.ui.preset_epoch.load(Ordering::Relaxed);
    let before = current(&egui, &ctx);
    // Down the list until another line answers: not every spot is one.
    let mut y = SIZE.1 - 90.0;
    while params.ui.preset_epoch.load(Ordering::Relaxed) == epoch {
        assert!(y > 60.0, "nothing in the list answers");
        if !open(&egui) {
            click(&egui, &ctx, name);
        }
        click(&egui, &ctx, pos2(0.5 * SIZE.0, y));
        y -= 9.0;
    }
    assert!(!open(&egui), "the list stays open");
    let cur = current(&egui, &ctx).expect("a preset is loaded");
    assert_ne!(Some(cur), before);
    // Next, with the arrow at the right of the name.
    let mut x = 0.5 * SIZE.0 + 120.0;
    while current(&egui, &ctx) == Some(cur) {
        assert!(x < SIZE.0 - 130.0, "no arrow answers");
        click(&egui, &ctx, pos2(x, cy));
        if open(&egui) {
            click(&egui, &ctx, pos2(x, cy));
        }
        x += 8.0;
    }
    assert_eq!(current(&egui, &ctx), Some((cur + 1) % presets::library().len()));
    click(&egui, &ctx, name);
    assert!(open(&egui));
    click(&egui, &ctx, pos2(5.0, SIZE.1 - 5.0));
    assert!(!open(&egui));
    assert_eq!(current(&egui, &ctx), Some((cur + 1) % presets::library().len()), "the sky changed the preset");
}

/// Every parameter has a place in the editor, and only one.
#[test]
fn every_parameter_has_a_control() {
    let mut ids: Vec<u32> = FRONT.iter().chain(&BACK).map(|i| i.id.into()).collect();
    ids.extend([P::Tone, P::Second, P::Blend, P::Hour].map(u32::from));
    ids.sort_unstable();
    let mut all: Vec<u32> = LuxlandParams::new().param_infos().iter().map(|i| i.id).collect();
    all.sort_unstable();
    assert_eq!(ids, all);
}

/// Lettering against what it stands on, as the eye guidelines count it.
#[test]
fn the_lettering_can_be_read_at_every_hour() {
    let light = |c: egui::Color32| {
        let l = |v: u8| {
            let v = f32::from(v) / 255.0;
            if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * l(c.r()) + 0.7152 * l(c.g()) + 0.0722 * l(c.b())
    };
    let ratio = |a, b| {
        let (a, b) = (light(a), light(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    };
    for (i, h) in HOURS.iter().enumerate() {
        for (what, a, b, least) in [
            ("sky", h.sky_ink, h.sky, 7.0),
            ("sky, dim", h.sky_dim, h.sky, 4.5),
            ("ground", h.ink, h.ground, 10.0),
            ("ground, dim", h.dim, h.ground, 6.0),
            ("suns", h.sun, h.ground, 3.0),
        ] {
            assert!(ratio(a, b) >= least, "hour {i}, {what}: {:.1}", ratio(a, b));
        }
    }
}

/// What a frame costs before it reaches the graphics card.
/// `cargo test --release --lib --no-default-features editor_cost -- --ignored --nocapture`
#[test]
#[ignore = "a measurement"]
fn editor_cost() {
    let (params, ctx, egui) = editor();
    for (name, notes) in [("at rest", 0), ("ten notes", 10)] {
        crate::tests::pose(&params, &(0..notes).map(|i| (40 + 4 * i as u8, 0.4)).collect::<Vec<_>>(), false);
        let (mut best, mut size) = (f64::MAX, (0, 0));
        for round in 0..200 {
            let input = egui::RawInput { screen_rect: Some(window(SIZE)), time: Some(f64::from(round) / 30.0), focused: true, ..Default::default() };
            let t = std::time::Instant::now();
            let out = egui.run_ui(input, |ui| {
                luxland_ui(ui, &ctx);
            });
            let shapes = egui.tessellate(out.shapes, 2.0);
            best = best.min(t.elapsed().as_secs_f64());
            size = shapes.iter().fold((0, 0), |a, p| match &p.primitive {
                egui::epaint::Primitive::Mesh(m) => (a.0 + m.vertices.len(), a.1 + m.indices.len() / 3),
                egui::epaint::Primitive::Callback(_) => a,
            });
        }
        println!("{name}: {:.2} ms a frame, {} vertices, {} triangles", 1e3 * best, size.0, size.1);
    }
}
