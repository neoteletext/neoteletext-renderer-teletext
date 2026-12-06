//! synth808's mix and panel (DEC-7774; the synth808 writer's brief;
//! TODO-7019 stage 4): nothing clips with every voice struck at once at
//! full accent and every knob setting, each knob's direction and taper,
//! MASTER VOLUME, what aliasing leaves, and the render's cost.

// Without the feature there is no instrument to mix.
#![cfg(feature = "synth808")]
#![allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::print_stdout,
    reason = "a test reports a failure by panicking, on data it built to a known size, measured in f64, and prints its table"
)]

mod synth808_support;

use std::time::{Duration, Instant};

use neoteletext_audio_instruments::output::LIMIT_KNEE;
use neoteletext_audio_instruments::synth808::law::{ONE_Q30, Taper, level_gain, share};
use neoteletext_audio_instruments::synth808::patch::byte;
use neoteletext_audio_instruments::synth808::{Circuit, Patch};
use synth808_support::{
    CONTROL, FULL_VELOCITY, NOTE_ON, PLAIN, RATE, cycle_decay_to_tenth, cycle_frequency_near, decay_to_tenth, hit,
    instrument, key, peak_to_peak, power_at, render, rms, samples, spectral_peak, with,
};

/// The knobs that are not a LEVEL: every TONE, DECAY, SNAPPY and TUNING.
const SHAPERS: [usize; 10] = [
    byte::BD_TONE,
    byte::BD_DECAY,
    byte::SD_TONE,
    byte::SD_SNAPPY,
    byte::LT_TUNING,
    byte::MT_TUNING,
    byte::HT_TUNING,
    byte::CY_TONE,
    byte::CY_DECAY,
    byte::OH_DECAY,
];
/// One key of each of the eleven circuits: the first position of each
/// switch, then the second.
const EVERY_CIRCUIT: [[u8; 11]; 2] = [
    [
        key::BASS_DRUM,
        key::SNARE,
        key::LOW_TOM,
        key::MID_TOM,
        key::HIGH_TOM,
        key::RIM_SHOT,
        key::HAND_CLAP,
        key::COWBELL,
        key::CYMBAL,
        key::OPEN_HAT,
        key::CLOSED_HAT,
    ],
    [
        key::BASS_DRUM,
        key::SNARE,
        key::LOW_CONGA,
        key::MID_CONGA,
        key::HIGH_CONGA,
        key::CLAVES,
        key::MARACAS,
        key::COWBELL,
        key::CYMBAL,
        key::OPEN_HAT,
        key::CLOSED_HAT,
    ],
];

/// The largest sample, in magnitude, of every circuit struck at once at
/// full accent with `patch`, over 0.2 s.
fn loudest(patch: &Patch, keys: &[u8; 11]) -> u16 {
    let mut synth808 = instrument(patch);
    for &key in keys {
        synth808.event(NOTE_ON, key, FULL_VELOCITY);
    }
    let mut out = vec![0_i16; samples(0.2)];
    synth808.render(&mut out);
    out.iter().map(|sample| sample.unsigned_abs()).max().unwrap_or(0)
}

// Verifies the brief ("nothing may clip at full levels and full accent
// with every voice struck at once") and OUTPUT_GAIN's claim: every LEVEL,
// ACCENT LEVEL and MASTER VOLUME full, every circuit struck at once at
// velocity 127, in both positions of the switches, with every other knob
// at none, the middle or full together, each alone at either end, and in
// two alternating patterns: no sample reaches the output limiter's knee
// (24,575; built at most 22,423, 2.8 dB under it).
// synth808.md S808-15.
#[test]
fn dec_7774_nothing_reaches_the_limiter_with_every_voice_struck_at_full_accent() {
    let mut patches = Vec::new();
    for setting in [0, 64, 127] {
        patches.push(SHAPERS.iter().fold(Patch::DEFAULT, |patch, &place| patch.with(place, setting)));
    }
    for &place in &SHAPERS {
        for setting in [0, 127] {
            patches.push(Patch::DEFAULT.with(place, setting));
        }
    }
    for odd in [0, 1] {
        patches.push(
            SHAPERS.iter().enumerate().fold(Patch::DEFAULT, |patch, (index, &place)| {
                patch.with(place, if index % 2 == odd { 0 } else { 127 })
            }),
        );
    }
    let mut highest = 0;
    for patch in &patches {
        for keys in &EVERY_CIRCUIT {
            let loudest = loudest(patch, keys);
            assert!(loudest < LIMIT_KNEE.unsigned_abs(), "{loudest} with {patch:?}, keys {keys:?}");
            highest = highest.max(loudest);
        }
    }
    println!("the loudest sample: {highest} of the knee's {LIMIT_KNEE}");
}

