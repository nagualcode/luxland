//! When to paint.
//!
//! The framework leaves out a frame that nothing calls for. But a repaint
//! asked for "in a while" counts there as one asked for now, and an editor
//! that wants thirty frames a second gets every tick of the screen, notes or
//! no notes. So the drawing code asks for nothing. A thread of the editor's
//! own looks, thirty times a second, at what the audio thread leaves for the
//! picture, and wakes the window when something moves in it or has changed.
//! While nothing happens, nothing is painted.
//!
//! (Controls moved by the host and everything the mouse does reach the
//! window without this.)

use crate::params::{LuxlandParams, UiShared};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const FRAME: Duration = Duration::from_millis(33);
/// Every now and then a frame all the same: it shows that there still is a
/// window …
const PULSE: Duration = Duration::from_millis(1500);
/// … and without one for this long, there is not.
const GONE: Duration = Duration::from_secs(5);

#[derive(Default)]
struct Shared {
    /// Frames painted so far.
    frames: AtomicU64,
    /// Something in the last one was moving.
    moves: AtomicBool,
    stop: AtomicBool,
}

#[derive(Default)]
pub struct Clock {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Clock {
    /// A frame has just been laid out. The first one starts the thread.
    pub fn painted(&mut self, egui: &egui::Context, params: &Arc<LuxlandParams>, moves: bool) {
        self.shared.moves.store(moves, Ordering::Relaxed);
        self.shared.frames.fetch_add(1, Ordering::Relaxed);
        if self.thread.as_ref().is_none_or(JoinHandle::is_finished) {
            self.stop();
            let (shared, params, window) = (self.shared.clone(), params.clone(), egui.clone());
            self.thread = std::thread::Builder::new().name("luxland-editor".into()).spawn(move || run(&shared, &params.ui, &window)).ok();
        }
        if self.thread.is_none() {
            // No thread to be had: the wasteful way.
            egui.request_repaint_after(FRAME);
        }
    }

    /// Returns once the thread is gone: the plug-in may be unloaded next.
    pub fn stop(&mut self) {
        if let Some(t) = self.thread.take() {
            self.shared.stop.store(true, Ordering::Relaxed);
            t.thread().unpark();
            let _ = t.join();
        }
        self.shared = Arc::default();
    }
}

impl Drop for Clock {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run(shared: &Shared, ui: &UiShared, window: &egui::Context) {
    let mut seen = news(ui);
    let mut frames = 0;
    let (mut alive, mut asked) = (Instant::now(), Instant::now());
    while !shared.stop.load(Ordering::Relaxed) {
        std::thread::park_timeout(FRAME);
        let n = shared.frames.load(Ordering::Relaxed);
        if n != frames {
            frames = n;
            alive = Instant::now();
        } else if alive.elapsed() > GONE {
            return;
        }
        let now = news(ui);
        if now != seen || shared.moves.load(Ordering::Relaxed) || asked.elapsed() > PULSE {
            seen = now;
            asked = Instant::now();
            // As good as now. A plain `request_repaint` paints twice.
            window.request_repaint_after(Duration::from_nanos(1));
        }
    }
}

/// What a picture without movement shows, in one number.
fn news(ui: &UiShared) -> u64 {
    let notes = ui.key.iter().fold(0u64, |h, k| h.wrapping_mul(131).wrapping_add(u64::from(k.load(Ordering::Relaxed))));
    notes << 1 | u64::from(ui.sustain.load(Ordering::Relaxed) != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Paints whenever asked to; returns how many times that was in `ms`.
    fn painted(window: &egui::Context, clock: &mut Clock, params: &Arc<LuxlandParams>, ms: u64) -> usize {
        let end = Instant::now() + Duration::from_millis(ms);
        let mut n = 0;
        while Instant::now() < end {
            if window.has_requested_repaint() {
                let _ = window.run_ui(egui::RawInput::default(), |_| {});
                clock.painted(window, params, params.ui.key[0].load(Ordering::Relaxed) != 0);
                n += 1;
            }
            std::thread::sleep(Duration::from_millis(4));
        }
        n
    }

    #[test]
    fn a_still_window_is_left_alone() {
        let params = Arc::new(LuxlandParams::new());
        let window = egui::Context::default();
        let mut clock = Clock::default();
        // It opens, and settles.
        painted(&window, &mut clock, &params, 200);
        let still = painted(&window, &mut clock, &params, 600);
        assert!(still <= 1, "{still} frames with nothing to show");
        // A note: about thirty a second for as long as it sounds.
        params.ui.key[0].store(60, Ordering::Relaxed);
        let moving = painted(&window, &mut clock, &params, 1000);
        assert!((8..=34).contains(&moving), "{moving} frames in a second");
        params.ui.key[0].store(0, Ordering::Relaxed);
        painted(&window, &mut clock, &params, 200);
        let still = painted(&window, &mut clock, &params, 600);
        assert!(still <= 1, "{still} frames after the note");
        // And the thread is gone the moment it has to be.
        let t = Instant::now();
        drop(clock);
        assert!(t.elapsed() < Duration::from_millis(500));
    }
}
