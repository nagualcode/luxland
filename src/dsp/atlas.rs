//! The atlas: sixteen tones, written down as strands.
//!
//! A tone is a row of zones (two to ten keys that share a recipe). A recipe
//! is up to eighteen strands: partials that sit on one pitch and fade
//! together. For each strand the atlas knows how loud it answers to every
//! strength of the hand, how it fades, how fast a damper stops it, when it
//! comes in, and by how many cents it is out of tune on each key, which is
//! where the life is. The knock of the hammer is a few dozen grains, each
//! tied to the strand whose answer to the hand it shares.
//!
//! `tools/pack.py` writes the file; the layout is described there too.
//! It is measurements, not recordings: there is no waveform in it.

use std::sync::OnceLock;

pub const TONES: usize = 16;
/// Strengths at which a strand's level is written down.
pub const LEVELS: usize = 12;
/// Strengths at which its fading is.
pub const SHAPES: usize = 4;
pub const NODES: usize = 12;
pub const MAX_STRANDS: usize = 18;
pub const MAX_PARTIALS: usize = 224;
pub const MAX_GRAINS: usize = 64;
/// Lowest level there is.
pub const FLOOR: f32 = -120.0;

static BYTES: &[u8] = include_bytes!("../../assets/atlas.bin");

#[derive(Clone, Copy, Default)]
pub struct Partial {
    /// On the key where the zone was heard, Hz.
    pub hz: f32,
    pub gain: f32,
    pub phase: f32,
    pub strand: u8,
}

#[derive(Clone, Copy, Default)]
pub struct Grain {
    pub hz: f32,
    pub at: f32,
    pub rise: f32,
    pub fall: f32,
    pub gain: f32,
    pub phase: f32,
    pub strand: u8,
}

pub struct Strand {
    /// Comes in this late, seconds.
    pub on: f32,
    /// How fast the damper stops it, dB per second.
    pub release: f32,
    /// dB at each strength.
    pub level: [f32; LEVELS],
    pub nodes: usize,
    pub time: [f32; NODES],
    /// dB below the level, at each strength and node.
    pub shape: [[f32; NODES]; SHAPES],
    /// Two strings too close in pitch to be told apart drift against each
    /// other: where the phase is at each strength and node, radians.
    pub drift: Option<[[f32; NODES]; SHAPES]>,
    /// Cents, per key of the zone.
    pub cents: Vec<f32>,
    /// Where it sits over the fundamental, octaves.
    pub height: f32,
    /// Share of the power of its loudest partial that the whole strand has.
    pub power: f32,
}

pub struct Zone {
    pub lo: u8,
    pub hi: u8,
    /// The key it was heard on.
    pub key: u8,
    /// The recipe begins this long after the key, seconds. On another key
    /// everything in it moves towards or away from this moment.
    pub start: f32,
    /// Nothing in it sounds above this, on any key and at any rate, Hz.
    pub roof: f32,
    pub strands: Vec<Strand>,
    pub partials: Vec<Partial>,
    pub grains: Vec<Grain>,
    /// How far the fundamental is stretched, cents, per key.
    pub stretch: Vec<f32>,
}

pub struct Tone {
    /// The rate this tone is at home at, kHz: 20 or 32.
    pub core: f32,
    pub zones: Vec<Zone>,
    of_key: [u8; 128],
}

impl Tone {
    pub fn zone(&self, key: u8) -> &Zone {
        &self.zones[self.of_key[usize::from(key.min(127))] as usize]
    }
}

pub struct Atlas {
    pub at: [f32; LEVELS],
    pub shape_at: [f32; SHAPES],
    pub tones: Vec<Tone>,
}

struct Reader(usize);

impl Reader {
    fn u8(&mut self) -> u8 {
        self.0 += 1;
        BYTES[self.0 - 1]
    }
    fn f(&mut self) -> f32 {
        f32::from(self.u8())
    }
    fn u16(&mut self) -> u16 {
        u16::from_le_bytes([self.u8(), self.u8()])
    }
    fn u24(&mut self) -> u32 {
        u32::from_le_bytes([self.u8(), self.u8(), self.u8(), 0])
    }
}

/// The pitch the instrument calls A: every tone in the atlas sits this many
/// cents above 440.
pub const HOUSE_PITCH: f32 = 7.97;

pub fn key_hz(key: f32) -> f32 {
    440.0 * ((key - 69.0) / 12.0).exp2()
}

fn read() -> Atlas {
    assert_eq!(&BYTES[..8], b"LUXLAND1");
    let mut r = Reader(8);
    let tones = usize::from(r.u8());
    assert_eq!(usize::from(r.u8()), LEVELS);
    let at = std::array::from_fn(|_| r.f());
    assert_eq!(usize::from(r.u8()), SHAPES);
    let shape_at = std::array::from_fn(|_| r.f());
    let tones = (0..tones).map(|_| tone(&mut r)).collect();
    assert_eq!(r.0, BYTES.len());
    Atlas { at, shape_at, tones }
}

fn tone(r: &mut Reader) -> Tone {
    let core = r.f();
    let zones: Vec<Zone> = (0..r.u8()).map(|_| zone(r, 499.0 * core)).collect();
    let mut of_key = [0u8; 128];
    for (k, z) in of_key.iter_mut().enumerate() {
        *z = zones.iter().position(|z| k <= usize::from(z.hi)).unwrap_or(zones.len() - 1) as u8;
    }
    Tone { core, zones, of_key }
}