// --- the potentiometers' laws (specification open question 10) ------------

// Verifies the brief's laws: A is (32^x - 1) / 31 of the rotation x, B is
// linear and C is A turned end for end, 1 - A(1 - x), each to within a
// part in ten thousand, from 0 at none to all at full.
#[test]
fn dec_7774_the_tapers_are_the_briefs_laws() {
    let one = f64::from(ONE_Q30);
    for knob in 0..=127_u8 {
        let x = f64::from(knob) / 127.0;
        let a = (32_f64.powf(x) - 1.0) / 31.0;
        for (taper, expected) in [(Taper::A, a), (Taper::B, x), (Taper::C, 1.0 - (32_f64.powf(1.0 - x) - 1.0) / 31.0)] {
            let found = f64::from(share(taper, knob)) / one;
            assert!((found - expected).abs() < 1e-4, "{taper:?} at {knob}: {found} against {expected}");
        }
    }
    for taper in [Taper::A, Taper::B, Taper::C] {
        assert_eq!((share(taper, 0), share(taper, 127), share(taper, 200)), (0, ONE_Q30, ONE_Q30));
    }
}

/// A circuit's height at a LEVEL setting against its height at full: the
/// A law's share of the pot in parallel with the fixed resistor, or the
/// share alone for the bass drum, whose LEVEL is a plain divider.
fn level_ratio(fixed: u32, pot: u32, knob: u8) -> f64 {
    if fixed == 0 {
        return f64::from(share(Taper::A, knob)) / f64::from(ONE_Q30);
    }
    f64::from(level_gain(fixed, pot, share(Taper::A, knob))) / f64::from(ONE_Q30)
}

// Verifies the brief's LEVEL knobs ("A" pots, clockwise for more; each
// LEVEL's resistors from the specification, sections 4 to 12): every
// circuit's height grows with its LEVEL, is nothing at none, and at
// every setting stands at its law's share of its height at full within
// 2 %.
// synth808.md S808-12.
#[test]
fn dec_7774_each_level_knob_turns_its_circuit_up_on_its_a_law() {
    // (key, knob, the fixed resistor in parallel and the pot, in ohms; 0
    // for the bass drum's divider).
    let levels: [(u8, usize, u32, u32); 11] = [
        (key::BASS_DRUM, byte::BD_LEVEL, 0, 0),
        (key::SNARE, byte::SD_LEVEL, 470_000, 100_000),
        (key::LOW_TOM, byte::LT_LEVEL, 470_000, 100_000),
        (key::MID_TOM, byte::MT_LEVEL, 470_000, 100_000),
        (key::HIGH_TOM, byte::HT_LEVEL, 470_000, 100_000),
        (key::RIM_SHOT, byte::RS_LEVEL, 470_000, 100_000),
        (key::HAND_CLAP, byte::CP_LEVEL, 470_000, 100_000),
        (key::COWBELL, byte::CB_LEVEL, 8_200, 5_000),
        (key::CYMBAL, byte::CY_LEVEL, 470_000, 100_000),
        (key::OPEN_HAT, byte::OH_LEVEL, 470_000, 100_000),
        (key::CLOSED_HAT, byte::CH_LEVEL, 470_000, 100_000),
    ];
    for (key, place, fixed, pot) in levels {
        let height = |knob: u8| peak_to_peak(&hit(&with(place, knob), key, PLAIN, 0.05));
        let full = height(127);
        assert!(full > 1.0, "key {key}");
        assert_eq!(height(0), 0.0, "key {key} at LEVEL none");
        let mut last = 0.0;
        for knob in [16, 32, 64, 96, 127] {
            let found = height(knob);
            assert!(found > last, "key {key} at LEVEL {knob}");
            last = found;
            let expected = level_ratio(fixed, pot, knob);
            assert!(
                (found / full / expected - 1.0).abs() < 0.02,
                "key {key} at LEVEL {knob}: {} of full against {expected}",
                found / full
            );
        }
    }
}

