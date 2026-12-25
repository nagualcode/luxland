//! The reception desk.
//!
//! One clerk sees to every key, one after another, and for as long as that
//! takes the next in line waits. It is a matter of tenths of a millisecond,
//! and it decides how the octaves of a chord add up: with all the hammers in
//! the same instant they would come out up to ten decibels louder, or be gone.
//!
//! There are sixteen chairs, ten when a resident with a lot of treble is in.
//! Once they are taken somebody has to be shown out before the next can sit
//! down, which takes longer. And a guest who has stayed for more than a moment
//! never quite gives the chair back. (Luxland itself sounds as many notes as
//! the engine allows: the chairs only tell the time.)

use super::atlas::TONES;

const CHAIRS: usize = 16;
const FEWER: usize = 10;
/// Seconds a key keeps the clerk busy on its way down and on its way up.
const STRIKE: f64 = 0.0004;
const RELEASE: f64 = 0.000_115;
/// With every chair taken: how long before anything happens, and then per key.
const LEAD: f64 = 0.000_35;
const SHOWN_OUT: [f64; TONES] =
    [0.000_75, 0.000_75, 0.000_95, 0.000_71, 0.000_75, 0.000_95, 0.001, 0.000_96, 0.001, 0.001_05, 0.000_95, 0.000_94, 0.000_77, 0.001, 0.000_95, 0.001];
/// Held for longer than this, a note keeps its chair for good: measured with a
/// firm hand in the middle of the keyboard. It changes with the key and the
/// hand, from 0.3 s to never, and that is as far as this goes.
const STAYED: [f64; TONES] = [0.9, 0.3, 0.85, 2.5, 0.8, 0.5, 0.65, 0.3, 0.4, 0.7, 0.4, 0.85, 0.4, 0.85, 1.1, 0.5];
/// Otherwise it is free again so long after the key has come up.
const GONE: f64 = 0.5;

#[derive(Clone, Copy)]
struct Chair {
    who: u64,
    /// The moment from which on this one will not leave any more.
    settled: f64,
    free: f64,
}

const EMPTY: Chair = Chair { who: 0, settled: 0.0, free: f64::NEG_INFINITY };

pub struct Desk {
    chairs: [Chair; CHAIRS],
    /// The time, and when the clerk is free again. All in samples, so that
    /// it does not matter in what portions the time goes by.
    now: f64,
    next: f64,
    fs: f64,
}

impl Desk {
    pub fn new(fs: f64) -> Self {
        Self { chairs: [EMPTY; CHAIRS], now: 0.0, next: 0.0, fs }
    }

    pub fn clear(&mut self) {
        self.chairs = [EMPTY; CHAIRS];
        self.next = 0.0;
    }

    pub fn pass(&mut self, samples: usize) {
        self.now += samples as f64;
    }

    /// A key goes down. Returns how long it waits, samples. `core`: the rate
    /// the tone was made for, kHz.
    pub fn strike(&mut self, who: u64, tone: usize, core: f32) -> u32 {
        let from = self.now.max(self.next);
        let chairs = if core > 30.0 { FEWER } else { CHAIRS };
        let vacant = self.chairs[..chairs].iter().position(|c| c.free <= self.now);
        let (lead, long) = if vacant.is_some() { (0.0, STRIKE) } else { (LEAD, SHOWN_OUT[tone]) };
        let i = vacant.unwrap_or_else(|| (0..chairs).min_by_key(|i| self.chairs[*i].who).unwrap_or(0));
        self.chairs[i] = Chair { who, settled: self.now + STAYED[tone] * self.fs, free: f64::INFINITY };
        self.next = from + long * self.fs;
        (from + lead * self.fs - self.now).round() as u32
    }

    /// A damper comes down.
    pub fn release(&mut self, who: u64) {
        self.next = self.now.max(self.next) + RELEASE * self.fs;
        if let Some(c) = self.chairs.iter_mut().find(|c| c.who == who && c.free == f64::INFINITY)
            && self.now < c.settled
        {
            c.free = self.now + GONE * self.fs;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_after_another() {
        let mut d = Desk::new(10_000.0);
        assert_eq!([d.strike(1, 0, 20.0), d.strike(2, 0, 20.0), d.strike(3, 0, 20.0)], [0, 4, 8]);
        d.pass(100);
        d.release(1);
        d.release(2);
        assert_eq!(d.strike(4, 0, 20.0), 2);
        // The house is full: everybody takes longer.
        d.pass(100);
        for i in 5..17 {
            d.strike(i, 0, 20.0);
            d.pass(100);
        }
        assert_eq!([d.strike(17, 0, 20.0), d.strike(18, 0, 20.0), d.strike(19, 0, 20.0)], [4, 11, 19]);
        // They leave early, and the chairs are free after a while.
        d.pass(100);
        (1..20).for_each(|i| d.release(i));
        d.pass(10_000);
        assert_eq!([d.strike(20, 0, 20.0), d.strike(21, 0, 20.0)], [0, 4]);
    }
}
