use super::*;
use crate::dsp::atlas::{TONES, atlas};
use crate::dsp::engine::LINES;
use crate::params::KEYS;
use crate::params::LuxlandParamsParamId as P;
use std::time::Duration;
use truce_test::{InputSource, assert_no_audio_alloc, assertions, driver};

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|s| s * s).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

fn db(x: f32) -> f32 {
    20.0 * x.max(1e-9).log10()
}

/// Straight out of the converter: no chorus, no lamp, no room.
fn plain(tone: usize) -> Controls {
    let mut c = LuxlandParams::new().controls();
    (c.tone, c.second) = (tone, None);
    (c.chorus, c.phaser, c.tremolo, c.lamp, c.space) = (0.0, 0.0, 0.0, 0.0, 0.0);
    c
}

fn render(e: &mut Engine, c: &Controls, seconds: f64) -> Vec<f32> {
    let n = (f64::from(e.rate()) * seconds) as usize;
    let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
    e.process(c, &mut l, &mut r);
    l
}

/// Amplitude and phase of `f` in the first `n` samples of `x`.
fn probe(x: &[f32], fs: f64, f: f64, n: usize) -> (f64, f64) {
    let (mut re, mut im) = (0.0f64, 0.0f64);
    for (k, v) in x[..n].iter().enumerate() {
        let w = 0.5 - 0.5 * (std::f64::consts::TAU * k as f64 / n as f64).cos();
        let p = std::f64::consts::TAU * f * k as f64 / fs;
        re += w * f64::from(*v) * p.cos();
        im -= w * f64::from(*v) * p.sin();
    }
    (re, im)
}

/// Frequency near `guess`.
fn pitch(x: &[f32], fs: f64, guess: f64) -> f64 {
    let n = 32_768.min(x.len() - 1024);
    let size = |f: f64| {
        let (r, i) = probe(x, fs, f, n);
        r * r + i * i
    };
    let mut f = (0..121).map(|i| guess * (0.985 + 0.000_25 * f64::from(i))).max_by(|a, b| size(*a).total_cmp(&size(*b))).unwrap();
    for _ in 0..2 {
        const H: usize = 480;
        let (a, b) = (probe(x, fs, f, n), probe(&x[H..], fs, f, n));
        let d = (b.1.atan2(b.0) - a.1.atan2(a.0)) - std::f64::consts::TAU * f * H as f64 / fs;
        let d = d - std::f64::consts::TAU * (d / std::f64::consts::TAU).round();
        f += d * fs / (std::f64::consts::TAU * H as f64);
    }
    f
}

fn cents(f: f64, key: f64) -> f64 {
    1200.0 * (f / (440.0 * 2f64.powf((key - 69.0) / 12.0))).log2()
}

#[test]
fn info_and_buses_are_valid() {
    truce_test::assert_valid_info::<Plugin>();
    truce_test::assert_bus_config_instrument::<Plugin>();
    truce_test::assert_no_duplicate_param_ids::<Plugin>();
    truce_test::assert_param_defaults_match::<Plugin>();
    truce_test::assert_param_normalized_clamped::<Plugin>();
    truce_test::assert_param_normalized_roundtrip::<Plugin>();
    truce_test::assert_au_type_codes_ascii::<Plugin>();
    truce_test::assert_fourcc_roundtrip::<Plugin>();
}

#[test]
fn state_round_trips_and_survives_garbage() {
    truce_test::assert_state_round_trip::<Plugin>();
    truce_test::assert_corrupt_state_no_crash::<Plugin>();
    truce_test::assert_empty_state_no_crash::<Plugin>();
}

/// A plug-in just loaded shows the name of its first preset, because it is
/// that preset.
#[test]
fn a_fresh_instance_is_the_first_preset() {
    let p = LuxlandParams::new();
    let first = &presets::library()[0];
    for ((key, id), v) in KEYS.iter().zip(&first.values) {
        let have = p.get_plain((*id).into()).unwrap();
        assert!((have - v).abs() < 1e-3 * v.abs().max(1.0), "{key}: {have} in the plug-in, {v} in {}", first.name);
    }
}

