//! One key, struck.
//!
//! Every partial is a small arrow that turns once per cycle. Partials belong
//! to strands; a strand has one loudness, and that is all there is to say
//! about it at any moment. So a note is: a bank of arrows, a handful of
//! straight lines in decibels, and a knock.

use super::atlas::{Atlas, FLOOR, LEVELS, MAX_PARTIALS, MAX_STRANDS, NODES, SHAPES, Strand, Zone, key_hz};
use super::grain::Knock;
use super::{amp, lerp};
use std::f64::consts::TAU;

pub const LANES: usize = 8;
/// The longest stretch over which a strand's loudness is a straight line.
pub const STEP: usize = 64;
/// The same while the hammer is still at work, and right after.
const FIRST_STEP: usize = 8;
const FIRST: f32 = 0.03;
const EARLY_STEP: usize = 16;
const EARLY: f32 = 0.09;
/// Below this a strand is over.
const SILENCE: f32 = -104.0;
/// How long a strand takes to come in, seconds.
const FADE_IN: f32 = 0.0015;

/// What the hand on the controls does to a sounding note.
#[derive(Clone, Copy, PartialEq)]
pub struct Shade {
    /// -1 … 1: the fundamental and its neighbours.
    pub body: f32,
    /// -1 … 1: the colour of a softer or a harder hand at the same loudness.
    pub bright: f32,
    /// 0 … 2, 1 as measured: the hammer.
    pub punch: f32,
    /// Times the measured speed of the dampers.
    pub damp: f32,
}

impl Default for Shade {
    fn default() -> Self {
        Self { body: 0.0, bright: 0.0, punch: 1.0, damp: 1.0 }
    }
}

#[repr(C, align(32))]
struct Bank {
    re: [f32; MAX_PARTIALS],
    im: [f32; MAX_PARTIALS],
    wr: [f32; MAX_PARTIALS],
    wi: [f32; MAX_PARTIALS],
    a: [f32; MAX_PARTIALS],
    da: [f32; MAX_PARTIALS],
    hz: [f32; MAX_PARTIALS],
    /// One over the square of the gain: arrows are held to their length.
    len: [f32; MAX_PARTIALS],
    of: [u8; MAX_PARTIALS],
    n: usize,
}

#[derive(Clone, Copy)]
struct Fade {
    on: f32,
    release: f32,
    nodes: usize,
    time: [f32; NODES],
    db: [f32; NODES],
    slope: [f32; NODES],
    /// How much faster its arrows turn between two nodes, Hz, and where they
    /// point to begin with.
    drift: Option<[f32; NODES]>,
    turn: f32,
    node: usize,
    /// Loudness added by the hand and the controls, where it is and where it goes.
    gain: f32,
    goal: f32,
    /// Amplitude at the edge of the last step.
    now: f32,
    /// Level when the damper came down.
    held: f32,
    alive: bool,
}

impl Fade {
    const NONE: Self = Self {
        on: 0.0,
        release: 100.0,
        nodes: 1,
        time: [0.0; NODES],
        db: [0.0; NODES],
        slope: [0.0; NODES],
        drift: None,
        turn: 0.0,
        node: 0,
        gain: FLOOR,
        goal: FLOOR,
        now: 0.0,
        held: 0.0,
        alive: false,
    };

    /// The line in decibels, read forwards.
    fn at(&mut self, t: f32) -> f32 {
        while self.node + 1 < self.nodes && t >= self.time[self.node + 1] {
            self.node += 1;
        }
        self.db[self.node] + self.slope[self.node] * (t - self.time[self.node])
    }
}

pub struct Voice {
    bank: Box<Bank>,
    fades: [Fade; MAX_STRANDS],
    knock: Knock,
    zone: Option<&'static Zone>,
    strands: usize,
    fs: f32,
    /// Seconds since the key went down.
    t: f64,
    off_at: Option<f32>,
    /// Counts down while another note needs the place.
    leaving: Option<f32>,
    vel: f32,
    level: f32,
    ratio: f32,
    steps: u32,
    shade: Shade,
    pub key: u8,
    pub channel: u8,
    /// The key is down.
    pub down: bool,
    /// Kept by the pedal.
    pub kept: bool,
    pub age: u64,
    /// Samples until it is this one's turn to begin.
    pub wait: u32,
}