fn zone(r: &mut Reader, roof: f32) -> Zone {
    let (lo, hi, key) = (r.u8(), r.u8(), r.u8());
    let (ns, np, ng) = (r.u8(), usize::from(r.u8()), usize::from(r.u8()));
    let start = 0.000_01 * r.f();
    let mut counts = Vec::new();
    let mut strands: Vec<Strand> = (0..ns)
        .map(|_| {
            counts.push(usize::from(r.u8()));
            let on = 0.002 * ((r.f() / 40.0).exp2() - 1.0);
            let release = 2.0 * (r.f() / 26.7).exp2();
            let nodes = r.u8();
            let loose = nodes & 128 != 0;
            let nodes = usize::from(nodes & 127);
            let level = std::array::from_fn(|_| match r.u8() {
                255 => FLOOR,
                c => 14.0 - 0.45 * f32::from(c),
            });
            let mut time = [0.0; NODES];
            for t in &mut time[..nodes] {
                *t = 0.004 * ((r.f() / 21.0).exp2() - 1.0);
            }
            let mut shape = [[0.0; NODES]; SHAPES];
            for s in &mut shape {
                for d in &mut s[..nodes] {
                    *d = -0.45 * r.f();
                }
            }
            let drift = loose.then(|| {
                let mut d = [[0.0; NODES]; SHAPES];
                for x in d.iter_mut().flat_map(|d| &mut d[..nodes]) {
                    *x = 0.005 * f32::from(r.u16() as i16);
                }
                d
            });
            let cents = (lo..=hi).map(|_| 0.01 * f32::from(r.u16() as i16)).collect();
            Strand { on, release, level, nodes, time, shape, drift, cents, height: 0.0, power: 1.0 }
        })
        .collect();
    let f0 = key_hz(f32::from(key));
    let mut partials = Vec::with_capacity(np);
    for (s, n) in counts.iter().enumerate() {
        let (mut sum, mut high) = (0.0, 0.0);
        for _ in 0..*n {
            let hz = r.u24() as f32 * (20_000.0 / 16_777_216.0);
            let gain = super::amp(-0.3 * r.f());
            let phase = r.f() * std::f32::consts::TAU / 256.0;
            sum += gain * gain;
            high += gain * gain * (hz / f0).log2();
            partials.push(Partial { hz, gain, phase, strand: s as u8 });
        }
        strands[s].height = high / sum.max(1e-9);
        strands[s].power = sum;
    }
    assert_eq!(partials.len(), np);
    let grains = (0..ng)
        .map(|_| Grain {
            hz: 0.25 * f32::from(r.u16()),
            at: 0.000_35 * r.f(),
            rise: 0.0001 * (r.f() / 24.0).exp2(),
            fall: 0.0001 * (r.f() / 24.0).exp2(),
            gain: super::amp(30.0 - 0.4 * r.f()),
            phase: r.f() * std::f32::consts::TAU / 256.0,
            strand: r.u8(),
        })
        .collect();
    // The fundamental: the loudest partial near the key's own pitch.
    let lead = partials.iter().filter(|p| (p.hz / f0 - 1.0).abs() < 0.04).max_by(|a, b| {
        let l = |p: &Partial| p.gain * super::amp(strands[usize::from(p.strand)].level[LEVELS - 3]);
        l(a).total_cmp(&l(b))
    });
    let stretch = (0..=usize::from(hi - lo)).map(|i| lead.map_or(0.0, |p| 1200.0 * (p.hz / f0).log2() - HOUSE_PITCH + strands[usize::from(p.strand)].cents[i])).collect();
    Zone { lo, hi, key, start, roof, strands, partials, grains, stretch }
}

/// Read once, off the audio thread (the plug-in asks for it as it is set up).
pub fn atlas() -> &'static Atlas {
    static A: OnceLock<Atlas> = OnceLock::new();
    A.get_or_init(read)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_of_every_tone_has_a_recipe() {
        let a = atlas();
        assert_eq!(a.tones.len(), TONES);
        for (i, t) in a.tones.iter().enumerate() {
            assert!(t.core == 20.0 || t.core == 32.0);
            assert_eq!((t.zones[0].lo, t.zones[t.zones.len() - 1].hi), (21, 108), "tone {i}");
            for w in t.zones.windows(2) {
                assert_eq!(w[0].hi + 1, w[1].lo, "tone {i}");
            }
            for z in &t.zones {
                let at = format!("tone {i}, keys {}-{}", z.lo, z.hi);
                assert!((z.lo..=z.hi).contains(&z.key), "{at}");
                assert!(!z.strands.is_empty() && z.strands.len() <= MAX_STRANDS && z.partials.len() <= MAX_PARTIALS && z.grains.len() <= MAX_GRAINS, "{at}");
                assert!(z.partials.windows(2).all(|p| p[0].strand <= p[1].strand), "{at}");
                assert!(z.partials.iter().all(|p| p.hz > 8.0 && p.hz < 500.0 * t.core), "{at}");
                assert!(z.grains.iter().all(|g| usize::from(g.strand) < z.strands.len()), "{at}");
                for s in &z.strands {
                    assert!(s.nodes >= 1 && s.time[0] == 0.0 && s.time[..s.nodes].windows(2).all(|t| t[0] < t[1]), "{at}");
                    assert!(s.cents.iter().all(|c| c.abs() < 15.0), "{at}");
                }
                assert!(z.stretch.iter().all(|c| c.abs() < 60.0), "{at}: {:?}", z.stretch);
            }
        }
    }
}
