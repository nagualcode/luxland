//! The sound. One file per stage:
//!
//! - [`atlas`]: what the ear wrote down about the sixteen residents;
//! - [`voice`]: one key: strands of partials, each with its own fading;
//! - [`grain`]: the knock at the start of it;
//! - [`desk`]: whose turn it is, to a tenth of a millisecond;
//! - [`motion`]: chorus, phaser, tremolo;
//! - [`space`]: the room;
//! - [`engine`]: who plays, and in what order it all happens.

pub mod atlas;
pub mod desk;
pub mod engine;
pub mod grain;
pub mod motion;
pub mod space;
pub mod voice;

/// 2^x, good to a part in a million.
#[inline]
pub fn exp2(x: f32) -> f32 {
    let x = x.clamp(-126.0, 126.0);
    let i = x.floor();
    let f = x - i;
    // Fifth order, exact at both ends of [0, 1], so there is no step where
    // one octave meets the next.
    let p = 1.0 + f * (0.693_151_7 + f * (0.240_159_27 + f * (0.055_818_676 + f * (0.008_990_996 + f * 0.001_879_318))));
    f32::from_bits(((i as i32 + 127) << 23) as u32) * p
}

/// Decibels to amplitude.
#[inline]
pub fn amp(db: f32) -> f32 {
    exp2(db * 0.166_096_4)
}

#[inline]
pub fn db(a: f32) -> f32 {
    20.0 * a.max(1e-12).log10()
}

#[inline]
pub fn lerp(a: f32, b: f32, u: f32) -> f32 {
    a + (b - a) * u
}

#[cfg(test)]
mod tests {
    #[test]
    fn exp2_is_close() {
        let mut worst = 0.0f64;
        for i in -20_000..20_000 {
            let x = i as f32 * 0.001;
            let e = (f64::from(super::exp2(x)) / f64::from(x).exp2() - 1.0).abs();
            worst = worst.max(e);
        }
        assert!(worst < 1e-6, "{worst:e}");
    }
}