pub(crate) fn level(at: &[f32; LEVELS], s: &Strand, v: f32) -> f32 {
    let i = at.iter().position(|a| v < *a).unwrap_or(LEVELS - 1).clamp(1, LEVELS - 1);
    let u = (v - at[i - 1]) / (at[i] - at[i - 1]);
    lerp(s.level[i - 1], s.level[i], u).clamp(FLOOR, 12.0)
}

impl Voice {
    pub fn new(fs: f32) -> Self {
        let bank = Bank {
            re: [0.0; MAX_PARTIALS],
            im: [0.0; MAX_PARTIALS],
            wr: [0.0; MAX_PARTIALS],
            wi: [0.0; MAX_PARTIALS],
            a: [0.0; MAX_PARTIALS],
            da: [0.0; MAX_PARTIALS],
            hz: [0.0; MAX_PARTIALS],
            len: [0.0; MAX_PARTIALS],
            of: [0; MAX_PARTIALS],
            n: 0,
        };
        Self {
            bank: Box::new(bank),
            fades: [Fade::NONE; MAX_STRANDS],
            knock: Knock::new(),
            zone: None,
            strands: 0,
            fs,
            t: 0.0,
            off_at: None,
            leaving: None,
            vel: 0.0,
            level: 0.0,
            ratio: 1.0,
            steps: 0,
            shade: Shade::default(),
            key: 0,
            channel: 0,
            down: false,
            kept: false,
            age: 0,
            wait: 0,
        }
    }

    pub fn active(&self) -> bool {
        self.zone.is_some()
    }

    pub fn leaving(&self) -> bool {
        self.leaving.is_some()
    }

    pub fn released(&self) -> bool {
        self.off_at.is_some()
    }

