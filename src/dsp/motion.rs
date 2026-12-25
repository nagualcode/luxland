//! What keeps a digital piano from standing still: a chorus of two hands
//! that move against each other, a phaser, and a tremolo that walks from one
//! side to the other.

use super::exp2;
use std::f32::consts::TAU;

/// Follows a control without a step, and rests exactly on it.
#[derive(Clone, Copy, Default)]
pub struct Glide(pub f32);

impl Glide {
    #[inline]
    pub fn to(&mut self, goal: f32, k: f32) -> f32 {
        let d = goal - self.0;
        self.0 = if d.abs() < 1e-5 { goal } else { self.0 + d * k };
        self.0
    }
}

/// -1 … 1, straight lines.
#[inline]
fn triangle(p: f32) -> f32 {
    1.0 - 4.0 * (p - (p + 0.5).floor()).abs()
}

// ---- chorus ------------------------------------------------------------

/// The two taps of a chorus at rest, milliseconds (for a tone whose home is
/// 20 kHz; one from 32 kHz runs in proportion).
const NEAR_MS: f32 = 5.15;
const FAR_MS: f32 = 5.90;
const DRY: f32 = 0.962;
const WET: f32 = 0.95;
/// What the taps add to the power of a chord. The whole is turned down by as
/// much, so that the chorus makes it wider and not louder.
const MORE: f32 = 1.95;

/// The delays are read between two of their own samples, which takes a little
/// off the top: this much of the previous one is in it, on average.
const BLUR: f32 = 0.115;
/// The longest of their samples in ours, twice, at 384 kHz.
const TRAIL: usize = 64;

/// Dry in the middle. What is added on one side is taken away on the other,
/// one sample of the original's later, so in mono next to nothing is left of
/// it: only a shimmer at the very top.
pub struct Chorus {
    line: Vec<f32>,
    at: usize,
    /// The last of what was added.
    trail: [f32; TRAIL],
    phase: f32,
    wet: Glide,
    swing: Glide,
    scale: Glide,
    fs: f32,
}

impl Chorus {
    pub fn new(fs: f32) -> Self {
        let len = ((fs * 0.016) as usize).next_power_of_two();
        Self { line: vec![0.0; len], at: 0, trail: [0.0; TRAIL], phase: 0.25, wet: Glide::default(), swing: Glide::default(), scale: Glide(1.0), fs }
    }

    pub fn clear(&mut self) {
        self.line.fill(0.0);
        self.trail.fill(0.0);
    }

    /// What was added a moment ago, `samples` whole ones and `f` of the next.
    #[inline]
    fn before(&self, samples: usize, f: f32) -> f32 {
        let x = |k: usize| self.trail[self.at.wrapping_sub(k) % TRAIL];
        x(samples) + f * (x(samples + 1) - x(samples))
    }

    #[inline]
    fn tap(&self, samples: f32) -> f32 {
        let mask = self.line.len() - 1;
        let i = samples as usize;
        let f = samples - i as f32;
        let x = |k: usize| self.line[(self.at + self.line.len() - i - k) & mask];
        // Four points, third order: the top octave survives.
        let (a, b, c, d) = (x(0), x(1), x(2), x(3));
        let c1 = 0.5 * (c - a);
        let c2 = a - 2.5 * b + 2.0 * c - 0.5 * d;
        let c3 = 0.5 * (d - a) + 1.5 * (b - c);
        ((c3 * f + c2) * f + c1) * f + b
    }