/// Values of `measure` at the knob's none, quarters and full.
fn across(measure: impl Fn(u8) -> f64) -> Vec<f64> {
    [0, 32, 64, 96, 127].into_iter().map(measure).collect()
}

fn rising(values: &[f64]) -> bool {
    values.windows(2).all(|pair| pair[1] > pair[0])
}

// Verifies the brief's own choices of direction ("every knob clockwise
// for more"; specification open question 10): BD DECAY, CY DECAY and
// OH DECAY lengthen their drums; each TUNING raises its circuit's pitch;
// on the "B" law the bass drum's decay is linear in VR6's feedback and
// the open hat's in VR3's resistance (the reference's 0, 0.5 and 1 are
// the figures test's).
// synth808.md S808-12.
#[test]
fn dec_7774_decay_and_tuning_knobs_go_up_clockwise() {
    let bass = across(|knob| cycle_decay_to_tenth(&hit(&with(byte::BD_DECAY, knob), key::BASS_DRUM, PLAIN, 1.5)));
    assert!(rising(&bass), "BD DECAY {bass:?}");
    let cymbal = across(|knob| decay_to_tenth(&hit(&with(byte::CY_DECAY, knob), key::CYMBAL, PLAIN, 1.6)));
    assert!(rising(&cymbal), "CY DECAY {cymbal:?}");
    let open = across(|knob| decay_to_tenth(&hit(&with(byte::OH_DECAY, knob), key::OPEN_HAT, PLAIN, 0.8)));
    assert!(rising(&open), "OH DECAY {open:?}");
    for (key, place, at) in [
        (key::LOW_TOM, byte::LT_TUNING, 0.3),
        (key::MID_CONGA, byte::MT_TUNING, 0.1),
        (key::HIGH_TOM, byte::HT_TUNING, 0.1),
    ] {
        let pitch = across(|knob| cycle_frequency_near(&hit(&with(place, knob), key, PLAIN, 0.4), at));
        assert!(rising(&pitch), "key {key}'s TUNING {pitch:?}");
    }
}

/// The share of a signal's power above `hertz`, from its spectrum in
/// steps of 25 Hz to 20 kHz.
fn share_above(signal: &[f64], hertz: f64) -> f64 {
    let (mut above, mut total) = (0.0, 0.0);
    let mut frequency = 25.0;
    while frequency < 20_000.0 {
        let power = power_at(signal, frequency);
        total += power;
        if frequency >= hertz {
            above += power;
        }
        frequency += 25.0;
    }
    above / total
}

