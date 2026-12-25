//! Who plays, and in what order it all happens.
//!
//! Notes → chorus → phaser → tremolo → lamp → room → out.

use super::atlas::{Atlas, HOUSE_PITCH, TONES, atlas};
use super::desk::Desk;
use super::motion::{Chorus, Glide, Phaser, Tremolo};
use super::space::Space;
use super::voice::{Shade, Voice};
use super::{amp, exp2};

/// Notes that may sound at once, and places kept free for those on their
/// way out.
const POLYPHONY: usize = 48;
const SPARE: usize = 10;
/// Controls are looked at this often, samples.
const CHUNK: usize = 64;
/// Full scale of the measurements against ours: a chord played firmly is
/// about -20 LUFS, and there is room for the other hand.
const HOUSE_LEVEL: f32 = 0.12;
/// Everybody at the table is equally loud (`tools/level.py`), dB.
const TRIM: [f32; TONES] = [-0.6, 2.0, 3.1, 7.7, 0.0, 1.1, -1.5, -0.8, 3.2, 3.6, 4.1, 5.5, 1.8, 4.7, 6.7, 4.4];
/// Lines of the picture, and notes shown in it.
pub const LINES: usize = 12;
pub const SHOWN: usize = 24;

#[derive(Clone, Copy)]
pub struct Controls {
    pub tone: usize,
    /// A second resident under the same keys, and how loud (0 … 1).
    pub second: Option<usize>,
    pub blend: f32,
    pub shade: Shade,
    /// -1 heavy … 1 light, 0 as measured.
    pub touch: f32,
    /// The hump in the middle that a small loudspeaker or a warm desk puts
    /// there: 1 as known from the records, 0 straight from the converter.
    pub lamp: f32,
    pub chorus: f32,
    pub chorus_hz: f32,
    pub phaser: f32,
    pub phaser_hz: f32,
    pub tremolo: f32,
    pub tremolo_hz: f32,
    pub space: f32,
    pub decay: f32,
    pub a4: f32,
    /// 1 as measured, 0 equal temperament to the end of the keyboard.
    pub stretch: f32,
    pub bend_range: f32,
    pub volume_db: f32,
}

/// A bell filter whose height can move while it is ringing.
struct Lamp {
    s: [[f32; 2]; 2],
    c: [f32; 5],
    db: f32,
    fs: f32,
}

impl Lamp {
    fn new(fs: f32) -> Self {
        let mut l = Self { s: [[0.0; 2]; 2], c: [1.0, 0.0, 0.0, 0.0, 0.0], db: f32::NAN, fs };
        l.set(0.0);
        l
    }

    fn set(&mut self, db: f32) {
        if db == self.db {
            return;
        }
        self.db = db;
        // 350 Hz and very wide: it is a slope with a middle.
        let w = std::f32::consts::TAU * 350.0 / self.fs;
        let (alpha, a) = (w.sin() / 0.4, amp(0.5 * db));
        let k = 1.0 / (1.0 + alpha / a);
        self.c = [(1.0 + alpha * a) * k, -2.0 * w.cos() * k, (1.0 - alpha * a) * k, -2.0 * w.cos() * k, (1.0 - alpha / a) * k];
    }

    fn process(&mut self, side: usize, x: &mut [f32]) {
        let [b0, b1, b2, a1, a2] = self.c;
        let [mut s1, mut s2] = self.s[side];
        for x in x {
            let y = b0 * *x + s1;
            s1 = b1 * *x - a1 * y + s2;
            s2 = b2 * *x - a2 * y;
            *x = y;
        }
        self.s[side] = [s1, s2];
    }
}

/// The line of the picture for a strand this many octaves over the
/// fundamental.
pub fn line_of(height: f32) -> usize {
    ((height.max(0.0) * 2.1) as usize).min(LINES - 1)
}

/// A note as the picture needs it: which key, and how much light on each line.
#[derive(Clone, Copy, Default)]
pub struct Glow {
    pub key: u8,
    pub line: [f32; LINES],
}

pub struct Engine {
    atlas: &'static Atlas,
    voices: Vec<Voice>,
    chorus: Chorus,
    phaser: Phaser,
    tremolo: Tremolo,
    lamp: Lamp,
    space: Space,
    volume: Glide,
    lift: Glide,
    bend: Glide,
    bend_goal: f32,
    wheel: f32,
    pedal: bool,
    sostenuto: bool,
    soft: bool,
    pinned: Vec<u64>,
    clock: u64,
    desk: Desk,
    /// Samples since anything was heard.
    quiet: u32,
    asleep: bool,
    fs: f32,
}

