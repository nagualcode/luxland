//! The controls (automatable parameters) and the lock-free channel from the
//! audio thread to the editor.

use crate::dsp::atlas::TONES;
use crate::dsp::engine::{Controls, Glow, LINES, SHOWN};
use crate::dsp::voice::Shade;
use std::sync::atomic::{AtomicU32, Ordering};
use truce::prelude::*;

/// Everybody who lives here.
#[derive(ParamEnum)]
pub enum ToneP {
    Grand,
    #[name = "Close Grand"]
    CloseGrand,
    #[name = "Electric Grand"]
    ElectricGrand,
    Harpsichord,
    Clav,
    Vibes,
    Tine,
    Glass,
    Velvet,
    Bell,
    Silk,
    Crystal,
    Parlour,
    #[name = "Studio Electric"]
    StudioElectric,
    Clavichord,
    Mallets,
}

/// Whoever shares the keys with them.
#[derive(ParamEnum)]
pub enum SecondP {
    Nobody,
    Grand,
    #[name = "Close Grand"]
    CloseGrand,
    #[name = "Electric Grand"]
    ElectricGrand,
    Harpsichord,
    Clav,
    Vibes,
    Tine,
    Glass,
    Velvet,
    Bell,
    Silk,
    Crystal,
    Parlour,
    #[name = "Studio Electric"]
    StudioElectric,
    Clavichord,
    Mallets,
}

/// What time it is in the window.
#[derive(ParamEnum)]
pub enum HourP {
    Day,
    Dusk,
    Night,
}

pub const NAMES: [&str; TONES] = [
    "Grand",
    "Close Grand",
    "Electric Grand",
    "Harpsichord",
    "Clav",
    "Vibes",
    "Tine",
    "Glass",
    "Velvet",
    "Bell",
    "Silk",
    "Crystal",
    "Parlour",
    "Studio Electric",
    "Clavichord",
    "Mallets",
];

#[derive(Params)]
pub struct LuxlandParams {
    #[param(name = "Tone", group = "Tone", default = 0)]
    pub tone: EnumParam<ToneP>,
    /// A second resident under the same keys.
    #[param(name = "With", group = "Tone", default = 0)]
    pub second: EnumParam<SecondP>,
    #[param(name = "Blend", group = "Tone", range = "linear(0, 1)", default = 0.6, unit = "%")]
    pub blend: FloatParam,

    /// The fundamental and its neighbours.
    #[param(name = "Body", group = "Strands", range = "linear(-1, 1)", default = 0.0, format = "fmt_both")]
    pub body: FloatParam,
    /// The colour of a softer or a harder hand, at the same loudness.
    #[param(name = "Bright", group = "Strands", range = "linear(-1, 1)", default = 0.0, format = "fmt_both")]
    pub bright: FloatParam,
    /// The hammer, 100 % as measured.
    #[param(name = "Punch", group = "Strands", range = "linear(0, 2)", default = 1.0, unit = "%")]
    pub punch: FloatParam,
    /// How long a released key takes to stop, against the measured time.
    #[param(name = "Release", group = "Strands", range = "log(0.25, 4)", default = 1.0, format = "fmt_times")]
    pub release: FloatParam,
    /// How the hand reaches the hammer.
    #[param(name = "Touch", group = "Strands", range = "linear(-1, 1)", default = 0.0, format = "fmt_touch")]
    pub touch: FloatParam,

    #[param(name = "Chorus", group = "Motion", range = "linear(0, 1)", default = 0.93, unit = "%")]
    pub chorus: FloatParam,
    #[param(name = "Chorus Rate", group = "Motion", range = "log(0.05, 6)", default = 0.33, format = "fmt_hz")]
    pub chorus_rate: FloatParam,
    #[param(name = "Phaser", group = "Motion", range = "linear(0, 1)", default = 0.0, unit = "%")]
    pub phaser: FloatParam,
    #[param(name = "Phaser Rate", group = "Motion", range = "log(0.05, 6)", default = 0.4, format = "fmt_hz")]
    pub phaser_rate: FloatParam,
    #[param(name = "Tremolo", group = "Motion", range = "linear(0, 1)", default = 0.0, unit = "%")]
    pub tremolo: FloatParam,
    #[param(name = "Tremolo Rate", group = "Motion", range = "log(0.3, 9)", default = 3.0, format = "fmt_hz")]
    pub tremolo_rate: FloatParam,

    #[param(name = "Space", group = "Light", range = "linear(0, 1)", default = 0.0, unit = "%")]
    pub space: FloatParam,
    #[param(name = "Decay", group = "Light", range = "log(0.5, 8)", default = 2.4, format = "fmt_s")]
    pub decay: FloatParam,
    /// The hump in the middle that records have and converters have not.
    #[param(name = "Lamp", group = "Light", range = "linear(0, 1.5)", default = 1.0, unit = "%")]
    pub lamp: FloatParam,
    #[param(name = "Volume", group = "Light", range = "linear(-24, 12)", default = 0.0, unit = "dB")]
    pub volume: FloatParam,

    #[param(name = "Concert Pitch", short_name = "Pitch", group = "Tuning", range = "linear(430, 450)", default = 440.0, format = "fmt_a4")]
    pub a4: FloatParam,
    /// 100 % as measured, 0 equal temperament from end to end.
    #[param(name = "Stretch", group = "Tuning", range = "linear(0, 2)", default = 1.0, unit = "%")]
    pub stretch: FloatParam,
    #[param(name = "Bend Range", short_name = "Bend", group = "Tuning", range = "discrete(0, 12)", default = 2, format = "fmt_st")]
    pub bend_range: IntParam,
    #[param(name = "Hour", group = "Window", default = 0)]
    pub hour: EnumParam<HourP>,

    #[skip]
    pub ui: UiShared,
}