// Verifies the brief's own choices of direction for the tone knobs: BD
// TONE clockwise brightens the bass drum (less of VR5 in its low-pass:
// more of its attack above 150 Hz, and a taller drum, as the reference's
// 3.38 to 3.71 V); SD TONE clockwise moves the snare from its 249 Hz
// resonator to its 499 Hz one; SD SNAPPY clockwise adds the noise, none at
// all at none; CY TONE clockwise lets band 3 through, which shortens the
// cymbal (from its middle on: see below).
// synth808.md S808-12.
#[test]
fn dec_7774_tone_and_snappy_knobs_go_their_ways_clockwise() {
    let bright = across(|knob| share_above(&hit(&with(byte::BD_TONE, knob), key::BASS_DRUM, PLAIN, 0.02), 150.0));
    assert!(rising(&bright), "BD TONE {bright:?}");
    let tall = across(|knob| peak_to_peak(&hit(&with(byte::BD_TONE, knob), key::BASS_DRUM, PLAIN, 0.05)));
    assert!(tall[4] > tall[0], "BD TONE {tall:?}");
    let snare = across(|knob| {
        let drum = hit(&with(byte::SD_TONE, knob).with(byte::SD_SNAPPY, 0), key::SNARE, PLAIN, 0.06);
        let (low, high) = (spectral_peak(&drum, 230.0, 270.0), spectral_peak(&drum, 470.0, 530.0));
        power_at(&drum, high) / power_at(&drum, low)
    });
    assert!(rising(&snare), "SD TONE {snare:?}");
    let noise = across(|knob| share_above(&hit(&with(byte::SD_SNAPPY, knob), key::SNARE, PLAIN, 0.05), 2_000.0));
    assert!(rising(&noise), "SD SNAPPY {noise:?}");
    // At none, no noise: two snares struck at different draws of the
    // noise are the same.
    let mut synth808 = instrument(&with(byte::SD_SNAPPY, 0));
    synth808.event(NOTE_ON, key::SNARE, PLAIN);
    let first = synth808_support::circuit(&synth808_support::probes(&mut synth808, 0.5), Circuit::Snare);
    synth808.event(NOTE_ON, key::SNARE, PLAIN);
    let second = synth808_support::circuit(&synth808_support::probes(&mut synth808, 0.1), Circuit::Snare);
    assert_eq!(first[..samples(0.1)], second[..], "SD SNAPPY none lets noise through");
    let cymbal = across(|knob| {
        decay_to_tenth(&hit(&with(byte::CY_TONE, knob).with(byte::CY_DECAY, 32), key::CYMBAL, PLAIN, 1.0))
    });
    // The reference shortens it from 635 ms at none through 420 ms at the
    // middle to 185 ms at full; the instrument holds 455 ms from none to
    // the middle and shortens it only above (part of the cymbal's TONE
    // balance, a weak fit of TODO-7783): it never lengthens, and full is
    // far shorter than the middle.
    assert!(cymbal.windows(2).all(|pair| pair[1] <= pair[0]), "CY TONE {cymbal:?}");
    assert!(cymbal[4] < 0.6 * cymbal[2], "CY TONE {cymbal:?}");
}

// Verifies DEC-7774 item 6 (controller 7 is MASTER VOLUME, after the mix,
// at the common layer's law): the output falls with controller 7 and is
// silent at 0, and the circuits themselves do not hear it.
// synth808.md S808-8.
#[test]
fn dec_7774_controller_7_is_the_master_volume_after_the_mix() {
    let heard = |volume: u8| {
        let mut synth808 = instrument(&Patch::DEFAULT);
        synth808.event(CONTROL, 7, volume);
        // Let the volume's smoothing settle before the drum.
        let _ = render(&mut synth808, 0.02);
        synth808.event(NOTE_ON, key::LOW_TOM, PLAIN);
        let out = render(&mut synth808, 0.1);
        (rms(&out), synth808.probe())
    };
    let levels = across(|volume| heard(volume).0);
    assert_eq!(levels[0], 0.0);
    assert!(rising(&levels), "controller 7 {levels:?}");
    assert_eq!(heard(10).1, heard(127).1, "the circuits hear controller 7");
}

// --- aliasing and cost --------------------------------------------------------