#[test]
fn untouched_it_is_quiet() {
    let r = driver!(Plugin).sample_rate(48_000.0).channels(2).block_size(256).duration(Duration::from_millis(500)).input(InputSource::Silence).run();
    assertions::assert_no_nans(&r);
    assert!(r.output.iter().flatten().all(|v| *v == 0.0), "something sounds in an empty room");
}

#[test]
fn a_key_sounds_and_fades() {
    let r = driver!(Plugin)
        .sample_rate(44_100.0)
        .channels(2)
        .block_size(128)
        .duration(Duration::from_millis(3000))
        .script(|s| {
            s.wait_ms(100);
            s.note_on(64, 0.8);
            s.wait_ms(1200);
            s.note_off(64);
        })
        .run();
    assertions::assert_no_nans(&r);
    let sr = 44_100;
    let on = db(rms(&r.output[0][sr / 5..sr / 2]));
    let late = db(rms(&r.output[0][sr * 5 / 2..sr * 3]));
    assert!(on > -36.0, "too quiet: {on:.1} dBFS");
    assert!(late < on - 50.0, "the damper does not stop it: {on:.1} -> {late:.1}");
}

/// Every tone in the middle of the keyboard, where the fundamental is what
/// one tunes by, at three rates.
#[test]
fn keys_are_in_tune() {
    for tone in 0..TONES {
        for (fs, key) in [(44_100.0, 57u8), (48_000.0, 69), (96_000.0, 72)] {
            let c = plain(tone);
            let mut e = Engine::new(fs);
            e.note_on(key, 0.7, 0, &c);
            let x = render(&mut e, &c, 1.0);
            let f = pitch(&x[(fs * 0.12) as usize..], fs, 440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0));
            let off = cents(f, f64::from(key));
            assert!(off.abs() < 4.0, "{}, key {key} at {fs}: {off:+.2} cents", params::NAMES[tone]);
        }
    }
}

/// The orchestra's A moves everything, the stretch only the ends.
#[test]
fn the_pitch_can_be_moved() {
    let fs = 48_000.0;
    let off = |a4: f32, stretch: f32, key: u8| {
        let mut c = plain(0);
        (c.a4, c.stretch) = (a4, stretch);
        let mut e = Engine::new(fs);
        e.note_on(key, 0.7, 0, &c);
        let x = render(&mut e, &c, 1.0);
        cents(pitch(&x[5760..], fs, 440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0)), f64::from(key))
    };
    let (concert, high) = (off(440.0, 1.0, 69), off(442.0, 1.0, 69));
    assert!((high - concert - 7.85).abs() < 0.6, "{concert:+.2} -> {high:+.2}");
    let (measured, flat) = (off(440.0, 1.0, 100), off(440.0, 0.0, 100));
    assert!(flat.abs() < 2.0 && measured > flat + 2.0, "stretched {measured:+.1}, not stretched {flat:+.1}");
}

/// A harder hand is louder and brighter, on every tone.
#[test]
fn a_harder_hand_is_louder_and_brighter() {
    let fs = 48_000.0;
    for tone in 0..TONES {
        let c = plain(tone);
        let run = |v: f32| {
            let mut e = Engine::new(fs);
            e.note_on(52, v, 0, &c);
            let x = render(&mut e, &c, 0.6);
            let step: Vec<f32> = x.windows(2).map(|w| w[1] - w[0]).collect();
            (db(rms(&x)), db(rms(&step)) - db(rms(&x)))
        };
        let (soft, hard) = (run(0.25), run(1.0));
        assert!(hard.0 > soft.0 + 6.0, "{}: {:.1} -> {:.1} dB", params::NAMES[tone], soft.0, hard.0);
        assert!(hard.1 > soft.1 + 0.5, "{}: brightness {:.1} -> {:.1} dB", params::NAMES[tone], soft.1, hard.1);
    }
}

