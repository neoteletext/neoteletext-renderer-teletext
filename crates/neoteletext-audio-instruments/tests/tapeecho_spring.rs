//! The tape echo's optional spring against its design (DEC-7770 version
//! 3; `~/devel/synthesizer-reference/echo/design.md` sections 8 to 11,
//! "design" below; TODO-7797, TODO-7019 step 8): one dispersive all-pass
//! loop, its group delays, its repeats, what it passes above its
//! transition, its storage and its silence.
//!
//! The spring is heard alone: every head at 0 and the spring at full, so
//! the echo's output is the spring's.
//!
//! Every test here verifies REQ-7815, the effects of the audio profile, as
//! well as the record or figure its own comment names.

// Without the feature there is no spring.
#![cfg(feature = "spring")]
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::print_stdout,
    reason = "a test reports a failure by panicking, on data it built to a known size, measured in f64, and prints its figures"
)]

#[path = "analog_support.rs"]
mod analog_support;
mod tapeecho_support;

use std::f64::consts::PI;

use neoteletext_audio_instruments::analog::filter::StateVariable;
use neoteletext_audio_instruments::analog::frequency;
use neoteletext_audio_instruments::effects::tapeecho::{SPRING_DECAY, SPRING_LENGTH, SPRING_LEVEL, Setup};
use neoteletext_audio_instruments::effects::{Kernel, PULLED_BLOCK_SAMPLES};
use tapeecho_support::{Echo, PathEcho, RATE, STEADY, echo, heads, run, run_silent, with};

/// The default tape, 4 s (controller 119 at 7).
const TAPE_DEFAULT: u8 = 7;

/// The spring alone at full, with `settings`: heads silent.
fn spring(settings: &[(u8, u8)]) -> Echo {
    echo(TAPE_DEFAULT, &with(&with(&STEADY, &heads([0; 4])), &with(&[(SPRING_LEVEL, 127)], settings)))
}

/// The spring's length in samples at controller 118's value: 30 + 50 v ÷
/// 127 ms (design section 6).
fn length_of(value: u8) -> f64 {
    (30.0 + 50.0 * f64::from(value) / 127.0) * RATE / 1_000.0
}

/// The all-pass coefficient, the stretch and the sections of the cascade
/// (design section 8: a = 0.62, K = 6, 100 sections).
const ALLPASS: f64 = 0.62;
const STRETCH: f64 = 6.0;
const SECTIONS: f64 = 100.0;

/// The cascade's group delay at `hz`, in samples, in floating point: each
/// stretched section `A(z^K)` delays by `K (1 − a²) ÷ (1 + a² + 2a cos Kω)`.
fn cascade_delay(hz: f64) -> f64 {
    let turn = STRETCH * 2.0 * PI * hz / RATE;
    SECTIONS * STRETCH * (1.0 - ALLPASS * ALLPASS) / (1.0 + ALLPASS * ALLPASS + 2.0 * ALLPASS * turn.cos())
}

/// The phase of a response at `hz`, from its samples.
fn phase_at(response: &[f64], hz: f64) -> f64 {
    let (mut real, mut imaginary) = (0.0, 0.0);
    for (index, &sample) in response.iter().enumerate() {
        let angle = 2.0 * PI * hz * index as f64 / RATE;
        real += sample * angle.cos();
        imaginary -= sample * angle.sin();
    }
    imaginary.atan2(real)
}

/// The group delay of a response at `hz`, in samples, from its phase a
/// tenth of a hertz either side.
fn group_delay(response: &[f64], hz: f64) -> f64 {
    let step = 0.1;
    let mut change = phase_at(response, hz + step) - phase_at(response, hz - step);
    change -= 2.0 * PI * (change / (2.0 * PI)).round();
    -change / (2.0 * PI * 2.0 * step) * RATE
}

/// The spring's DC block's group delay at `hz`, in samples: (1 − z⁻¹) ÷ (1
/// − r z⁻¹) with r = e^(−2π 40 ÷ 48,000), a cut at 40 Hz (design section 8).
fn dc_block_delay(hz: f64) -> f64 {
    let pole = (-2.0 * PI * 40.0 / RATE).exp();
    let response: Vec<f64> =
        (0..48_000).map(|index| if index == 0 { 1.0 } else { (pole - 1.0) * pole.powi(index - 1) }).collect();
    group_delay(&response, hz)
}