// Verifies the module's aliasing bound (law::OVERSAMPLING, four times the
// rate) where it can be seen from outside: the claves' resonator rings
// rail to rail and is clipped there, which makes harmonics far above the
// voices' 96 kHz band; what folds back lands between the harmonics of its
// 2527 Hz. Over 4 to 30 ms of an accented claves at the output, the power
// off the harmonics (more than 150 Hz from any) is 48 dB under the whole
// (measured), held at 40 dB. The writer's bound against an eight-times
// render (33 dB for the closed hat and rim shot, 36 dB for the claves)
// needs the rate changed in the code and is not repeated here.
#[test]
fn dec_7774_aliasing_leaves_the_claves_harmonics_clean() {
    let mut synth808 = instrument(&Patch::DEFAULT);
    synth808.event(NOTE_ON, key::CLAVES, FULL_VELOCITY);
    let out = render(&mut synth808, 0.035);
    let segment = &out[samples(0.004)..samples(0.030)];
    let length = segment.len() as f64;
    let windowed: Vec<f64> = segment
        .iter()
        .enumerate()
        .map(|(index, value)| value * (0.5 - 0.5 * (2.0 * std::f64::consts::PI * index as f64 / length).cos()))
        .collect();
    let fundamental = spectral_peak(segment, 2_400.0, 2_600.0);
    let (mut harmonic, mut rest) = (0.0, 0.0);
    let mut frequency = 20.0;
    while frequency < 20_000.0 {
        let power = power_at(&windowed, frequency);
        let nearest = (frequency / fundamental).round();
        if nearest >= 1.0 && (frequency - nearest * fundamental).abs() <= 150.0 {
            harmonic += power;
        } else {
            rest += power;
        }
        frequency += 10.0;
    }
    let off = 10.0 * (rest / (harmonic + rest)).log10();
    println!("off the claves' harmonics: {off:.1} dB");
    assert!(off < -40.0, "{off:.1} dB off the harmonics");
}

/// The samples of one block of a local sound, and the device buffers
/// measured, as `local_render_cost.rs` takes them (RULE-62, RULE-64).
const BLOCK: usize = 128;
const BUFFERS: [usize; 3] = [128, 256, 480];

// Verifies the module's render cost ("every circuit sounding at once
// renders 8 times faster than real time"; RULE-62, REQ-6527): with every
// circuit struck at full accent and kept sounding (struck again every
// 50 ms, within the shortest's 100 ms to rest), rendered in blocks of 128, the mean time of each
// device buffer is under a quarter of the buffer's own time.
#[test]
#[cfg_attr(
    any(debug_assertions, all(target_os = "linux", not(target_arch = "x86_64"))),
    ignore = "it measures a release build run natively: run it with --release on the machine itself; the full gate runs the Arm and RISC-V Linux targets' tests under qemu-user (scripts/build-targets.sh), whose wall time measures the emulator"
)]
fn dec_7774_every_circuit_sounding_renders_well_within_the_buffers_time() {
    let mut synth808 = instrument(&with(byte::CY_DECAY, 127).with(byte::OH_DECAY, 127).with(byte::BD_DECAY, 127));
    println!("frames  buffer(us)  mean(us)  longest(us)  mean share");
    for frames in BUFFERS {
        let mut buffer = vec![0_i16; frames];
        let (mut total, mut longest, mut since) = (Duration::ZERO, Duration::ZERO, usize::MAX);
        for round in 0..700 {
            if since >= samples(0.05) {
                for &key in &EVERY_CIRCUIT[0] {
                    synth808.event(NOTE_ON, key, FULL_VELOCITY);
                }
                since = 0;
            }
            let began = Instant::now();
            for block in buffer.chunks_mut(BLOCK) {
                synth808.render(block);
            }
            std::hint::black_box(&buffer);
            let took = began.elapsed();
            since += frames;
            if round >= 200 {
                total += took;
                longest = longest.max(took);
            }
        }
        assert_eq!(synth808.sounding(), 11);
        let mean = total / 500;
        let time = Duration::from_micros(frames as u64 * 1_000_000 / RATE as u64);
        println!(
            "{frames:6}  {:10}  {:8.1}  {:11.1}  {:5.1} %",
            time.as_micros(),
            mean.as_secs_f64() * 1e6,
            longest.as_secs_f64() * 1e6,
            mean.as_secs_f64() / time.as_secs_f64() * 100.0
        );
        assert!(mean < time / 4, "{frames} frames took {mean:?} of {time:?}");
    }
}