#[test]
fn wheel_bends_and_pedals_do_their_jobs() {
    let fs = 48_000.0;
    let c = plain(0);
    let mut e = Engine::new(fs);
    e.note_on(64, 0.7, 0, &c);
    render(&mut e, &c, 0.2);
    e.set_bend(1.0);
    let x = render(&mut e, &c, 1.0);
    let f = pitch(&x[9_600..], fs, 370.0);
    assert!(cents(f, 66.0).abs() < 4.0, "{:+.1}", cents(f, 66.0));
    // Sustain keeps a released key ringing; letting go stops it.
    for middle in [false, true] {
        let mut e = Engine::new(fs);
        if !middle {
            e.pedal(true);
        }
        e.note_on(60, 0.7, 0, &c);
        if middle {
            e.sostenuto(true);
        }
        render(&mut e, &c, 0.2);
        e.note_off(60, 0);
        // The middle pedal takes only what was down when it was pressed.
        if middle {
            e.note_on(72, 0.7, 0, &c);
            render(&mut e, &c, 0.1);
            e.note_off(72, 0);
        }
        render(&mut e, &c, 0.6);
        let held = rms(&render(&mut e, &c, 0.2));
        if middle {
            e.sostenuto(false);
        } else {
            e.pedal(false);
        }
        render(&mut e, &c, 0.8);
        let gone = rms(&render(&mut e, &c, 0.1));
        assert!(held > 1e-3 && gone < 0.02 * held, "middle {middle}: {held} -> {gone}");
    }
    // The soft pedal softens the hand.
    let level = |soft: bool| {
        let mut e = Engine::new(fs);
        e.soft(soft);
        e.note_on(60, 0.7, 0, &c);
        db(rms(&render(&mut e, &c, 0.5)))
    };
    assert!(level(true) < level(false) - 2.0);
}

/// Over MIDI: the wheel is the tremolo, CC 11 the volume pedal.
#[test]
fn controllers_reach_the_piano() {
    let run = |cc: u8, v: &'static [f32]| {
        let r = driver!(Plugin)
            .sample_rate(48_000.0)
            .channels(2)
            .block_size(64)
            .duration(Duration::from_millis(900))
            .script(move |s| {
                s.set_param(P::Chorus, 0.0);
                for v in v {
                    s.cc(cc, *v);
                }
                s.note_on(64, 0.8);
            })
            .run();
        assertions::assert_no_nans(&r);
        r
    };
    let level = |v: &'static [f32]| db(rms(&run(11, v).output[0][12_000..40_000]));
    let (open, half) = (level(&[1.0]), level(&[0.5]));
    assert!((3.0..16.0).contains(&(open - half)), "pedal half way: {:.1} dB", half - open);
    // Hosts that begin by sending zeros do not mute the piano; a player who
    // closes the pedal does.
    assert!((level(&[0.0]) - open).abs() < 0.5);
    assert!(level(&[1.0, 0.0]) < open - 40.0);
    let side = |v: &'static [f32]| {
        let r = run(1, v);
        rms(&r.output[0].iter().zip(&r.output[1]).map(|(l, r)| l - r).collect::<Vec<_>>())
    };
    assert!(side(&[1.0]) > 20.0 * side(&[0.0]).max(1e-6), "the wheel does not reach the tremolo");
}

/// Two tones under the same keys are the sum of the two.
#[test]
fn the_notes_of_a_chord_begin_one_after_another() {
    // Two keys in the same instant, and two keys 0.4 ms apart: the same thing.
    let c = plain(0);
    let (mut a, mut b) = (Engine::new(48_000.0), Engine::new(48_000.0));
    a.note_on(60, 0.7, 0, &c);
    a.note_on(72, 0.7, 0, &c);
    let x = render(&mut a, &c, 1.0);
    b.note_on(60, 0.7, 0, &c);
    let mut y = render(&mut b, &c, 19.0 / 48_000.0);
    b.note_on(72, 0.7, 0, &c);
    y.extend(render(&mut b, &c, 1.0));
    let left: Vec<f32> = x.iter().zip(&y).map(|(x, y)| x - y).collect();
    let (left, whole) = (rms(&left), rms(&x));
    assert!(left < 0.003 * whole, "{} dB", db(left / whole));
}

