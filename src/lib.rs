//! Luxland: a small, well-lit country of digital pianos. The sound lives in
//! [`dsp`], one file per stage; this file maps parameters and MIDI.

#![allow(clippy::too_many_arguments, clippy::needless_range_loop)]

pub mod denormals;
pub mod dsp;
pub mod params;
pub mod presets;
pub mod ui;

use dsp::engine::{Controls, Engine, Glow, SHOWN};
use params::{LuxlandParams, store_f32};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use truce::prelude::*;
use truce_core::bus::{BusLayout, ChannelConfig};
use truce_egui::EguiEditor;

const MAX_CHUNK: usize = 512;

pub struct LuxlandState {
    engine: Option<Engine>,
    left: Vec<f32>,
    right: Vec<f32>,
    last_epoch: u32,
    /// The volume pedal as last sent (CC 11). Some hosts open with every
    /// controller at zero: a pedal that has said nothing else is a pedal
    /// nobody has touched.
    expression: Option<f32>,
    tail: u32,
}

impl Default for LuxlandState {
    fn default() -> Self {
        Self { engine: None, left: vec![0.0; MAX_CHUNK], right: vec![0.0; MAX_CHUNK], last_epoch: 0, expression: None, tail: 0 }
    }
}

pub struct Luxland;

fn unit32(v: u32) -> f32 {
    (f64::from(v) / f64::from(u32::MAX)) as f32
}

fn bend32(v: u32) -> f32 {
    ((f64::from(v) - 2_147_483_648.0) / 2_147_483_648.0) as f32
}

impl Luxland {
    fn event(state: &mut LuxlandState, c: &Controls, body: &EventBody) {
        let Some(e) = state.engine.as_mut() else { return };
        match *body {
            EventBody::NoteOn { note, velocity, channel, .. } if velocity > 0 => e.note_on(note, f32::from(velocity) / 127.0, channel, c),
            EventBody::NoteOn2 { note, velocity, channel, .. } => e.note_on(note, (f32::from(velocity) / 65_535.0).max(0.008), channel, c),
            EventBody::NoteOn { note, channel, .. } | EventBody::NoteOff { note, channel, .. } | EventBody::NoteOff2 { note, channel, .. } => e.note_off(note, channel),
            EventBody::PitchBend { value, .. } => e.set_bend((f32::from(value) - 8192.0) / 8192.0),
            EventBody::PitchBend2 { value, .. } => e.set_bend(bend32(value)),
            EventBody::ControlChange { cc, value, .. } => Self::controller(state, cc, f32::from(value) / 127.0),
            EventBody::ControlChange2 { cc, value, .. } => Self::controller(state, cc, unit32(value)),
            _ => {}
        }
    }

    fn controller(state: &mut LuxlandState, cc: u8, v: f32) {
        let Some(e) = state.engine.as_mut() else { return };
        match cc {
            1 => e.wheel(v),
            11 if v > 0.0 || state.expression.is_some() => state.expression = Some(v),
            64 => e.pedal(v >= 0.5),
            66 => e.sostenuto(v >= 0.5),
            67 => e.soft(v >= 0.5),
            120 => e.panic(),
            121 => {
                e.reset_controllers();
                state.expression = None;
            }
            123 => e.all_off(),
            _ => {}
        }
    }

    /// Another preset is another piano: the last one stops at once.
    fn check_preset(state: &mut LuxlandState, params: &LuxlandParams) {
        let epoch = params.ui.preset_epoch.load(Ordering::Relaxed);
        if epoch != state.last_epoch
            && let Some(e) = state.engine.as_mut()
        {
            e.panic();
        }
        state.last_epoch = epoch;
    }

    fn publish(state: &LuxlandState, params: &LuxlandParams) {
        let Some(engine) = state.engine.as_ref() else { return };
        let mut notes = [Glow::default(); SHOWN];
        if !engine.asleep() {
            engine.glow(&mut notes);
        }
        params.ui.show(&notes);
        params.ui.sustain.store(u32::from(engine.pedal_down()), Ordering::Relaxed);
        store_f32(&params.ui.side, engine.side());
    }
}

impl PluginLogic for Luxland {
    type Params = LuxlandParams;
    type DspState = LuxlandState;

    fn bus_layouts() -> Vec<BusLayout> {
        vec![BusLayout::new().with_output("Main", ChannelConfig::Stereo)]
    }

    fn reset(state: &mut Self::DspState, params: &Self::Params, config: &AudioConfig) {
        if state.engine.as_ref().is_none_or(|e| (f64::from(e.rate()) - config.sample_rate).abs() > 0.5) {
            state.engine = Some(Engine::new(config.sample_rate));
        } else if let Some(e) = state.engine.as_mut() {
            e.panic();
        }
        state.expression = None;
        state.last_epoch = params.ui.preset_epoch.load(Ordering::Relaxed);
        state.tail = (config.sample_rate * 8.0) as u32;
    }

    fn tail(state: &Self::DspState) -> u32 {
        state.tail
    }

    fn process(state: &mut Self::DspState, params: &Self::Params, buffer: &mut AudioBuffer, events: &EventList, _context: &mut ProcessContext) -> ProcessStatus {
        let _ftz = denormals::NoDenormals::new();
        let n = buffer.num_samples();
        if n == 0 || state.engine.is_none() {
            return ProcessStatus::Normal;
        }
        Self::check_preset(state, params);
        let c = params.controls();
        let outs = buffer.num_output_channels();
        let (mut ev, mut done) = (0, 0);
        while done < n {
            while let Some(e) = events.get(ev).filter(|e| e.sample_offset as usize <= done) {
                Self::event(state, &c, &e.body);
                ev += 1;
            }
            let next = events.get(ev).map_or(n, |e| (e.sample_offset as usize).min(n));
            let end = next.max(done + 1).min(done + MAX_CHUNK);
            let len = end - done;
            // The pedal under the right foot is a volume knob, in decibels.
            let mut c = c;
            if let Some(x) = state.expression {
                c.volume_db += (40.0 * x.max(0.001).log10()).max(-90.0);
            }
            let engine = state.engine.as_mut().expect("engine");
            engine.process(&c, &mut state.left[..len], &mut state.right[..len]);
            if outs >= 2 {
                buffer.output(0)[done..end].copy_from_slice(&state.left[..len]);
                buffer.output(1)[done..end].copy_from_slice(&state.right[..len]);
            } else if outs == 1 {
                for (o, (l, r)) in buffer.output(0)[done..end].iter_mut().zip(state.left[..len].iter().zip(&state.right[..len])) {
                    *o = 0.5 * (l + r);
                }
            }
            done = end;
        }
        while let Some(e) = events.get(ev) {
            Self::event(state, &c, &e.body);
            ev += 1;
        }
        Self::publish(state, params);
        ProcessStatus::Normal
    }

    fn editor(params: Arc<Self::Params>) -> Box<dyn Editor> {
        EguiEditor::with_ui(params.clone(), (ui::WINDOW_W, ui::WINDOW_H), ui::Window::new(params))
            .with_visuals(ui::visuals())
            .resizable(true)
            .min_size((ui::MIN_W, ui::MIN_H))
            .max_size((ui::MAX_W, ui::MAX_H))
            .into_editor()
    }
}

truce::plugin! {
    logic: Luxland,
    params: LuxlandParams,
}

// Makes the allocation gate real under `--features rt-paranoid`; expands to
// nothing in shipped builds.
truce::enable_rt_paranoid!();

#[cfg(test)]
mod tests;