impl LuxlandParams {
    pub fn fmt_both(&self, v: f64) -> String {
        if v.abs() < 0.005 { "0".into() } else { format!("{:+.0}", 100.0 * v) }
    }
    pub fn fmt_times(&self, v: f64) -> String {
        format!("x {v:.2}")
    }
    pub fn fmt_touch(&self, v: f64) -> String {
        match v {
            v if v < -0.05 => format!("{:.0} heavy", -100.0 * v),
            v if v > 0.05 => format!("{:.0} light", 100.0 * v),
            _ => "As it is".into(),
        }
    }
    pub fn fmt_hz(&self, v: f64) -> String {
        if v < 1.0 { format!("{v:.2} Hz") } else { format!("{v:.1} Hz") }
    }
    pub fn fmt_s(&self, v: f64) -> String {
        format!("{v:.1} s")
    }
    pub fn fmt_a4(&self, v: f64) -> String {
        format!("{v:.1} Hz")
    }
    pub fn fmt_st(&self, v: f64) -> String {
        format!("{v:.0} st")
    }

    pub fn controls(&self) -> Controls {
        Controls {
            tone: self.tone.value().to_index().min(TONES - 1),
            second: self.second.value().to_index().checked_sub(1),
            blend: self.blend.value(),
            shade: Shade { body: self.body.value(), bright: self.bright.value(), punch: self.punch.value(), damp: 1.0 / self.release.value().max(0.05) },
            touch: self.touch.value(),
            lamp: self.lamp.value(),
            chorus: self.chorus.value(),
            chorus_hz: self.chorus_rate.value(),
            phaser: self.phaser.value(),
            phaser_hz: self.phaser_rate.value(),
            tremolo: self.tremolo.value(),
            tremolo_hz: self.tremolo_rate.value(),
            space: self.space.value(),
            decay: self.decay.value(),
            a4: self.a4.value(),
            stretch: self.stretch.value(),
            bend_range: self.bend_range.value() as f32,
            volume_db: self.volume.value(),
        }
    }
}

/// Preset key (the field's name) → parameter. Whatever is not here is not
/// part of a preset: the hour, the pitch of the orchestra, the player's hand.
pub const KEYS: [(&str, LuxlandParamsParamId); 18] = {
    use LuxlandParamsParamId as P;
    [
        ("tone", P::Tone),
        ("second", P::Second),
        ("blend", P::Blend),
        ("body", P::Body),
        ("bright", P::Bright),
        ("punch", P::Punch),
        ("release", P::Release),
        ("chorus", P::Chorus),
        ("chorus_rate", P::ChorusRate),
        ("phaser", P::Phaser),
        ("phaser_rate", P::PhaserRate),
        ("tremolo", P::Tremolo),
        ("tremolo_rate", P::TremoloRate),
        ("space", P::Space),
        ("decay", P::Decay),
        ("lamp", P::Lamp),
        ("volume", P::Volume),
        ("stretch", P::Stretch),
    ]
};

/// Set a control by its preset key, in plain units.
pub fn set_named(c: &mut Controls, key: &str, v: f64) -> bool {
    let f = v as f32;
    let i = v.round().max(0.0) as usize;
    match key {
        "tone" => c.tone = i.min(TONES - 1),
        "second" => c.second = i.min(TONES).checked_sub(1),
        "blend" => c.blend = f,
        "body" => c.shade.body = f,
        "bright" => c.shade.bright = f,
        "punch" => c.shade.punch = f,
        "release" => c.shade.damp = 1.0 / f.max(0.05),
        "touch" => c.touch = f,
        "chorus" => c.chorus = f,
        "chorus_rate" => c.chorus_hz = f,
        "phaser" => c.phaser = f,
        "phaser_rate" => c.phaser_hz = f,
        "tremolo" => c.tremolo = f,
        "tremolo_rate" => c.tremolo_hz = f,
        "space" => c.space = f,
        "decay" => c.decay = f,
        "lamp" => c.lamp = f,
        "volume" => c.volume_db = f,
        "a4" => c.a4 = f,
        "stretch" => c.stretch = f,
        "bend_range" => c.bend_range = f,
        _ => return false,
    }
    true
}

/// Audio thread → editor, lock-free.
pub struct UiShared {
    /// Key of each note in the picture (0: none).
    pub key: [AtomicU32; SHOWN],
    /// Light on each of its lines.
    pub line: [[AtomicU32; LINES]; SHOWN],
    pub sustain: AtomicU32,
    /// Where the tremolo has the sound.
    pub side: AtomicU32,
    /// Bumped by the editor when it loads a preset: notes are silenced.
    pub preset_epoch: AtomicU32,
}

impl Default for UiShared {
    fn default() -> Self {
        Self {
            key: std::array::from_fn(|_| AtomicU32::new(0)),
            line: std::array::from_fn(|_| std::array::from_fn(|_| AtomicU32::new(0))),
            sustain: AtomicU32::new(0),
            side: AtomicU32::new(0),
            preset_epoch: AtomicU32::new(0),
        }
    }
}

impl UiShared {
    pub fn show(&self, notes: &[Glow; SHOWN]) {
        for ((g, key), line) in notes.iter().zip(&self.key).zip(&self.line) {
            let was = key.swap(u32::from(g.key), Ordering::Relaxed);
            if g.key != 0 || was != 0 {
                for (l, a) in line.iter().zip(g.line) {
                    store_f32(l, a);
                }
            }
        }
    }
}

#[inline]
pub fn store_f32(a: &AtomicU32, v: f32) {
    a.store(v.to_bits(), Ordering::Relaxed);
}

#[inline]
pub fn load_f32(a: &AtomicU32) -> f32 {
    f32::from_bits(a.load(Ordering::Relaxed))
}