/// The output low-pass's group delay at `hz`, in samples: the engine's
/// two-pole at the transition frequency, 4 kHz, with the damping of a
/// Butterworth filter, √2 (design section 8), measured from its impulse
/// response.
fn low_pass_delay(hz: f64) -> f64 {
    let mut filter = StateVariable::new();
    let damping = (2_f64.sqrt() * f64::from(1_u32 << 28)) as i32;
    filter.set(frequency(4_000_000, 48_000), damping);
    let height = 1 << 20;
    let response: Vec<f64> = (0..4_800)
        .map(|index| f64::from(filter.tick(if index == 0 { height } else { 0 }).low) / f64::from(height))
        .collect();
    group_delay(&response, hz)
}

// Verifies DEC-7770, design section 11 item 8: the sections' group delay
// is 2.94 ms at 100 Hz and 32.2 ms at 3.5 kHz (±2 %). Measured from the
// phase of the spring's first pass after an impulse, at its longest
// length (80 ms), less the DC block's and the output low-pass's group
// delays, which lie outside the sections.
#[test]
fn the_cascade_delays_low_frequencies_least_and_those_near_its_transition_most() {
    let mut echo = spring(&[(SPRING_LENGTH, 127)]);
    let mut input = vec![0.0; 3_800];
    input[0] = 0.5;
    let output = run(&mut echo, &input);
    let first_pass: Vec<f64> = output.iter().map(|sample| sample / 0.5).collect();
    for (hz, design_ms) in [(100.0, 2.94), (3_500.0, 32.2)] {
        let total = group_delay(&first_pass, hz);
        let sections = total - dc_block_delay(hz) - low_pass_delay(hz);
        let ms = sections / RATE * 1_000.0;
        println!(
            "{hz} Hz: {ms:.3} ms (design {design_ms}, computed {:.3}; the whole first pass {:.2} samples)",
            cascade_delay(hz) / RATE * 1_000.0,
            total
        );
        assert!((ms / design_ms - 1.0).abs() <= 0.02, "{hz} Hz: {ms} ms for {design_ms}");
    }
}

/// The spring's impulse response at its default length and decay, for
/// `passes` passes and a little more.
fn default_response(passes: usize) -> (Vec<f64>, f64) {
    let length = length_of(65);
    let mut echo = spring(&[]);
    let mut input = vec![0.0; (length * (passes as f64 + 0.5)) as usize];
    input[0] = 0.5;
    (run(&mut echo, &input), length)
}

/// The complex response of the run of `samples` from `first`, `length`
/// long, at `hz`: (real, imaginary).
fn response_at(samples: &[f64], first: usize, length: usize, hz: f64) -> (f64, f64) {
    let (mut real, mut imaginary) = (0.0, 0.0);
    for (offset, &sample) in samples[first..first + length].iter().enumerate() {
        let angle = 2.0 * PI * hz * (first + offset) as f64 / RATE;
        real += sample * angle.cos();
        imaginary -= sample * angle.sin();
    }
    (real, imaginary)
}

/// Where each pass starts: a pass's low frequencies arrive 140.7 samples
/// (the cascade's least delay) after its start; each run is the spring's
/// length, starting 200 samples before.
fn passes(length: f64, count: usize) -> Vec<usize> {
    (0..count).map(|pass| (pass as f64 * length) as usize).collect()
}

// Verifies DEC-7770, design section 11 item 8: each repeat is 20 log10(0.70),
// −3.1 dB, below the last at 200 Hz (±0.5 dB), the decay at its default
// (controller 117 at 76: 0.4 + 0.5 × 76 ÷ 127 = 0.699). The DC block in
// the loop takes 0.17 dB more a pass at 200 Hz.
#[test]
fn each_repeat_falls_by_the_decay_at_200_hz() {
    let (output, length) = default_response(6);
    let starts = passes(length, 6);
    let run_length = length as usize;
    let levels: Vec<f64> = starts
        .iter()
        .map(|&start| {
            let (real, imaginary) = response_at(&output, start, run_length, 200.0);
            real.hypot(imaginary)
        })
        .collect();
    let wanted = 20.0 * (0.4 + 0.5 * 76.0 / 127.0_f64).log10();
    for pair in levels.windows(2) {
        let fall = 20.0 * (pair[1] / pair[0]).log10();
        println!("a repeat at 200 Hz {fall:.3} dB from the last (design {wanted:.3})");
        assert!((fall - wanted).abs() <= 0.5, "{fall} dB for {wanted}");
    }
}