impl Engine {
    pub fn new(fs: f64) -> Self {
        let f = fs as f32;
        Self {
            atlas: atlas(),
            voices: (0..POLYPHONY + SPARE).map(|_| Voice::new(f)).collect(),
            chorus: Chorus::new(f),
            phaser: Phaser::new(f),
            tremolo: Tremolo::new(f),
            lamp: Lamp::new(f),
            space: Space::new(f),
            volume: Glide(0.0),
            lift: Glide(f32::NAN),
            bend: Glide(0.0),
            bend_goal: 0.0,
            wheel: 0.0,
            pedal: false,
            sostenuto: false,
            soft: false,
            pinned: Vec::with_capacity(POLYPHONY + SPARE),
            clock: 0,
            desk: Desk::new(fs),
            quiet: 0,
            asleep: true,
            fs: f,
        }
    }

    pub fn rate(&self) -> f32 {
        self.fs
    }

    /// Everything stops now.
    pub fn panic(&mut self) {
        for v in &mut self.voices {
            v.stop();
        }
        self.pinned.clear();
        self.desk.clear();
        self.chorus.clear();
        self.phaser.clear();
        self.space.clear();
        self.lamp.s = [[0.0; 2]; 2];
        self.asleep = true;
    }

    fn place(&mut self) -> usize {
        let sounding = self.voices.iter().filter(|v| v.active() && !v.leaving()).count();
        if sounding >= POLYPHONY {
            // The quietest goes, those already let go first.
            let who = (0..self.voices.len()).filter(|i| self.voices[*i].active() && !self.voices[*i].leaving()).min_by(|a, b| {
                let k = |i: usize| (!self.voices[i].released(), self.voices[i].loudness());
                k(*a).partial_cmp(&k(*b)).unwrap_or(std::cmp::Ordering::Equal)
            });
            if let Some(i) = who {
                self.voices[i].leave();
            }
        }
        self.voices.iter().position(|v| !v.active()).unwrap_or_else(|| {
            // More than there are places at once: take the oldest of the leaving.
            (0..self.voices.len()).filter(|i| self.voices[*i].leaving()).min_by_key(|i| self.voices[*i].age).unwrap_or(0)
        })
    }

    /// `velocity` 0 … 1.
    pub fn note_on(&mut self, key: u8, velocity: f32, channel: u8, c: &Controls) {
        self.asleep = false;
        self.quiet = 0;
        let hand = velocity.clamp(0.0, 1.0).powf(exp2(-0.9 * c.touch)) * if self.soft { 0.74 } else { 1.0 };
        let v = (127.0 * hand).clamp(1.0, 127.0);
        let tune = c.a4 / 440.0 * exp2(-HOUSE_PITCH / 1200.0);
        let ratio = exp2(self.bend.0 / 12.0);
        let second = c.second.filter(|_| c.blend > 0.0).map(|t| (t, super::db(c.blend * c.blend)));
        let first = c.tone.min(TONES - 1);
        let wait = self.desk.strike(self.clock + 1, first, self.atlas.tones[first].core);
        for (tone, db) in std::iter::once((c.tone, 0.0)).chain(second) {
            let i = self.place();
            self.clock += 1;
            let tone = tone.min(TONES - 1);
            let zone = self.atlas.tones[tone].zone(key);
            let voice = &mut self.voices[i];
            voice.strike(self.atlas, zone, key, v, db + TRIM[tone], tune, ratio, c.stretch, c.shade);
            voice.wait = wait;
            (voice.channel, voice.down, voice.kept, voice.age) = (channel, true, false, self.clock);
        }
    }

    pub fn note_off(&mut self, key: u8, channel: u8) {
        for v in self.voices.iter_mut().filter(|v| v.active() && v.down && v.key == key && v.channel == channel) {
            v.down = false;
            if self.pedal || self.pinned.contains(&v.age) {
                v.kept = true;
            } else {
                v.release();
                self.desk.release(v.age);
            }
        }
    }

    fn let_go(&mut self) {
        for v in self.voices.iter_mut().filter(|v| v.active() && v.kept) {
            if !self.pedal && !self.pinned.contains(&v.age) {
                v.kept = false;
                v.release();
                self.desk.release(v.age);
            }
        }
    }

    pub fn pedal(&mut self, on: bool) {
        self.pedal = on;
        if !on {
            self.let_go();
        }
    }

    pub fn pedal_down(&self) -> bool {
        self.pedal
    }

    /// The middle pedal keeps the keys that are down when it is pressed.
    pub fn sostenuto(&mut self, on: bool) {
        if on == self.sostenuto {
            return;
        }
        self.sostenuto = on;
        self.pinned.clear();
        if on {
            self.pinned.extend(self.voices.iter().filter(|v| v.active() && v.down).map(|v| v.age));
        } else {
            self.let_go();
        }
    }