#[test]
fn two_residents_add_up() {
    let fs = 48_000.0;
    let one = |tone: usize, second: Option<usize>| {
        let mut c = plain(tone);
        (c.second, c.blend) = (second, 1.0);
        c.volume_db = -12.0;
        let mut e = Engine::new(fs);
        e.note_on(60, 0.6, 0, &c);
        render(&mut e, &c, 0.4)
    };
    let (a, b, both) = (one(0, None), one(11, None), one(0, Some(11)));
    let off = both.iter().zip(a.iter().zip(&b)).fold(0.0f32, |m, (x, (a, b))| m.max((x - a - b).abs()));
    assert!(off < 1e-4, "{off}");
}

#[test]
fn panic_silences_everything_at_once() {
    let r = driver!(Plugin)
        .sample_rate(48_000.0)
        .channels(2)
        .block_size(64)
        .duration(Duration::from_millis(1600))
        .script(|s| {
            s.set_param(P::Space, 1.0);
            s.set_param(P::Decay, 8.0);
            s.cc(64, 1.0);
            for n in [48, 55, 60, 64, 67] {
                s.note_on(n, 1.0);
            }
            s.wait_ms(1000);
            s.cc(120, 0.0);
            s.wait_ms(580);
        })
        .run();
    assertions::assert_no_nans(&r);
    let sr = 48_000;
    let before = rms(&r.output[0][sr * 8 / 10..sr]);
    let after = r.output[0][sr + sr / 50..sr + sr / 4].iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(before > 0.005, "nothing sounding before the panic");
    assert!(after == 0.0, "still sounding after it: {after}");
}

#[test]
fn process_is_allocation_free() {
    assert!(truce_core::rt::is_active(), "run with --features rt-paranoid");
    truce_core::rt::set_check_dealloc(true);
    assert_no_audio_alloc(|| {
        driver!(Plugin)
            .duration(Duration::from_millis(500))
            .script(|s| {
                s.cc(64, 1.0);
                for n in [48, 55, 60, 64] {
                    s.note_on(n, 0.9);
                }
                s.set_param(P::Tone, 7.0);
                s.set_param(P::Second, 12.0);
                s.set_param(P::Space, 0.7);
                s.set_param(P::Phaser, 0.8);
                s.set_param(P::Tremolo, 0.9);
                s.set_param(P::Bright, 0.8);
                s.set_param(P::Body, -0.5);
                s.wait_ms(60);
                for n in 30..100 {
                    s.note_on(n, 0.7);
                }
                s.cc(1, 1.0);
                s.cc(66, 1.0);
                s.pitch_bend(0.7);
                s.wait_ms(60);
                s.cc(64, 0.0);
                s.cc(66, 0.0);
                s.set_param(P::Tone, 3.0);
                s.set_param(P::A4, 443.0);
                for n in 21..60 {
                    s.note_on(n, 1.0);
                }
                s.wait_ms(100);
                s.cc(123, 0.0);
                s.wait_ms(60);
                s.cc(120, 0.0);
                s.wait_ms(40);
            })
            .run()
    });
    truce_core::rt::set_check_dealloc(false);
}

/// The gate above is only worth something if it can fail.
#[test]
fn the_rt_checker_catches_an_allocation() {
    assert!(truce_core::rt::is_active(), "run with --features rt-paranoid");
    truce_test::assert_audio_alloc(|| {
        let _rt = truce_core::rt::RtSection::enter();
        std::hint::black_box(vec![0u8; 64]);
    });
}