    /// `v`: 1 … 127, fractions allowed. `tune`: everything that moves the
    /// pitch as a whole when the key goes down. `ratio`: the bend.
    pub fn strike(&mut self, atlas: &Atlas, zone: &'static Zone, key: u8, v: f32, gain_db: f32, tune: f32, ratio: f32, stretch: f32, shade: Shade) {
        let place = usize::from(key.clamp(zone.lo, zone.hi) - zone.lo);
        let steps = f32::from(key) - f32::from(zone.key);
        // The stretch that was measured is in the partials already.
        let extra = (stretch - 1.0) * zone.stretch[place];
        let shift = f64::from(tune) * (f64::from(steps) / 12.0 + f64::from(extra) / 1200.0).exp2();
        self.zone = Some(zone);
        self.strands = zone.strands.len();
        self.key = key;
        self.vel = v;
        self.level = gain_db;
        self.t = 0.0;
        self.wait = 0;
        self.off_at = None;
        self.leaving = None;
        self.steps = 0;
        self.shade = shade;
        self.ratio = ratio;
        // Played higher it all happens sooner, like a tape.
        let pace = (1.0 / (f64::from(steps) / 12.0).exp2()) as f32;
        let s = atlas.shape_at.iter().position(|a| v < *a).unwrap_or(SHAPES - 1).clamp(1, SHAPES - 1);
        let u = ((v - atlas.shape_at[s - 1]) / (atlas.shape_at[s] - atlas.shape_at[s - 1])).clamp(0.0, 1.0);
        for (f, z) in self.fades.iter_mut().zip(&zone.strands) {
            *f = Fade { on: zone.start + (z.on - zone.start) * pace, release: z.release, nodes: z.nodes, time: z.time, alive: true, ..Fade::NONE };
            for i in 0..z.nodes {
                f.db[i] = lerp(z.shape[s - 1][i], z.shape[s][i], u);
            }
            for i in 0..z.nodes {
                f.slope[i] = if i + 1 < z.nodes {
                    (f.db[i + 1] - f.db[i]) / (f.time[i + 1] - f.time[i])
                } else if i > 0 {
                    f.slope[i - 1].min(-0.5)
                } else {
                    -6.0
                };
            }
        }
        for (f, z) in self.fades.iter_mut().zip(&zone.strands) {
            if let Some(d) = &z.drift {
                let at = |i: usize| lerp(d[s - 1][i], d[s][i], u);
                f.turn = at(0);
                f.drift = Some(std::array::from_fn(|i| if i + 1 < z.nodes { (at(i + 1) - at(i)) / (std::f32::consts::TAU * (z.time[i + 1] - z.time[i])) } else { 0.0 }));
            }
        }
        self.tint(atlas);
        for f in &mut self.fades[..self.strands] {
            f.gain = f.goal;
        }
        let b = &mut *self.bank;
        b.n = 0;
        let roof = zone.roof.min(0.499 * self.fs);
        for p in &zone.partials {
            let k = usize::from(p.strand);
            let hz = (f64::from(p.hz) * shift * (f64::from(zone.strands[k].cents[place]) / 1200.0).exp2()) as f32;
            if hz * ratio.max(1.0) > roof || self.fades[k].gain + super::db(p.gain) < SILENCE {
                continue;
            }
            let i = b.n;
            // The phases are those of the heard key; what is the same on all
            // keys is where every arrow points when the recipe begins.
            let moved = f64::from(hz * ratio - p.hz) * f64::from(zone.start);
            let (sin, cos) = (p.phase + self.fades[k].turn - (TAU * moved) as f32).sin_cos();
            (b.re[i], b.im[i]) = (p.gain * cos, p.gain * sin);
            b.len[i] = 1.0 / (p.gain * p.gain);
            b.hz[i] = hz;
            b.of[i] = p.strand;
            b.n += 1;
        }
        self.turn();
        for k in 0..self.strands {
            self.fades[k].now = self.aim(k, 0.0);
        }
        let punch = shade.punch;
        let hand: [f32; MAX_STRANDS] = std::array::from_fn(|k| if k < self.strands { amp(self.fades[k].gain) * punch } else { 0.0 });
        self.knock.strike(&zone.grains, &hand, (shift * f64::from(ratio)) as f32, pace, zone.start, roof, self.fs);
    }

    /// Loudness of every strand for this hand and these controls.
    fn tint(&mut self, atlas: &Atlas) {
        let Some(zone) = self.zone else { return };
        let Shade { body, bright, .. } = self.shade;
        let other = (self.vel + 42.0 * bright).clamp(3.0, 127.0);
        let (mut here, mut there) = (1e-12, 1e-12);
        if bright != 0.0 {
            for s in &zone.strands {
                let w = |v: f32| {
                    let a = amp(level(&atlas.at, s, v));
                    a * a * s.power
                };
                here += w(self.vel);
                there += w(other);
            }
        }
        let even = 0.5 * (super::db(here) - super::db(there));
        for (f, s) in self.fades.iter_mut().zip(&zone.strands) {
            let mut g = level(&atlas.at, s, if bright == 0.0 { self.vel } else { other }) + self.level;
            if bright != 0.0 {
                g += even + bright * (3.0 * (s.height - 1.0)).clamp(-4.0, 12.0);
            }
            if body != 0.0 {
                let low = 1.0 / (1.0 + (s.height.max(0.0) / 1.35).powi(4));
                g += body * 10.0 * low;
            }
            f.goal = g;
        }
    }

