//! The room: a plate of light metal in the next building.
//!
//! The sound waits a moment, is scattered by four short mirrors on either
//! side, and goes round sixteen corridors that all lead into each other.
//! Every corridor loses a little treble at each turn and a little bass, and
//! every other one is never quite the same length twice. Together they are a
//! second long: with less, a tail begins to whistle.

use super::motion::Glide;
use std::f32::consts::TAU;

const LINES: usize = 16;
/// Corridors, milliseconds. No two share a divisor worth mentioning.
const LENGTH: [f32; LINES] = [31.27, 62.03, 37.19, 73.73, 44.11, 87.53, 52.37, 103.63, 34.03, 67.61, 40.61, 80.21, 48.07, 95.21, 57.13, 112.91];
/// How fast the restless ones sway, Hz.
const RESTLESS: [f32; LINES / 2] = [0.53, 0.71, 0.37, 0.89, 0.47, 0.61, 0.79, 0.31];
/// Which way round a corridor opens into the left side, and into the right:
/// two patterns that have nothing in common.
const LEFT: [f32; LINES] = [1.0, 1.0, -1.0, -1.0, 1.0, 1.0, -1.0, -1.0, 1.0, 1.0, -1.0, -1.0, 1.0, 1.0, -1.0, -1.0];
const RIGHT: [f32; LINES] = [1.0, -1.0, -1.0, 1.0, 1.0, -1.0, -1.0, 1.0, -1.0, 1.0, 1.0, -1.0, -1.0, 1.0, 1.0, -1.0];
const MIRRORS: [[f32; 4]; 2] = [[4.77, 3.59, 12.73, 9.31], [5.03, 3.41, 12.11, 9.89]];
const WAIT_MS: f32 = 17.0;
/// How far the restless corridors move, milliseconds.
const SWAY: f32 = 0.32;

struct Line {
    x: Vec<f32>,
    at: usize,
    len: usize,
}

impl Line {
    fn new(samples: f32, spare: usize) -> Self {
        let len = (samples as usize).max(2);
        Self { x: vec![0.0; (len + spare + 4).next_power_of_two()], at: 0, len }
    }
    #[inline]
    fn push(&mut self, v: f32) {
        self.at = (self.at + 1) & (self.x.len() - 1);
        self.x[self.at] = v;
    }
    #[inline]
    fn back(&self, k: usize) -> f32 {
        self.x[(self.at + self.x.len() - k) & (self.x.len() - 1)]
    }
    #[inline]
    fn between(&self, d: f32) -> f32 {
        let i = d as usize;
        let f = d - i as f32;
        let (a, b) = (self.back(i), self.back(i + 1));
        a + (b - a) * f
    }
}

pub struct Space {
    wait: Line,
    mirrors: [[Line; 4]; 2],
    lines: [Line; LINES],
    treble: [f32; LINES],
    bass: [f32; LINES],
    keep: [f32; LINES],
    phase: [f32; LINES / 2],
    low: [f32; 2],
    high: [f32; 2],
    decay: f32,
    wet: Glide,
    fs: f32,
}

impl Space {
    pub fn new(fs: f32) -> Self {
        let ms = 0.001 * fs;
        let mirrors = MIRRORS.map(|side| side.map(|m| Line::new(m * ms, 0)));
        let lines = LENGTH.map(|l| Line::new(l * ms, (2.0 * SWAY * ms) as usize + 2));
        let mut s = Self {
            wait: Line::new(WAIT_MS * ms, 0),
            mirrors,
            lines,
            treble: [0.0; LINES],
            bass: [0.0; LINES],
            keep: [0.0; LINES],
            phase: std::array::from_fn(|i| (0.31 * i as f32).fract()),
            low: [0.0; 2],
            high: [0.0; 2],
            decay: 0.0,
            wet: Glide::default(),
            fs,
        };
        s.set(2.2);
        s
    }

    fn set(&mut self, seconds: f32) {
        if (seconds - self.decay).abs() > 1e-4 {
            self.decay = seconds;
            for (k, l) in self.keep.iter_mut().zip(LENGTH) {
                // The filters on the way take 3 dB a second by themselves.
                *k = 10f32.powf(-(60.0 / seconds - 3.0) * 0.001 * l / 20.0);
            }
        }
    }

    pub fn clear(&mut self) {
        self.wait.x.fill(0.0);
        self.mirrors.iter_mut().flatten().chain(&mut self.lines).for_each(|l| l.x.fill(0.0));
        (self.treble, self.bass, self.low, self.high) = ([0.0; LINES], [0.0; LINES], [0.0; 2], [0.0; 2]);
    }

    /// `amount` 0 … 1, `seconds` to fall by 60 dB in the middle of the range.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32], amount: f32, seconds: f32) {
        if amount <= 0.0005 && self.wet.0 == 0.0 {
            return;
        }
        self.set(seconds);
        let slow = 1.0 / (0.03 * self.fs);
        // One-pole corners: treble inside the corridors, bass inside them, and
        // what is sent back into the hall.
        let pole = |hz: f32| 1.0 - (-TAU * hz / self.fs).exp();
        let (dull, thin) = (pole(5200.0), pole(130.0));
        let (hp, lp) = (pole(160.0), pole(8200.0));
        let sway = SWAY * 0.001 * self.fs;
        let turn = RESTLESS.map(|hz| hz / self.fs);
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let wet = self.wet.to(amount, slow);
            self.wait.push(0.5 * (*l + *r) + 1e-20);
            let early = self.wait.back(self.wait.len);
            let mut side = [early; 2];
            for (s, row) in side.iter_mut().zip(&mut self.mirrors) {
                for (i, m) in row.iter_mut().enumerate() {
                    let g = if i < 2 { 0.72 } else { 0.6 };
                    let d = m.back(m.len - 1);
                    let v = *s - g * d;
                    m.push(v);
                    *s = d + g * v;
                }
            }
            let mut y = [0.0f32; LINES];
            for i in 0..LINES {
                y[i] = if i % 2 == 0 {
                    let p = &mut self.phase[i / 2];
                    *p += turn[i / 2];
                    *p -= p.floor();
                    let u = 4.0 * (*p - 0.5);
                    let s = u * (2.0 - u.abs());
                    self.lines[i].between(self.lines[i].len as f32 + sway * s - 1.0 + sway)
                } else {
                    self.lines[i].back(self.lines[i].len - 1)
                };
                self.treble[i] += dull * (y[i] - self.treble[i]);
                self.bass[i] += thin * (self.treble[i] - self.bass[i]);
                y[i] = (self.treble[i] - 0.35 * self.bass[i]) * self.keep[i];
            }
            // Everything leads into everything: a Householder turn.
            let all = 2.0 / LINES as f32 * y.iter().sum::<f32>();
            for i in 0..LINES {
                let s = side[i % 2];
                self.lines[i].push(y[i] - all + if i & 2 == 0 { s } else { -s });
            }
            // The mirrors answer first, before anything has been round.
            let mut out = side.map(|s| 1.1 * s);
            for i in 0..LINES {
                out[0] += LEFT[i] * y[i];
                out[1] += RIGHT[i] * y[i];
            }
            for (k, (o, x)) in out.into_iter().zip([&mut *l, &mut *r]).enumerate() {
                self.low[k] += hp * (o - self.low[k]);
                self.high[k] += lp * (o - self.low[k] - self.high[k]);
                *x += 0.28 * wet * wet * self.high[k];
            }
        }
    }
}
