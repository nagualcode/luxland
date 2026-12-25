//! Offline ears.
//!
//! `luxland-render play <out.wav> <preset|default> [phrase] [rate]`: a phrase
//! as the plug-in plays it. Phrases: evening, chords, scale, groove, low, one.
//! `luxland-render events <out.wav> <tone> <list> <seconds> <rate> [A] [dry]`: a
//! list of notes, one a line: start length key velocity (0 to 1).
//! `luxland-render notes <jobs> <out.f32>`: single notes with nothing after
//! them, one after another. A job is a line: tone key velocity hold total rate.
//! `luxland-render room <out.wav> [decay]`: the room alone, after one clap.
//! `luxland-render speed`: how many times faster than time it runs.

use luxland::dsp::atlas::atlas;
use luxland::dsp::engine::{Controls, Engine};
use luxland::dsp::space::Space;
use luxland::dsp::voice::{Shade, Voice};
use luxland::params::{KEYS, LuxlandParams, set_named};
use luxland::presets;
use std::io::Write;

/// When, how long, which key, how hard.
type Note = (f32, f32, u8, f32);

/// The phrase, where the pedal changes, and how long it takes.
fn phrase(name: &str) -> (Vec<Note>, Vec<f32>, f32) {
    let mut n: Vec<Note> = Vec::new();
    match name {
        // Four slow bars that go nowhere in particular.
        "evening" => {
            let bars: [(&[u8], [u8; 4]); 4] =
                [(&[36, 48, 55], [64, 67, 71, 74]), (&[45, 52, 55], [72, 71, 67, 64]), (&[41, 48, 57], [65, 69, 72, 76]), (&[43, 50, 53], [74, 71, 69, 67])];
            for (b, (left, right)) in bars.iter().enumerate() {
                let t = 2.4 * b as f32;
                n.extend(left.iter().enumerate().map(|(i, k)| (t + 0.03 * i as f32, 2.2, *k, 0.46)));
                n.extend(right.iter().enumerate().map(|(i, k)| (t + 0.6 * i as f32, 0.7, *k, 0.58 + 0.07 * (i % 2) as f32)));
                n.push((t + 1.5, 0.5, right[1] - 5, 0.4));
            }
            (n, vec![0.0, 2.4, 4.8, 7.2], 12.5)
        }
        "groove" => {
            for i in 0..16 {
                let t = 0.234 * i as f32;
                for k in [57u8, 60, 64, 67] {
                    if i % 8 != 2 && i % 8 != 5 {
                        n.push((t, 0.11, k + if (i / 8) % 2 == 1 { 3 } else { 0 }, if i % 4 == 0 { 0.85 } else { 0.65 }));
                    }
                }
                if i % 4 == 0 {
                    n.push((t, 0.2, 45 + if i / 8 == 1 { 3 } else { 0 }, 0.8));
                }
            }
            (n, vec![], 5.0)
        }
        "scale" => {
            for (i, k) in (24..=108u8).step_by(4).enumerate() {
                n.push((0.25 * i as f32, 0.24, k, 0.65));
            }
            (n, vec![], 7.0)
        }
        "low" => {
            for (i, k) in [28u8, 35, 40, 47].iter().enumerate() {
                n.push((0.9 * i as f32, 0.85, *k, 0.8));
            }
            (n, vec![], 5.0)
        }
        "one" => (vec![(0.0, 4.0, 60, 0.7)], vec![], 5.0),
        _ => {
            for (i, v) in [0.35, 0.6, 0.85].iter().enumerate() {
                n.extend([48u8, 60, 64, 67, 71].iter().map(|k| (2.0 * i as f32, 1.7, *k, *v)));
            }
            (n, vec![], 7.0)
        }
    }
}