    /// How fast each arrow turns.
    fn turn(&mut self) {
        let b = &mut *self.bank;
        let k = TAU / f64::from(self.fs) * f64::from(self.ratio);
        for i in 0..b.n {
            let f = &self.fades[usize::from(b.of[i])];
            let more = f.drift.map_or(0.0, |d| d[f.node]);
            let by = f64::from(b.hz[i] + more) * k;
            let (s, c) = by.sin_cos();
            // Bent out of what the host's rate can carry: it falls silent.
            (b.wr[i], b.wi[i]) = if by < std::f64::consts::PI { (c as f32, s as f32) } else { (0.0, 0.0) };
        }
        for i in b.n..b.n.next_multiple_of(LANES).min(MAX_PARTIALS) {
            (b.re[i], b.im[i], b.wr[i], b.wi[i], b.a[i], b.da[i]) = (0.0, 0.0, 1.0, 0.0, 0.0, 0.0);
        }
    }

    pub fn bend(&mut self, ratio: f32) {
        if (ratio - self.ratio).abs() > 1e-7 && self.active() {
            self.ratio = ratio;
            self.turn();
        }
    }

    pub fn shade(&mut self, atlas: &Atlas, shade: Shade) {
        if shade != self.shade && self.active() {
            self.shade = shade;
            self.tint(atlas);
        }
    }

    pub fn release(&mut self) {
        if self.off_at.is_none() {
            let t = self.t as f32;
            for f in &mut self.fades[..self.strands] {
                f.held = f.at(t);
            }
            self.off_at = Some(t);
        }
    }

    /// Make room within a few milliseconds.
    pub fn leave(&mut self) {
        if self.leaving.is_none() {
            self.leaving = Some(0.004);
        }
    }

    pub fn stop(&mut self) {
        self.zone = None;
        self.down = false;
        self.kept = false;
        self.knock.stop();
    }

    /// Amplitude of strand `k` at time `t`.
    fn aim(&mut self, k: usize, t: f32) -> f32 {
        let f = &mut self.fades[k];
        if t < f.on {
            return 0.0;
        }
        let line = match self.off_at {
            Some(t0) => {
                let own = -f.slope[f.node];
                f.held - (t - t0) * (f.release * self.shade.damp).max(own)
            }
            None => f.at(t),
        };
        let mut db = line + f.gain;
        if self.shade.punch != 1.0 {
            db += 5.0 * (self.shade.punch - 1.0) * super::exp2(-t * 36.0);
        }
        if db < SILENCE && t > f.on + 0.05 {
            f.alive = false;
            return 0.0;
        }
        let gate = if f.on <= 0.0 { 1.0 } else { ((t - f.on) / FADE_IN).min(1.0) };
        let gate = gate * gate * (3.0 - 2.0 * gate);
        amp(db) * gate
    }

    /// Adds the note to `out`. Returns false when it is over.
    pub fn render(&mut self, out: &mut [f32]) -> bool {
        if self.zone.is_none() {
            return false;
        }
        let mut done = (self.wait as usize).min(out.len());
        self.wait -= done as u32;
        while done < out.len() {
            let step = match self.t as f32 {
                t if t < FIRST => FIRST_STEP,
                t if t < EARLY => EARLY_STEP,
                _ => STEP,
            };
            let n = step.min(out.len() - done);
            if !self.step(&mut out[done..done + n]) {
                self.stop();
                return false;
            }
            done += n;
        }
        true
    }