// Verifies DEC-7770, design section 11 item 8: "the low-frequency repeats
// are spaced by the spring length (±1 sample)". That does not hold as the
// design words it, and the test holds what was measured with its reason:
// the same design puts a 40 Hz DC block in the loop, a high-pass, whose
// phase leads at low frequencies (at 200 Hz by atan(40 ÷ 200), 7.5
// samples), so each pass's low frequencies come that much early; and it
// asks the loop's delay to wander by 4 samples of low-passed noise
// (section 8). Measured (5 December 2026), the spacing of the low
// frequencies (the response through four one-poles at 300 Hz, pass
// against pass by cross-correlation) is 2,658.9 to 2,661.6 samples for a
// spring of 2,668.35. Held: each spacing within the wander and one sample
// of the spring length less the DC block's lead at 200 Hz.
#[test]
fn the_repeats_are_spaced_by_about_the_spring_length() {
    let (output, length) = default_response(9);
    let pole = (-2.0 * PI * 300.0 / RATE).exp();
    let mut low = output.clone();
    for _ in 0..4 {
        let mut state = 0.0;
        for sample in &mut low {
            state = (1.0 - pole) * *sample + pole * state;
            *sample = state;
        }
    }
    // The lag at which each pass best matches the next turned over (the
    // loop's gain is negative), by cross-correlation within 60 samples of
    // the spring length, placed by a parabola.
    let window = 1_200;
    let spacings: Vec<f64> = (0..7)
        .map(|pass| {
            let first = (f64::from(pass) * length) as usize;
            let correlation = |lag: usize| -> f64 {
                -(first..first + window).map(|index| low[index] * low[index + lag]).sum::<f64>()
            };
            let nominal = length.round() as usize;
            let best = (nominal - 60..=nominal + 60)
                .max_by(|&a, &b| correlation(a).total_cmp(&correlation(b)))
                .expect("a range");
            let (before, here, after) = (correlation(best - 1), correlation(best), correlation(best + 1));
            let curve = before - 2.0 * here + after;
            best as f64 + if curve == 0.0 { 0.0 } else { 0.5 * (before - after) / curve }
        })
        .collect();
    println!("the spring length {length:.2} samples; the repeats' spacings {spacings:.2?}");
    let pole = (-2.0 * PI * 40.0 / RATE).exp();
    let turn = 2.0 * PI * 200.0 / RATE;
    // The DC block's phase at 200 Hz: (1 − e^−jω) ÷ (1 − r e^−jω).
    let numerator = turn.sin().atan2(1.0 - turn.cos());
    let denominator = (pole * turn.sin()).atan2(1.0 - pole * turn.cos());
    let lead = (numerator - denominator) / turn;
    println!("the DC block leads by {lead:.2} samples at 200 Hz");
    for spacing in spacings {
        assert!((spacing - (length - lead)).abs() <= 4.0 + 1.0, "a spacing of {spacing} for {length} less {lead}");
    }
}

