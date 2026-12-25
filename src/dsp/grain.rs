//! The knock: what a hammer does before a string sings.
//!
//! A few dozen grains, each a sine that rises quickly and dies. A grain is
//! the difference of two arrows that turn alike and shrink at different
//! speeds, so once it has begun it costs next to nothing.

use super::atlas::{Grain, MAX_GRAINS};
use super::voice::{LANES, STEP};
use std::f32::consts::TAU;

const SLOTS: usize = 2 * MAX_GRAINS;
/// Power of an arrow nobody hears any more.
const GONE: f32 = 1e-13;

/// Where an arrow points, and what one sample does to it.
#[derive(Clone, Copy, Default)]
struct Arrow {
    re: f32,
    im: f32,
    wr: f32,
    wi: f32,
}

#[derive(Clone, Copy, Default)]
struct Waiting {
    /// First sample.
    at: u32,
    slow: Arrow,
    fast: Arrow,
}

#[repr(C, align(32))]
struct Bank {
    re: [f32; SLOTS],
    im: [f32; SLOTS],
    wr: [f32; SLOTS],
    wi: [f32; SLOTS],
    n: usize,
}

impl Bank {
    fn push(&mut self, a: Arrow) {
        if self.n < SLOTS {
            let i = self.n;
            (self.re[i], self.im[i], self.wr[i], self.wi[i]) = (a.re, a.im, a.wr, a.wi);
            self.n += 1;
        }
    }

    fn sweep(&mut self) {
        let mut to = 0;
        for i in 0..self.n {
            if self.re[i] * self.re[i] + self.im[i] * self.im[i] > GONE {
                (self.re[to], self.im[to], self.wr[to], self.wi[to]) = (self.re[i], self.im[i], self.wr[i], self.wi[i]);
                to += 1;
            }
        }
        self.n = to;
    }
}

pub struct Knock {
    bank: Box<Bank>,
    queue: [Waiting; MAX_GRAINS],
    len: usize,
    next: usize,
    now: u32,
    steps: u32,
}

impl Knock {
    pub fn new() -> Self {
        let bank = Bank { re: [0.0; SLOTS], im: [0.0; SLOTS], wr: [0.0; SLOTS], wi: [0.0; SLOTS], n: 0 };
        Self { bank: Box::new(bank), queue: [Waiting::default(); MAX_GRAINS], len: 0, next: 0, now: 0, steps: 0 }
    }

    pub fn stop(&mut self) {
        (self.bank.n, self.len, self.next) = (0, 0, 0);
    }

    /// `hand`: amplitude of every strand. `shift`: pitch against the key the
    /// recipe was heard on. `pace`: time against it, from `start` on. Nothing
    /// goes above `roof`, Hz.
    pub fn strike(&mut self, grains: &[Grain], hand: &[f32], shift: f32, pace: f32, start: f32, roof: f32, fs: f32) {
        self.stop();
        (self.now, self.steps) = (0, 0);
        for g in grains.iter().take(MAX_GRAINS) {
            let gain = g.gain * hand[usize::from(g.strand) % hand.len()];
            let hz = g.hz * shift;
            if gain < 3e-6 || hz > roof {
                continue;
            }
            let (rise, fall) = (g.rise * pace, g.fall * pace);
            let (a, b) = (1.0 / fall, 1.0 / fall + 1.0 / rise);
            // Its highest point, which is where the gain was measured.
            let tp = (b / a).ln() / (b - a);
            let gain = gain / ((-a * tp).exp() - (-b * tp).exp());
            // The first sample falls a little into the grain.
            let when = (start + (g.at - start) * pace).max(0.0);
            let at = (when * fs).ceil();
            let late = at / fs - when;
            let (sp, cp) = (g.phase + TAU * hz * late).sin_cos();
            let (s, c) = (TAU * hz / fs).sin_cos();
            let arrow = |k: f32, d: f32| {
                let (k, r) = (k * (-d * late).exp(), (-d / fs).exp());
                Arrow { re: k * cp, im: k * sp, wr: r * c, wi: r * s }
            };
            self.queue[self.len] = Waiting { at: at as u32, slow: arrow(gain, a), fast: arrow(-gain, b) };
            self.len += 1;
        }
        self.queue[..self.len].sort_unstable_by_key(|w| w.at);
    }

    /// Adds the grains to `out` (at most [`STEP`] samples). False when done.
    pub fn render(&mut self, out: &mut [f32], room: f32) -> bool {
        if self.bank.n > 0 {
            run(&mut self.bank, out, room);
        }
        let end = self.now + out.len() as u32;
        while self.next < self.len && self.queue[self.next].at < end {
            let w = self.queue[self.next];
            self.next += 1;
            let first = w.at.saturating_sub(self.now) as usize;
            for mut a in [w.slow, w.fast] {
                for o in &mut out[first..] {
                    *o += a.re * room;
                    (a.re, a.im) = (a.re * a.wr - a.im * a.wi, a.re * a.wi + a.im * a.wr);
                }
                self.bank.push(a);
            }
        }
        self.now = end;
        self.steps += 1;
        if self.steps.is_multiple_of(8) {
            self.bank.sweep();
        }
        self.bank.n > 0 || self.next < self.len
    }
}

impl Default for Knock {
    fn default() -> Self {
        Self::new()
    }
}

#[inline(never)]
fn run(b: &mut Bank, out: &mut [f32], room: f32) {
    let n = out.len().min(STEP);
    for i in b.n..b.n.next_multiple_of(LANES).min(SLOTS) {
        (b.re[i], b.im[i], b.wr[i], b.wi[i]) = (0.0, 0.0, 0.0, 0.0);
    }
    let mut sum = [[0.0f32; LANES]; STEP];
    for g in 0..b.n.div_ceil(LANES) {
        let r = g * LANES..(g + 1) * LANES;
        let load = |a: &[f32; SLOTS]| -> [f32; LANES] { a[r.clone()].try_into().expect("lanes") };
        let (mut re, mut im, wr, wi) = (load(&b.re), load(&b.im), load(&b.wr), load(&b.wi));
        for s in &mut sum[..n] {
            for i in 0..LANES {
                s[i] += re[i];
                let x = re[i] * wr[i] - im[i] * wi[i];
                im[i] = re[i] * wi[i] + im[i] * wr[i];
                re[i] = x;
            }
        }
        b.re[r.clone()].copy_from_slice(&re);
        b.im[r.clone()].copy_from_slice(&im);
    }
    for (o, s) in out.iter_mut().zip(&sum) {
        *o += room * ((s[0] + s[1] + s[2] + s[3]) + (s[4] + s[5] + s[6] + s[7]));
    }
}