    fn step(&mut self, out: &mut [f32]) -> bool {
        let n = out.len();
        let dt = n as f64 / f64::from(self.fs);
        let end = (self.t + dt) as f32;
        let mut room = 1.0;
        if let Some(left) = &mut self.leaving {
            *left -= dt as f32;
            room = (*left / 0.004).max(0.0);
        }
        let glide = (dt as f32 * 60.0).min(1.0);
        let inv = 1.0 / n as f32;
        let mut slope = [0.0f32; MAX_STRANDS];
        let mut start = [0.0f32; MAX_STRANDS];
        let (mut any, mut died, mut turned) = (false, false, false);
        for k in 0..self.strands {
            if !self.fades[k].alive {
                continue;
            }
            let f = &mut self.fades[k];
            f.gain += (f.goal - f.gain) * glide;
            start[k] = f.now;
            let node = f.node;
            let to = self.aim(k, end) * room;
            turned |= self.fades[k].drift.is_some() && self.fades[k].node != node;
            self.fades[k].now = to;
            slope[k] = (to - start[k]) * inv;
            any |= self.fades[k].alive;
            died |= !self.fades[k].alive;
        }
        let b = &mut *self.bank;
        for i in 0..b.n {
            let k = usize::from(b.of[i]) % MAX_STRANDS;
            b.a[i] = start[k];
            b.da[i] = slope[k];
        }
        run(b, out);
        let ringing = self.knock.render(out, room);
        self.steps += 1;
        if died {
            self.sweep();
        }
        if turned {
            self.turn();
        }
        if self.steps.is_multiple_of(16) {
            let b = &mut *self.bank;
            for i in 0..b.n {
                let m = 1.5 - 0.5 * (b.re[i] * b.re[i] + b.im[i] * b.im[i]) * b.len[i];
                b.re[i] *= m;
                b.im[i] *= m;
            }
        }
        self.t += dt;
        (any || ringing) && self.leaving.is_none_or(|l| l > 0.0)
    }

    /// Partials of strands that are over make room.
    fn sweep(&mut self) {
        let b = &mut *self.bank;
        let mut to = 0;
        for i in 0..b.n {
            if self.fades[usize::from(b.of[i])].alive {
                (b.re[to], b.im[to], b.wr[to], b.wi[to]) = (b.re[i], b.im[i], b.wr[i], b.wi[i]);
                (b.hz[to], b.len[to], b.of[to]) = (b.hz[i], b.len[i], b.of[i]);
                to += 1;
            }
        }
        b.n = to;
        for i in to..to.next_multiple_of(LANES).min(MAX_PARTIALS) {
            (b.re[i], b.im[i], b.wr[i], b.wi[i], b.a[i], b.da[i]) = (0.0, 0.0, 1.0, 0.0, 0.0, 0.0);
        }
    }

    /// Loudness now, for whoever has to choose which note to give up.
    pub fn loudness(&self) -> f32 {
        self.fades[..self.strands].iter().filter(|f| f.alive).map(|f| f.now * f.now).sum()
    }

    /// Height and amplitude of each strand, for the picture.
    pub fn strands(&self) -> impl Iterator<Item = (f32, f32)> + '_ {
        let strands = self.zone.map_or(&[][..], |z| &z.strands);
        strands.iter().zip(&self.fades).filter(|(_, f)| f.alive).map(|(s, f)| (s.height, f.now * s.power.sqrt()))
    }
}

/// The arrows turn, and their shadows are added up.
#[inline(never)]
fn run(b: &mut Bank, out: &mut [f32]) {
    let n = out.len().min(STEP);
    let mut sum = [[0.0f32; LANES]; STEP];
    let groups = b.n.div_ceil(LANES);
    for g in 0..groups {
        let r = g * LANES..(g + 1) * LANES;
        let load = |a: &[f32; MAX_PARTIALS]| -> [f32; LANES] { a[r.clone()].try_into().expect("lanes") };
        let (mut re, mut im, mut a) = (load(&b.re), load(&b.im), load(&b.a));
        let (wr, wi, da) = (load(&b.wr), load(&b.wi), load(&b.da));
        for s in &mut sum[..n] {
            for i in 0..LANES {
                s[i] += re[i] * a[i];
                a[i] += da[i];
                let x = re[i] * wr[i] - im[i] * wi[i];
                im[i] = re[i] * wi[i] + im[i] * wr[i];
                re[i] = x;
            }
        }
        b.re[r.clone()].copy_from_slice(&re);
        b.im[r.clone()].copy_from_slice(&im);
    }
    for (o, s) in out.iter_mut().zip(&sum) {
        let (x, y) = (s[0] + s[1] + s[2] + s[3], s[4] + s[5] + s[6] + s[7]);
        *o += x + y;
    }
}

/// The pitch of a key before anything else is done to it.
pub fn nominal(key: u8) -> f32 {
    key_hz(f32::from(key))
}