// Verifies DEC-7770, design section 11 item 8: "nothing above 4.5 kHz is
// within 30 dB of the sound below 4 kHz". That does not hold, and cannot
// behind the design's own structure: the output's low-pass is one
// two-pole at 4 kHz (section 8), on an all-pass loop that passes every
// frequency, so white noise comes out 12 dB an octave down above 4 kHz,
// and 30 dB down only about two octaves up. The test holds the measured
// figures (5 December 2026; white noise in, Welch's average of spectra):
// the 500 Hz band from 4.5 kHz is 4.25 dB below the mean from 100 Hz to
// 4 kHz (±1 dB), the first band 30 dB down is the one from 15 kHz (±1
// kHz), and above 8 kHz each band lies below the one an octave under it.
// The writer measured 1.5 dB at the strongest band above 4.5 kHz, over
// bands of its own, and 30 dB from 16 kHz.
#[test]
fn above_the_transition_the_output_falls_by_its_low_pass_alone() {
    let mut echo = spring(&[]);
    let mut state = 0x2545_F491_u32;
    let count = 1 << 18;
    let noise: Vec<f64> = (0..count)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            (f64::from(state) / f64::from(u32::MAX) - 0.5) * 0.2
        })
        .collect();
    let output = run(&mut echo, &noise);
    // Welch's average of spectra of 4,096 samples, after the first second.
    let size = 4_096;
    let segments: Vec<&[f64]> = output[48_000..].chunks_exact(size).collect();
    let mut power = vec![0.0; size / 2];
    for segment in &segments {
        for (slot, magnitude) in power.iter_mut().zip(analog_support::spectrum(segment)) {
            *slot += magnitude * magnitude / segments.len() as f64;
        }
    }
    let bin_hz = RATE / size as f64;
    let band = |low: f64, high: f64| {
        let bins: Vec<f64> = (0..size / 2)
            .filter(|&bin| (bin as f64 * bin_hz) >= low && (bin as f64 * bin_hz) < high)
            .map(|bin| power[bin])
            .collect();
        bins.iter().sum::<f64>() / bins.len() as f64
    };
    let below = band(100.0, 4_000.0);
    let bands: Vec<(f64, f64)> = (9..48)
        .map(|index| f64::from(index) * 500.0)
        .map(|low| (low, 10.0 * (band(low, low + 500.0) / below).log10()))
        .collect();
    let strongest = bands.iter().map(|&(_, level)| level).fold(f64::NEG_INFINITY, f64::max);
    let first_30_db_down = bands.iter().find(|&&(_, level)| level <= -30.0).map(|&(low, _)| low);
    println!("strongest band above 4.5 kHz {strongest:.2} dB; first band 30 dB down from {first_30_db_down:?} Hz");
    let measured_strongest = -4.25;
    assert!((strongest - measured_strongest).abs() <= 1.0, "the strongest band above 4.5 kHz at {strongest} dB");
    let from = first_30_db_down.expect("some band 30 dB down");
    assert!((14_000.0..=16_000.0).contains(&from), "30 dB down from {from} Hz");
    // Above 8 kHz each band lies below the one an octave under it.
    for &(low, level) in bands.iter().filter(|&&(low, _)| low >= 8_000.0) {
        let octave_under = bands.iter().find(|&&(other, _)| (other - low / 2.0).abs() < 1.0).map(|&(_, level)| level);
        if let Some(under) = octave_under {
            assert!(level < under, "the band from {low} Hz at {level} dB, above the octave under it, {under}");
        }
    }
}

// Verifies DEC-7770, design section 10 ("The spring's loop gain is at most
// 0.9 and its products also round toward zero") and section 11 item 7 for
// the spring: after a sound, at the longest spring and its slowest decay
// (controllers 118 and 117 at 127: 80 ms, 0.9), the effect's samples are
// exactly zero within its tail estimate, and the effect then goes idle,
// within a tape's length more (the tape's idle counter runs while the
// spring rings). Measured through the path, whose samples are 16-bit:
// the kernel's own output does not reach zero, since the spring's output
// low-pass (outside the loop: the engine's two-pole, which rounds down)
// holds a remainder of 4 units of the signal's 8 bits of fraction, a
// 64th of a 16-bit step, for ever after the loop has emptied (measured 5
// December 2026); the path rounds it to 0.
#[test]
fn the_spring_ends_in_exact_silence_and_goes_idle() {
    let mut echo = PathEcho::new(&with(
        &with(&STEADY, &heads([0; 4])),
        &[(SPRING_LEVEL, 127), (SPRING_LENGTH, 127), (SPRING_DECAY, 127)],
    ));
    let sound: Vec<i16> =
        (0..14_400).map(|index| (13_000.0 * (2.0 * PI * 200.0 * f64::from(index) / RATE).sin()) as i16).collect();
    let heard = echo.run(&sound);
    assert!(heard.iter().any(|&sample| sample != 0), "the spring is heard");
    let tail = echo.tail().expect("a tail at a loop gain below one") as usize;
    let tape = Setup { tape: TAPE_DEFAULT }.cells();
    let after = echo.run(&vec![0; tail + tape + 4 * PULLED_BLOCK_SAMPLES]);
    let last = after.iter().rposition(|&sample| sample != 0).expect("the spring rings");
    println!(
        "the last nonzero sample {:.3} s after the sound, the tail {:.3} s",
        last as f64 / RATE,
        tail as f64 / RATE
    );
    assert!(last < tail, "sound at {last}, past the tail {tail}");
    assert!(echo.is_idle(), "not idle a tape's length past its tail");
}