fn play(out: &str, preset: &str, name: &str, fs: f64) {
    let mut c = LuxlandParams::new().controls();
    if preset != "default" {
        let p = presets::library().iter().find(|p| p.name.eq_ignore_ascii_case(preset)).unwrap_or_else(|| panic!("no preset called {preset}"));
        for ((key, _), v) in KEYS.iter().zip(&p.values) {
            set_named(&mut c, key, *v);
        }
    }
    let (notes, pedal, seconds) = phrase(name);
    perform(out, &c, notes, &pedal, seconds, fs);
}

fn perform(out: &str, c: &Controls, notes: Vec<Note>, pedal: &[f32], seconds: f32, fs: f64) {
    // (when, order at the same moment, what)
    let mut events: Vec<(usize, u8, u8, f32)> = Vec::new();
    let at = |t: f32| (f64::from(t) * fs) as usize;
    for (t, long, key, v) in notes {
        events.push((at(t), 2, key, v));
        events.push((at(t + long), 0, key, 0.0));
    }
    for (i, t) in pedal.iter().enumerate() {
        if i > 0 {
            events.push((at(*t), 1, 0, 0.0));
        }
        events.push((at(*t + 0.06), 1, 0, 1.0));
    }
    if !pedal.is_empty() {
        events.push((at(seconds - 2.5), 1, 0, 0.0));
    }
    events.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
    let n = at(seconds);
    let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
    let mut e = Engine::new(fs);
    let mut done = 0;
    for (t, what, key, v) in events.into_iter().chain([(n, 9, 0, 0.0)]) {
        let t = t.min(n);
        e.process(c, &mut l[done..t], &mut r[done..t]);
        done = t;
        match what {
            0 => e.note_off(key, 0),
            1 => e.pedal(v > 0.5),
            2 => e.note_on(key, v, 0, c),
            _ => {}
        }
    }
    save(out, &l, &r, fs);
}

/// 32-bit float, two channels.
fn save(out: &str, l: &[f32], r: &[f32], fs: f64) {
    let n = l.len();
    let mut w = Vec::with_capacity(44 + 8 * n);
    let data = 8 * n as u32;
    w.extend(b"RIFF");
    w.extend((36 + data).to_le_bytes());
    w.extend(b"WAVEfmt ");
    w.extend(16u32.to_le_bytes());
    w.extend(3u16.to_le_bytes());
    w.extend(2u16.to_le_bytes());
    w.extend((fs as u32).to_le_bytes());
    w.extend((fs as u32 * 8).to_le_bytes());
    w.extend(8u16.to_le_bytes());
    w.extend(32u16.to_le_bytes());
    w.extend(b"data");
    w.extend(data.to_le_bytes());
    for (l, r) in l.iter().zip(r) {
        w.extend(l.to_le_bytes());
        w.extend(r.to_le_bytes());
    }
    std::fs::write(out, w).expect("out");
}

/// A list of notes (start, length, key, velocity) on one tone, everything
/// else as the plug-in opens.
fn events(out: &str, tone: usize, list: &str, seconds: f32, fs: f64, a4: f32, dry: bool) {
    let mut c = LuxlandParams::new().controls();
    (c.tone, c.a4) = (tone, a4);
    if dry {
        (c.chorus, c.phaser, c.tremolo, c.lamp, c.space) = (0.0, 0.0, 0.0, 0.0, 0.0);
    }
    let notes = std::fs::read_to_string(list).expect("list");
    let notes = notes.lines().map(|l| {
        let w: Vec<f32> = l.split_whitespace().map(|x| x.parse().expect("number")).collect();
        (w[0], w[1], w[2] as u8, w[3])
    });
    perform(out, &c, notes.collect(), &[], seconds, fs);
}

/// What the room says when somebody claps once.
fn room(out: &str, decay: f32) {
    let fs = 48_000.0;
    let mut s = Space::new(fs);
    let (mut l, mut r) = (vec![0.0f32; 480_000], vec![0.0f32; 480_000]);
    // Open the door first.
    s.process(&mut l[..24_000], &mut r[..24_000], 1.0, decay);
    (l[24_000], r[24_000]) = (1.0, 1.0);
    s.process(&mut l[24_000..], &mut r[24_000..], 1.0, decay);
    l[24_000] -= 1.0;
    r[24_000] -= 1.0;
    save(out, &l[24_000..], &r[24_000..], f64::from(fs));
}