    /// `depth` 0 … 1, `rate` Hz, `core` kHz of the tone.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32], depth: f32, rate: f32, core: f32) {
        let on = depth > 0.0005;
        if !on && self.wet.0 == 0.0 {
            // Nothing to add: only keep the line fresh.
            let mask = self.line.len() - 1;
            for x in left.iter() {
                self.at = (self.at + 1) & mask;
                self.line[self.at] = *x;
            }
            return;
        }
        let (slow, k) = (1.0 / (0.03 * self.fs), rate / self.fs);
        let goal = (depth * 5.0).min(1.0);
        let swing = depth * (1.59 + 0.895 * depth);
        let ms = 0.001 * self.fs;
        let mask = self.line.len() - 1;
        let one = (ms / core).min(TRAIL as f32 / 2.0 - 2.0);
        let (one, two) = ((one as usize, one.fract()), ((2.0 * one) as usize, (2.0 * one).fract()));
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            self.at = (self.at + 1) & mask;
            self.line[self.at] = *l;
            let wet = self.wet.to(goal, slow);
            let swing = self.swing.to(swing, slow);
            let scale = self.scale.to(20.0 / core, slow) * ms;
            self.phase += k;
            self.phase -= self.phase.floor();
            let t = triangle(self.phase);
            let near = self.tap((NEAR_MS + swing * (1.0 - t)) * scale - 1.0);
            let far = self.tap((FAR_MS + swing * (1.0 + t)) * scale - 1.0);
            let even = 1.0 / (1.0 + MORE * wet * wet).sqrt();
            let dry = *l * (1.0 - wet * (1.0 - DRY));
            self.trail[self.at % TRAIL] = wet * WET * (near - far);
            let (a, b, c) = (self.trail[self.at % TRAIL], self.before(one.0, one.1), self.before(two.0, two.1));
            *l = even * (dry + a + BLUR * (b - a));
            *r = even * (dry - b - BLUR * (c - b));
        }
    }
}

// ---- phaser ------------------------------------------------------------

const STAGES: usize = 4;

/// Four stages a side, a quarter of a turn apart.
pub struct Phaser {
    state: [[f32; STAGES]; 2],
    back: [f32; 2],
    phase: f32,
    wet: Glide,
    coef: [f32; 2],
    count: u32,
    fs: f32,
}

impl Phaser {
    pub fn new(fs: f32) -> Self {
        Self { state: [[0.0; STAGES]; 2], back: [0.0; 2], phase: 0.0, wet: Glide::default(), coef: [0.0; 2], count: 0, fs }
    }

    pub fn clear(&mut self) {
        self.state = [[0.0; STAGES]; 2];
        self.back = [0.0; 2];
    }

    pub fn process(&mut self, left: &mut [f32], right: &mut [f32], depth: f32, rate: f32) {
        if depth <= 0.0005 && self.wet.0 == 0.0 {
            return;
        }
        let slow = 1.0 / (0.03 * self.fs);
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let wet = self.wet.to(depth, slow);
            if self.count.is_multiple_of(8) {
                self.phase += 8.0 * rate / self.fs;
                self.phase -= self.phase.floor();
                for (i, c) in self.coef.iter_mut().enumerate() {
                    // A round-topped sweep in octaves, 260 Hz to 2.3 kHz.
                    let s = 0.5 - 0.5 * (TAU * (self.phase + 0.25 * i as f32)).cos();
                    let hz = 260.0 * exp2(3.15 * s);
                    let g = (std::f32::consts::PI * hz / self.fs).tan();
                    *c = (g - 1.0) / (g + 1.0);
                }
            }
            self.count = self.count.wrapping_add(1);
            for (i, x) in [&mut *l, &mut *r].into_iter().enumerate() {
                let c = self.coef[i];
                let mut y = *x + 0.35 * wet * self.back[i];
                for s in &mut self.state[i] {
                    let o = c * y + *s;
                    *s = y - c * o;
                    y = o;
                }
                self.back[i] = y;
                // At full depth both halves are equal and the notches are deep.
                *x += 0.5 * wet * (y - *x);
            }
        }
    }
}

// ---- tremolo -----------------------------------------------------------

/// One side comes up as the other goes down.
pub struct Tremolo {
    phase: f32,
    depth: Glide,
    fs: f32,
}

impl Tremolo {
    pub fn new(fs: f32) -> Self {
        Self { phase: 0.0, depth: Glide::default(), fs }
    }

    pub fn process(&mut self, left: &mut [f32], right: &mut [f32], depth: f32, rate: f32) {
        if depth <= 0.0005 && self.depth.0 == 0.0 {
            return;
        }
        let (slow, k) = (1.0 / (0.03 * self.fs), rate / self.fs);
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let d = 0.5 * self.depth.to(depth, slow);
            self.phase += k;
            self.phase -= self.phase.floor();
            // A sine out of two parabolas: within half a per cent.
            let p = 4.0 * (self.phase - 0.5);
            let s = -p * (2.0 - p.abs());
            let s = s * (0.775 + 0.225 * s.abs());
            *l *= 1.0 - d + d * s;
            *r *= 1.0 - d - d * s;
        }
    }

    /// Where the sound is now, -1 left … 1 right.
    pub fn side(&self) -> f32 {
        -self.depth.0 * (TAU * self.phase).sin()
    }
}