    pub fn soft(&mut self, on: bool) {
        self.soft = on;
    }

    /// 0 … 1, added to the tremolo.
    pub fn wheel(&mut self, v: f32) {
        self.wheel = v;
    }

    /// -1 … 1.
    pub fn set_bend(&mut self, v: f32) {
        self.bend_goal = v;
    }

    pub fn all_off(&mut self) {
        self.pinned.clear();
        for v in self.voices.iter_mut().filter(|v| v.active()) {
            (v.down, v.kept) = (false, false);
            v.release();
            self.desk.release(v.age);
        }
    }

    pub fn reset_controllers(&mut self) {
        (self.wheel, self.bend_goal, self.soft) = (0.0, 0.0, false);
        self.sostenuto(false);
        self.pedal(false);
    }

    pub fn process(&mut self, c: &Controls, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.chunks_mut(CHUNK).zip(right.chunks_mut(CHUNK)) {
            self.chunk(c, l, r);
        }
    }

    fn chunk(&mut self, c: &Controls, left: &mut [f32], right: &mut [f32]) {
        left.fill(0.0);
        self.desk.pass(left.len());
        let glide = 1.0 - exp2(-(left.len() as f32) / (0.006 * self.fs));
        let bend = self.bend.to(self.bend_goal * c.bend_range, glide);
        if self.asleep {
            right.fill(0.0);
            return;
        }
        let ratio = exp2(bend / 12.0);
        let mut any = false;
        for v in self.voices.iter_mut().filter(|v| v.active()) {
            v.bend(ratio);
            v.shade(self.atlas, c.shade);
            any |= v.render(left);
        }
        right.copy_from_slice(left);
        let core = self.atlas.tones[c.tone.min(TONES - 1)].core;
        self.chorus.process(left, right, c.chorus, c.chorus_hz, core);
        self.phaser.process(left, right, c.phaser, c.phaser_hz);
        self.tremolo.process(left, right, c.tremolo.max(self.wheel), c.tremolo_hz);
        if self.lift.0.is_nan() {
            self.lift.0 = c.lamp;
            self.volume.0 = c.volume_db;
        }
        let lift = self.lift.to(c.lamp, glide);
        self.lamp.set(8.0 * lift);
        self.lamp.process(0, left);
        self.lamp.process(1, right);
        self.space.process(left, right, c.space, c.decay);
        let from = amp(self.volume.0 - 4.0 * lift) * HOUSE_LEVEL;
        let to = amp(self.volume.to(c.volume_db, glide) - 4.0 * lift) * HOUSE_LEVEL;
        let step = (to - from) / left.len() as f32;
        let mut peak = 0.0f32;
        for x in [left, right] {
            let mut g = from;
            for x in x {
                g += step;
                *x = ceiling(*x * g);
                peak = peak.max(x.abs());
            }
        }
        self.quiet = if any || peak > 3e-6 { 0 } else { self.quiet + CHUNK as u32 };
        if self.quiet as f32 > 0.5 * self.fs {
            self.asleep = true;
            self.space.clear();
            self.chorus.clear();
            self.phaser.clear();
            self.lamp.s = [[0.0; 2]; 2];
        }
    }

    pub fn asleep(&self) -> bool {
        self.asleep
    }

    /// Where the tremolo has the sound now.
    pub fn side(&self) -> f32 {
        self.tremolo.side()
    }

    /// The loudest notes, for the picture.
    pub fn glow(&self, out: &mut [Glow; SHOWN]) {
        let mut n = 0;
        for v in self.voices.iter().filter(|v| v.active() && !v.leaving()) {
            let mut g = Glow { key: v.key, ..Glow::default() };
            for (height, a) in v.strands() {
                g.line[line_of(height)] += a * a;
            }
            for l in &mut g.line {
                *l = l.sqrt();
            }
            if n < SHOWN {
                out[n] = g;
                n += 1;
            } else {
                let sum = |g: &Glow| g.line.iter().sum::<f32>();
                if let Some(low) = out.iter_mut().min_by(|a, b| sum(a).total_cmp(&sum(b)))
                    && sum(low) < sum(&g)
                {
                    *low = g;
                }
            }
        }
        out[n..].fill(Glow::default());
    }
}

/// Straight up to -3 dB, and never past full scale.
#[inline]
fn ceiling(x: f32) -> f32 {
    const KNEE: f32 = 0.7;
    let a = x.abs();
    if a <= KNEE {
        return x;
    }
    let u = (a - KNEE) / (1.0 - KNEE);
    x.signum() * (KNEE + (1.0 - KNEE) * u / (1.0 + u))
}