#[test]
fn extreme_settings_stay_finite_and_bounded() {
    for (hi, tone) in [(true, 0.0), (true, 3.0), (true, 15.0), (false, 6.0), (false, 12.0)] {
        for fs in [22_050.0, 48_000.0, 192_000.0] {
            let r = driver!(Plugin)
                .sample_rate(fs)
                .channels(2)
                .duration(Duration::from_millis(900))
                .script(move |s| {
                    for i in &LuxlandParams::new().param_infos() {
                        if [P::Tone, P::Second, P::Hour].iter().all(|q| u32::from(*q) != i.id) {
                            s.set_param(i.id, i.range.denormalize(if hi { 1.0 } else { 0.0 }));
                        }
                    }
                    s.set_param(P::Tone, tone);
                    s.set_param(P::Second, 5.0);
                    s.cc(64, 1.0);
                    s.cc(1, 1.0);
                    for n in (0..128u8).step_by(3) {
                        s.note_on(n, 1.0);
                        s.wait_ms(4);
                    }
                    s.pitch_bend(1.0);
                    for n in (1..128u8).step_by(3) {
                        s.note_on(n, 1.0);
                    }
                    s.wait_ms(400);
                    s.pitch_bend(-1.0);
                })
                .run();
            assertions::assert_no_nans(&r);
            assertions::assert_peak_below(&r, 1.0);
        }
    }
}

/// Mean level of a chord as a preset plays it, and whether it stays inside.
fn chord(c: &Controls) -> (f32, f32) {
    let mut e = Engine::new(48_000.0);
    let (mut l, mut r) = (vec![0.0f32; 96_000], vec![0.0f32; 96_000]);
    for n in [48u8, 60, 64, 67, 71] {
        e.note_on(n, 0.7, 0, c);
    }
    e.process(c, &mut l, &mut r);
    let peak = l.iter().chain(&r).fold(0.0f32, |m, v| {
        assert!(v.is_finite());
        m.max(v.abs())
    });
    (db((0.5 * (rms(&l).powi(2) + rms(&r).powi(2))).sqrt()), peak)
}

#[test]
fn every_preset_parses_sounds_and_stays_bounded() {
    let lib = presets::library();
    assert!(lib.len() >= 32, "{} presets", lib.len());
    for (i, p) in lib.iter().enumerate() {
        assert!(!p.name.is_empty() && !p.category.is_empty() && !p.comment.is_empty() && p.uuid.len() == 36, "preset {i}: {}", p.name);
        assert!(lib[..i].iter().all(|q| q.name != p.name && q.uuid != p.uuid && q.values != p.values), "{} is there twice", p.name);
        let mut c = LuxlandParams::new().controls();
        for ((key, _), v) in KEYS.iter().zip(&p.values) {
            assert!(params::set_named(&mut c, key, *v), "{}: {key}", p.name);
        }
        let (level, peak) = chord(&c);
        assert!((-30.0..-18.0).contains(&level), "{}: {level:.1} dBFS", p.name);
        assert!(peak < 0.95, "{}: peak {peak}", p.name);
    }
}

/// The files in `factory/` are the ones that are built in, and say nothing
/// a preset has no word for.
#[test]
fn the_factory_is_what_is_built_in() {
    let infos = LuxlandParams::new().param_infos();
    let mut count = 0;
    for cat in std::fs::read_dir("factory").unwrap() {
        for file in std::fs::read_dir(cat.unwrap().path()).unwrap() {
            let text = std::fs::read_to_string(file.unwrap().path()).unwrap();
            assert!(presets::library().iter().any(|p| text.contains(&p.uuid)), "not built in:\n{text}");
            for l in text.lines().skip_while(|l| *l != "[params]").skip(1).filter(|l| !l.is_empty()) {
                let (k, v) = l.split_once(" = ").expect("key = value");
                let id: u32 = KEYS.iter().find(|(n, _)| *n == k).unwrap_or_else(|| panic!("no key {k}")).1.into();
                let v: f64 = v.parse().unwrap();
                let range = &infos.iter().find(|i| i.id == id).unwrap().range;
                assert!((range.denormalize(range.normalize(v)) - v).abs() < 1e-3 * v.abs().max(1.0), "{k} = {v} is out of range");
            }
            count += 1;
        }
    }
    assert_eq!(count, presets::library().len());
}