// Verifies DEC-7770, design section 10, and DEC-7769, effects.md section
// 8 item 2 ("every decay ends at exact zero"), in the kernel itself and
// not only through the path's 16-bit samples: after a sound at the
// longest spring and its slowest decay, once the spring has rested, the
// kernel's own output is exactly zero. Before the fix of 5 December 2026
// the spring's output low-pass, outside its loop, kept a remainder of up
// to 4 units of the signal's 8 fraction bits for ever (measured by the
// testing fork); the path rounded it away, so only this test sees it.
#[test]
fn the_springs_own_output_reaches_exact_zero_once_it_rests() {
    let mut echo = spring(&[(SPRING_LENGTH, 127), (SPRING_DECAY, 127)]);
    let sound: Vec<f64> = (0..14_400).map(|index| 0.4 * (2.0 * PI * 200.0 * f64::from(index) / RATE).sin()).collect();
    let heard = run(&mut echo, &sound);
    assert!(heard.iter().any(|&sample| sample != 0.0), "the spring is heard");
    let tail = Kernel::tail(&echo).expect("a tail at a loop gain below one") as usize;
    let tape = Setup { tape: TAPE_DEFAULT }.cells();
    let after = run_silent(&mut echo, tail + tape + 4 * PULLED_BLOCK_SAMPLES);
    let last = after.iter().rposition(|&sample| sample != 0).expect("the spring rings");
    assert!(last < tail, "the kernel's output is {} at sample {last}, past the tail {tail}", after[last]);
}

// Verifies DEC-7770, design section 10 ("idle") and DEC-7769, effects.md
// section 9: through the path, a new echo with its spring at level 0 (the
// default) is idle and stays idle through silence; a sound wakes it; and
// a tape's length after its tail it is idle again.
#[test]
fn a_silent_spring_leaves_the_echo_idle() {
    let mut echo = PathEcho::new(&[]);
    assert!(echo.is_idle(), "a new echo is idle");
    let silence = echo.run(&[0; 10 * PULLED_BLOCK_SAMPLES]);
    assert!(silence.iter().all(|&sample| sample == 0));
    assert!(echo.is_idle(), "silence leaves it idle");
    let _ = echo.run(&[8_000; 4_800]);
    assert!(!echo.is_idle(), "a sound wakes it");
    let tail = echo.tail().expect("a tail at the defaults") as usize;
    let tape = Setup { tape: TAPE_DEFAULT }.cells();
    let _ = echo.run(&vec![0; tail + tape + 4 * PULLED_BLOCK_SAMPLES]);
    assert!(echo.is_idle(), "idle again a tape's length after its tail");
}

// Verifies DEC-7770, design section 9 and the spring's build (engine
// commit aab7fa5d): the spring takes 4,454 words (17,816 bytes) of the
// echo's storage with the feature, one history serving each section's
// input and output (the design's 20,192 bytes kept both), beside the
// tape's coordinate words.
#[test]
fn the_spring_takes_its_words_beside_the_tape() {
    for tape in [0_u8, 7, 32] {
        let setup = Setup { tape };
        let storage = <Echo as Kernel>::storage(&setup);
        assert_eq!(storage.words, setup.blocks() + 4_454, "tape {tape}");
        assert_eq!(storage.cells, setup.cells(), "tape {tape}");
    }
}
