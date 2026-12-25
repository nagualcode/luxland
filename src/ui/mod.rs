//! The editor: a window on a small country.
//!
//! Sky, hills, ground. The hills are the tone itself (see [`land`]); the
//! preset is written in the sky, and everything one can take hold of stands
//! on the ground, as a sun on its way across. At noon a sound is as it was
//! measured.
//!
//! - [`plan`]: where everything goes in a window of any size;
//! - [`paint`]: the three hours of the day, the lettering, the shapes;
//! - [`controls`]: suns, names, and the line between two of them;
//! - [`land`]: the picture;
//! - [`library`]: the presets;
//! - [`clock`]: when to paint, and when not to.

pub mod clock;
pub mod controls;
pub mod land;
pub mod library;
pub mod paint;
pub mod plan;

use crate::params::LuxlandParams;
use crate::params::LuxlandParamsParamId as P;
use egui::{CornerRadius, Rect, Ui, pos2};
use paint::{HOURS, Look, load_letters};
use plan::plan;
use std::sync::Arc;
use truce_core::editor::PluginContext;
use truce_egui::EditorUi;

pub const WINDOW_W: u32 = 960;
pub const WINDOW_H: u32 = 560;
pub const MIN_W: u32 = if cfg!(target_os = "ios") { 320 } else { 480 };
pub const MIN_H: u32 = if cfg!(target_os = "ios") { 320 } else { 340 };
pub const MAX_W: u32 = 2800;
pub const MAX_H: u32 = 1900;

type Ctx = PluginContext<LuxlandParams>;

pub fn visuals() -> egui::Visuals {
    let mut v = egui::Visuals::light();
    v.panel_fill = HOURS[0].sky;
    v.window_fill = HOURS[0].sky;
    v
}

/// The editor as the framework keeps it: from one opening of the window to
/// the next.
pub struct Window {
    params: Arc<LuxlandParams>,
    clock: clock::Clock,
    open: bool,
}

impl Window {
    pub fn new(params: Arc<LuxlandParams>) -> Self {
        Self { params, clock: clock::Clock::default(), open: false }
    }
}

impl EditorUi<LuxlandParams> for Window {
    fn opened(&mut self, _: &Ctx) {
        // Another window: the clock of the last one is of no use to it.
        self.clock.stop();
        self.open = true;
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &Ctx) {
        let moves = luxland_ui(ui, ctx);
        // (Pictures are taken without a window.)
        if self.open {
            self.clock.painted(ui.ctx(), &self.params, moves);
        }
    }
}

/// One frame. Returns whether anything in it moves by itself.
pub fn luxland_ui(ui: &mut Ui, ctx: &Ctx) -> bool {
    let win = ui.max_rect();
    let more = controls::drawer(ui);
    let p = plan(win, more);
    let h = &HOURS[controls::enum_index(ctx, P::Hour, 3)];
    let k = Look { safe: win, s: p.s, h, letters: load_letters(ui.ctx()) };
    ui.painter().rect_filled(win, CornerRadius::ZERO, h.sky);
    let shelf = library::shelf(ui, ctx);
    let Ok(mut shelf) = shelf.lock() else { return false };
    let below = Rect::from_min_max(pos2(win.left(), p.header.bottom()), win.max);
    if library::is_open(ui) {
        // Nothing but sky, and names in it.
        library::header(ui, ctx, k, p.header, &mut shelf);
        library::browser(ui, ctx, k, below, &mut shelf);
        return false;
    }
    let moves = land::land(ui, ctx, k, p.land, p.header.bottom());
    ui.painter().rect_filled(Rect::from_min_max(pos2(win.left(), p.land.bottom()), win.max), CornerRadius::ZERO, h.ground);
    if controls::choosing(ui).is_none() {
        for (item, cell) in &p.cells {
            controls::sun(ui, ctx, k, item, *cell);
        }
    }
    controls::names(ui, ctx, k, p.names, Rect::from_min_max(pos2(win.left(), p.names.bottom()), win.max));
    library::header(ui, ctx, k, p.header, &mut shelf);
    moves
}

#[cfg(test)]
pub(crate) mod tests;