/// The output does not depend on how the host slices time.
#[test]
fn block_size_does_not_matter() {
    let run = |sizes: &'static [usize]| {
        let mut c = LuxlandParams::new().controls();
        (c.space, c.tremolo) = (0.4, 0.5);
        let mut e = Engine::new(48_000.0);
        for n in [48u8, 60, 64, 67] {
            e.note_on(n, 0.8, 0, &c);
        }
        let mut out = Vec::new();
        let mut k = 0;
        while out.len() < 48_000 {
            let n = sizes[k % sizes.len()].min(48_000 - out.len());
            let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
            e.process(&c, &mut l, &mut r);
            out.extend_from_slice(&l);
            k += 1;
        }
        out
    };
    let a = run(&[512]);
    for sizes in [&[64usize][..], &[2048], &[32], &[1, 7, 64, 333, 1024, 3]] {
        let b = run(sizes);
        let off = a.iter().zip(&b).fold(0.0f32, |m, (x, y)| m.max((x - y).abs()));
        assert!(off < 2e-3, "blocks of {sizes:?} differ by {off}");
    }
}

/// With nothing ringing the engine stops and gives exact zeros; a key wakes
/// it at once.
#[test]
fn a_silent_piano_sleeps_and_wakes_on_a_key() {
    let mut c = LuxlandParams::new().controls();
    c.space = 0.6;
    let mut e = Engine::new(48_000.0);
    assert!(e.asleep());
    e.note_on(64, 0.7, 0, &c);
    render(&mut e, &c, 0.5);
    assert!(!e.asleep(), "asleep under a held key");
    e.note_off(64, 0);
    render(&mut e, &c, 14.0);
    assert!(e.asleep(), "still at work long after the release");
    assert!(render(&mut e, &c, 0.01).iter().all(|v| *v == 0.0));
    e.note_on(67, 0.7, 0, &c);
    let peak = render(&mut e, &c, 0.2).iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(peak > 0.02, "no sound after waking: {peak}");
}

/// More keys than there are places: the quietest leave, and nobody hears a
/// click.
#[test]
fn a_full_house_does_not_click() {
    let fs = 48_000.0;
    let mut c = plain(6);
    c.volume_db = -20.0;
    let mut e = Engine::new(fs);
    e.pedal(true);
    let mut out = Vec::new();
    for i in 0..400u32 {
        e.note_on(48 + (i * 7 % 36) as u8, 0.5, 0, &c);
        out.extend(render(&mut e, &c, 0.011));
    }
    // Third differences: the notes hardly show in them, a corner does.
    let corner = |x: &[f32]| x.windows(4).fold(0.0f32, |m, w| m.max((w[3] - w[0] - 3.0 * (w[2] - w[1])).abs()));
    // The first forty notes find a place each.
    let n = (0.011 * fs) as usize;
    let (free, full) = (corner(&out[..40 * n]), corner(&out[100 * n..]));
    assert!(full < 3.0 * free, "corners of {full} against {free}");
}

/// What a player sees after a chord: used by the pictures below.
pub(crate) fn pose(params: &LuxlandParams, notes: &[(u8, f32)], sustain: bool) {
    let c = params.controls();
    let mut e = Engine::new(48_000.0);
    for (key, v) in notes {
        e.note_on(*key, *v, 0, &c);
    }
    render(&mut e, &c, 0.12);
    let mut glow = [Glow::default(); SHOWN];
    e.glow(&mut glow);
    params.ui.show(&glow);
    params.ui.sustain.store(u32::from(sustain), Ordering::Relaxed);
    assert_eq!(glow.iter().filter(|g| g.key != 0).count(), notes.len() * if c.second.is_some() { 2 } else { 1 });
    assert!(notes.is_empty() || glow[0].line.iter().any(|l| *l > 0.01) && glow[0].line.len() == LINES);
}

fn load(params: &LuxlandParams, name: &str) {
    let preset = presets::library().iter().find(|p| p.name == name).unwrap_or_else(|| panic!("no preset {name}"));
    for ((_, id), v) in KEYS.iter().zip(&preset.values) {
        params.set_plain((*id).into(), *v);
    }
}