fn note(tone: usize, key: u8, vel: f32, hold: f32, total: f32, fs: f32, out: &mut Vec<f32>) {
    let a = atlas();
    let mut v = Voice::new(fs);
    v.strike(a, a.tones[tone].zone(key), key, vel, 0.0, 1.0, 1.0, 1.0, Shade::default());
    let (n, h) = ((total * fs) as usize, (hold * fs) as usize);
    let mut x = vec![0.0f32; n];
    v.render(&mut x[..h.min(n)]);
    if h < n {
        v.release();
        v.render(&mut x[h..]);
    }
    out.extend(x);
}

fn speed() {
    let _ftz = luxland::denormals::NoDenormals::new();
    let fs = 48_000.0;
    let mut c = LuxlandParams::new().controls();
    for (name, tone, second, keys) in [
        ("Grand, five notes", 0, None, vec![48u8, 55, 60, 64, 67]),
        ("Grand, twenty with the pedal down", 0, None, (36..76).step_by(2).collect()),
        ("Harpsichord, ten low ones", 3, None, (36..56).step_by(2).collect()),
        ("Velvet, five notes", 8, None, vec![48, 55, 60, 64, 67]),
        ("Grand and Crystal, ten notes", 0, Some(11), (40..80).step_by(4).collect()),
        ("nobody playing", 0, None, vec![]),
    ] {
        (c.tone, c.second, c.space, c.tremolo, c.phaser) = (tone, second, 0.4, 0.3, 0.3);
        let mut e = Engine::new(fs);
        let n = (4.0 * fs) as usize;
        let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
        let t = std::time::Instant::now();
        for k in &keys {
            e.note_on(*k, 0.8, 0, &c);
        }
        for (l, r) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
            e.process(&c, l, r);
        }
        let s = t.elapsed().as_secs_f64();
        println!("{name}: {:.0} x real time, {:.2} % of a core", 4.0 / s, 25.0 * s);
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    match a.get(1).map(String::as_str) {
        Some("notes") => {
            let mut out = Vec::new();
            for line in std::fs::read_to_string(&a[2]).expect("jobs").lines() {
                let w: Vec<f32> = line.split_whitespace().map(|x| x.parse().expect("number")).collect();
                note(w[0] as usize, w[1] as u8, w[2], w[3], w[4], w[5], &mut out);
            }
            let bytes: Vec<u8> = out.iter().flat_map(|x| x.to_le_bytes()).collect();
            std::fs::File::create(&a[3]).and_then(|mut f| f.write_all(&bytes)).expect("out");
        }
        Some("play") if a.len() > 3 => play(&a[2], &a[3], a.get(4).map_or("chords", String::as_str), a.get(5).and_then(|r| r.parse().ok()).unwrap_or(48_000.0)),
        Some("presets") => presets::library().iter().for_each(|p| println!("{}", p.name)),
        Some("events") if a.len() > 6 => {
            let a4 = a.get(7).map_or(440.0, |x| x.parse().expect("A"));
            events(&a[2], a[3].parse().expect("tone"), &a[4], a[5].parse().expect("seconds"), a[6].parse().expect("rate"), a4, a.get(8).is_some_and(|x| x == "dry"));
        }
        Some("room") if a.len() > 2 => room(&a[2], a.get(3).and_then(|d| d.parse().ok()).unwrap_or(2.4)),
        Some("speed") => speed(),
        _ => eprintln!(
            "luxland-render play <out.wav> <preset|default> [phrase] [rate] | events <out.wav> <tone> <list> <seconds> <rate> [A] [dry] | presets | notes <jobs> <out.f32> | room <out.wav> [decay] | speed"
        ),
    }
}