fn shoot(path: &str, params: &Arc<LuxlandParams>, w: u32, h: u32) {
    let mut editor = Luxland::editor(params.clone());
    editor.set_scale_factor(2.0);
    assert!(editor.set_size(w, h) || (w, h) == (ui::WINDOW_W, ui::WINDOW_H), "{w}x{h} refused");
    let (px, pw, ph) = editor.screenshot(params.clone()).expect("the editor renders headless");
    truce_test::save_png(std::path::Path::new(path), &px, pw, ph);
}

const CHORD: [(u8, f32); 5] = [(43, 0.8), (55, 0.6), (62, 0.7), (67, 0.75), (71, 0.9)];

/// Renders the editor for the README.
/// `cargo test --release --lib screenshots -- --ignored`
#[test]
#[ignore = "writes PNGs for a visual check"]
fn screenshots() {
    std::fs::create_dir_all("docs").unwrap();
    let params = Arc::new(LuxlandParams::new());
    let names: Vec<&str> = presets::library().iter().map(|p| p.name.as_str()).collect();
    let layered = presets::library().iter().find(|p| p.values[1] > 0.0).map_or(names[0], |p| p.name.as_str());
    for (file, hour, name) in [("screenshot", 0.0, names[0]), ("screenshot-dusk", 1.0, layered), ("screenshot-night", 2.0, "Vibes")] {
        load(&params, name);
        params.set_plain(P::Hour.into(), hour);
        pose(&params, &CHORD, hour == 1.0);
        shoot(&format!("docs/{file}.png"), &params, ui::WINDOW_W, ui::WINDOW_H);
    }
}

/// `cargo test --release --lib screenshot_sizes -- --ignored`, then look at
/// every picture in target/sizes.
#[test]
#[ignore = "writes PNGs for a visual check"]
fn screenshot_sizes() {
    std::fs::create_dir_all("target/sizes").unwrap();
    let params = Arc::new(LuxlandParams::new());
    let show = |name: &str, i: usize, w: u32, h: u32| {
        params.set_plain(P::Tone.into(), (i * 5 % TONES) as f64);
        params.set_plain(P::Second.into(), if i % 2 == 1 { (i % TONES + 1) as f64 } else { 0.0 });
        params.set_plain(P::Hour.into(), (i % 3) as f64);
        pose(&params, &CHORD[..i % 6], i % 4 == 1);
        shoot(&format!("target/sizes/{name}.png"), &params, w, h);
    };
    for (i, (name, w, h)) in [
        ("default", ui::WINDOW_W, ui::WINDOW_H),
        ("small", 480, 340),
        ("laptop", 1280, 720),
        ("narrow-tall", 600, 1000),
        ("square", 900, 900),
        ("panel", 1400, 420),
        ("hd", 1920, 1080),
        ("ipad-landscape", 1180, 820),
        ("ipad-portrait", 820, 1180),
        ("phone-portrait", 480, 900),
        ("phone-landscape", 852, 393),
    ]
    .into_iter()
    .enumerate()
    {
        show(name, i, w, h);
    }
    for (flag, what) in [(&ui::tests::OPEN, "presets"), (&ui::tests::CHOOSING, "residents"), (&ui::tests::MORE, "more")] {
        flag.store(true, Ordering::Relaxed);
        for (i, (name, w, h)) in [("", ui::WINDOW_W, ui::WINDOW_H), ("-small", 480, 340), ("-tall", 600, 1000)].into_iter().enumerate() {
            show(&format!("{what}{name}"), i, w, h);
        }
        flag.store(false, Ordering::Relaxed);
    }
}

/// How the atlas is made up. `cargo test … the_atlas_in_numbers -- --ignored --nocapture`
#[test]
#[ignore = "a measurement"]
fn the_atlas_in_numbers() {
    for (t, name) in atlas().tones.iter().zip(params::NAMES) {
        let sum = |f: &dyn Fn(&crate::dsp::atlas::Zone) -> usize| t.zones.iter().map(f).sum::<usize>() as f32 / t.zones.len() as f32;
        println!(
            "{name}: {} zones, {:.1} strands, {:.0} partials, {:.0} grains each",
            t.zones.len(),
            sum(&|z| z.strands.len()),
            sum(&|z| z.partials.len()),
            sum(&|z| z.grains.len())
        );
    }
}
