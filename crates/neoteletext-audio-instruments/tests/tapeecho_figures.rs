//! The tape echo against its design's figures for validation (DEC-7770;
//! `~/devel/synthesizer-reference/echo/design.md` section 11, "design"
//! below; TODO-7797, TODO-7019 step 8): head times, the tape equation,
//! wow and flutter, feedback and tone, saturation, self-oscillation and
//! silence. The spring's figures (item 8) are in `tapeecho_spring.rs`.
//!
//! The tests drive the echo as a kernel, from its inputs at their levels
//! to its wet sound, so that a figure measures the echo and not the path;
//! one test runs it through the path to show the path's one pulled block
//! added.
//!
//! Every test here verifies REQ-7815, the effects of the audio profile, as
//! well as the record or figure its own comment names.

// Without the feature there is no echo.
#![cfg(feature = "tapeecho")]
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

use neoteletext_audio_instruments::effects::tapeecho::{
    FEEDBACK, FLUTTER_DEPTH_CONTROLLER, FLUTTER_RATE_CONTROLLER, INERTIA, SATURATION, TONE_CONTROLLER,
    WOW_DEPTH_CONTROLLER, WOW_RATE_CONTROLLER,
};
use neoteletext_audio_instruments::effects::{Kernel, PULLED_BLOCK_SAMPLES};
use tapeecho_support::{
    PathEcho, RATE, STEADY, cents, component, cycle_frequencies, dbfs, echo, frequency_near, heads, peak_near, phases,
    rms, run, run_silent, samples_of, sine, time, with,
};

/// The tape length values (controller 119) of the default 4 s tape and the
/// longest, 16.5 s (design section 6).
const TAPE_DEFAULT: u8 = 7;
const TAPE_LONGEST: u8 = 32;

/// An impulse's height, of full scale: half, inside every stage's range.
const IMPULSE: f64 = 0.5;

// Verifies DEC-7770, design section 11 item 1: with wow and flutter at 0
// and the speed steady, an impulse appears from head k at k ÷ 4 of the
// time, to within one sample, at the shortest time, the default, and
// times needing the longest tape.
#[test]
fn each_head_plays_an_impulse_at_its_quarter_of_the_time_to_a_sample() {
    for (milliseconds, tape) in [
        (20_u16, TAPE_DEFAULT),
        (500, TAPE_DEFAULT),
        (3_999, TAPE_DEFAULT),
        (8_000, TAPE_LONGEST),
        (16_000, TAPE_LONGEST),
    ] {
        let mut echo = echo(tape, &with(&STEADY, &with(&time(milliseconds), &heads([127; 4]))));
        let period = samples_of(f64::from(milliseconds));
        let start = 1_000;
        let mut input = vec![0.0; start + period + 2_000];
        input[start] = IMPULSE;
        let output = run(&mut echo, &input);
        for head in 1..=4_usize {
            let expected = start as f64 + (period * head) as f64 / 4.0;
            let found = peak_near(&output, expected.round() as usize, 200);
            println!("{milliseconds} ms, head {head}: expected {expected:.2}, found {found:.2}");
            assert!((found - expected).abs() <= 1.0, "{milliseconds} ms, head {head}: {found:.2} for {expected:.2}");
        }
    }
}

// Verifies DEC-7770, design section 11 item 1 ("plus the path's one block
// (128 samples)") and DEC-7769, effects.md section 2: through the path,
// whose taps reach the effect one pulled block late, head 4 plays an
// impulse at the time and 128 samples.
#[test]
fn through_the_path_head_4_is_the_time_and_one_pulled_block_late() {
    let milliseconds = 500;
    let start = 1_000;
    let period = samples_of(f64::from(milliseconds));
    let mut input = vec![0i16; start + period + 2_000];
    input[start] = 16_384;
    let output = PathEcho::new(&with(&STEADY, &time(milliseconds))).run(&input);
    let samples: Vec<f64> = output.iter().map(|&sample| f64::from(sample)).collect();
    let expected = (start + period + PULLED_BLOCK_SAMPLES) as f64;
    let found = peak_near(&samples, expected as usize, 300);
    println!("through the path: expected {expected}, found {found:.2}");
    assert!((found - expected).abs() <= 1.0, "{found:.2} for {expected}");
}

/// The tone the tape equation is measured with, and its level.
const TONE_HZ: f64 = 1_000.0;
const TONE_LEVEL: f64 = 0.25;
/// Phase runs of 48 samples: a whole number of cycles of 1 and 2 kHz.
const PHASE_WINDOW: usize = 48;

// Verifies DEC-7770, design section 11 item 2: a steady 1 kHz tone
// recorded at 500 ms, the time set to 250 ms with inertia 0: the played
// tone is 2,000 Hz (±1 cent) from the change until 250 ms after it, then
// 1,000 Hz (±0.1 cent). With inertia 0 the time still moves by a 5 ms
// one-pole (design section 6), so the first 20 ms are left out.
#[test]
fn halving_the_time_doubles_the_pitch_for_a_pass_then_returns_it_exactly() {
    let mut echo = echo(TAPE_DEFAULT, &with(&STEADY, &time(500)));
    let change_at = samples_of(1_500.0);
    let _ = run(&mut echo, &sine(TONE_LEVEL, TONE_HZ, change_at));
    for setting in time(250) {
        let _ = echo.control(setting.0, setting.1);
    }
    let after = sine(TONE_LEVEL, TONE_HZ, samples_of(2_000.0) + change_at);
    let output = run(&mut echo, &after[change_at..]);
    let glide = &output[samples_of(20.0)..samples_of(240.0)];
    let doubled = frequency_near(glide, 2.0 * TONE_HZ, PHASE_WINDOW);
    let settled = &output[samples_of(400.0)..samples_of(2_000.0)];
    let returned = frequency_near(settled, TONE_HZ, PHASE_WINDOW);
    println!(
        "during the pass {doubled:.4} Hz ({:+.3} cent), after it {returned:.6} Hz ({:+.4} cent)",
        cents(doubled / (2.0 * TONE_HZ)),
        cents(returned / TONE_HZ)
    );
    assert!(cents(doubled / (2.0 * TONE_HZ)).abs() <= 1.0, "{doubled} Hz during the pass");
    assert!(cents(returned / TONE_HZ).abs() <= 0.1, "{returned} Hz after it");
}

// Verifies DEC-7770, design section 11 item 2, its second sentence: with
// inertia 1.08 s (the default, controller 115 at 66) the frequency rises
// smoothly and returns to 1,000 Hz (±0.1 cent) once the speed is steady.
// "Smoothly" is held as: no cycle's frequency further from the one before
// than twice the largest step the speed makes. The speed is set once a
// control block of 64 samples (design section 5), and its largest step is
// the first: the time moves 250 ms × (1 - e^(-64 ÷ (1.08 s × 48,000)))
// = 0.309 ms of 500 ms, so the speed, and the pitch while the head plays
// what was recorded at the old speed, rise by 1.07 cents.
#[test]
fn under_inertia_the_pitch_rises_smoothly_and_returns_to_pitch() {
    let mut echo = echo(TAPE_DEFAULT, &with(&with(&STEADY, &time(500)), &[(INERTIA, 66)]));
    let change_at = samples_of(1_500.0);
    let _ = run(&mut echo, &sine(TONE_LEVEL, TONE_HZ, change_at));
    for setting in time(250) {
        let _ = echo.control(setting.0, setting.1);
    }
    let length = samples_of(14_000.0);
    let after = sine(TONE_LEVEL, TONE_HZ, length + change_at);
    let output = run(&mut echo, &after[change_at..]);
    let cycles = cycle_frequencies(&output);
    let highest = cycles.iter().map(|&(_, hertz)| hertz).fold(0.0, f64::max);
    let steepest = cycles.windows(2).map(|pair| cents(pair[1].1 / pair[0].1).abs()).fold(0.0, f64::max);
    let returned = frequency_near(&output[samples_of(12_000.0)..], TONE_HZ, PHASE_WINDOW);
    println!(
        "highest {highest:.2} Hz, steepest step {steepest:.4} cent, after 12 s {returned:.6} Hz ({:+.4} cent)",
        cents(returned / TONE_HZ)
    );
    assert!(highest > 1.1 * TONE_HZ && highest < 2.0 * TONE_HZ, "the pitch rose to {highest} Hz");
    let largest_block_step = cents(500.0 / (500.0 - 250.0 * (1.0 - (-64.0 / (1.08 * RATE)).exp())));
    assert!(steepest < 2.0 * largest_block_step, "a step of {steepest} cent between cycles");
    assert!(cents(returned / TONE_HZ).abs() <= 0.1, "{returned} Hz once steady");
}

/// The tone wow and flutter are measured with (design section 11 item 3:
/// "a 3.15 kHz tone through head 4", Downing and Terjesen's method), here
/// 3 kHz so that a run of 16 samples is one whole cycle.
const PILOT_HZ: f64 = 3_000.0;
/// Samples in one cycle of the pilot.
const PILOT_CYCLE: usize = 16;
/// The time wow and flutter are measured at: the shortest, 20 ms, whose
/// averaging of the speed (below) is the least.
const SHORT_MS: u16 = 20;

/// The delay of head 4 through the tape, in samples, every
/// [`PILOT_CYCLE`] samples, from the phase of the pilot played through the
/// echo for `seconds` with `settings`, less its mean. The first 200 ms are
/// left out.
fn delays(settings: &[(u8, u8)], seconds: f64) -> Vec<f64> {
    let mut echo = echo(TAPE_DEFAULT, &with(&with(&STEADY, &time(SHORT_MS)), settings));
    let count = samples_of(seconds * 1_000.0);
    let output = run(&mut echo, &sine(0.25, PILOT_HZ, count));
    let skip = samples_of(200.0);
    // The output is the pilot `τ` samples late: its phase against the
    // pilot is −ω τ.
    let radians_per_sample = 2.0 * PI * PILOT_HZ / RATE;
    let delays: Vec<f64> =
        phases(&output[skip..], PILOT_HZ, PILOT_CYCLE).iter().map(|phase| -phase / radians_per_sample).collect();
    let mean = delays.iter().sum::<f64>() / delays.len() as f64;
    delays.iter().map(|delay| delay - mean).collect()
}

/// The rate of the delays' runs, in hertz.
const DELAY_RATE: f64 = RATE / PILOT_CYCLE as f64;

/// The speed's modulation at `hz`, demodulated from the delays: its
/// amplitude (a share of the speed) and phase (radians, against
/// `sin(2π hz t)` at the first run). The tape equation (design section 3:
/// `∫ v from t − τ to t = d`) makes a speed `v₀ (1 + m(t))` delay the
/// head by `δ(t) = −∫ m from t − τ₀ to t` samples, τ₀ the time in samples;
/// so a modulation `A sin(ωt + θ)` gives `δ = −A τ₀ sinc(ωτ₀ ÷ 2)
/// sin(ω(t − τ₀ ÷ 2) + θ)`, which this inverts.
fn speed_component(delays: &[f64], hz: f64) -> (f64, f64) {
    let (in_phase, quadrature) = component(delays, hz, DELAY_RATE);
    let held = in_phase.hypot(quadrature);
    let phase = quadrature.atan2(in_phase);
    let time = samples_of(f64::from(SHORT_MS)) as f64;
    let half_turn = PI * hz * time / RATE;
    let sinc = half_turn.sin() / half_turn;
    let amplitude = held / (time * sinc.abs());
    // δ = −A τ₀ sinc sin(ωt − ω τ₀ ÷ 2 + θ): its phase is θ − ωτ₀ ÷ 2, plus a
    // half turn for the sign of −sinc.
    let sign_turn = if sinc > 0.0 { PI } else { 0.0 };
    let theta = phase - sign_turn + 2.0 * half_turn;
    (amplitude, theta.rem_euclid(2.0 * PI))
}

/// Of `rates` near `set` (±4 %), the one where the speed's modulation is
/// strongest, by steps of 0.02 %: the spectrum's peak.
fn strongest_near(delays: &[f64], set: f64) -> f64 {
    (-200..=200)
        .map(|step| set * (1.0 + f64::from(step) * 0.000_2))
        .max_by(|&a, &b| speed_component(delays, a).0.total_cmp(&speed_component(delays, b).0))
        .expect("a range")
}

// Verifies DEC-7770, design section 11 item 3 for flutter, and section 5
// (`flutter = F × (0.85 sin(2π f_f t) + 0.35 sin(4π f_f t + 1.1))`), from
// the speed demodulated through the tape equation, not from the pitch of
// a repeat: the spectrum peaks at the set rate (±1 %), the fundamental is
// 0.85 F and the second harmonic 0.35 F (±10 %), the harmonic 1.1 radians
// on (±0.1), and the deviation's largest excursion is the formula's
// (±10 %). The design's words "a peak of the set depth" are not what its
// own formula gives: that waveform's largest excursion is 1.185 F (on
// its negative side; 0.76 F on its positive), so the test holds the
// formula of section 5, which the build follows.
#[test]
fn flutter_moves_the_speed_by_its_depth_at_its_rate() {
    // (controller 109's value, 110's), the defaults (0.030 % at 11.0 Hz)
    // and the deepest at 4.7 Hz.
    for (depth_value, rate_value) in [(31_u8, 80_u8), (127, 40)] {
        let depth = 0.005 * (f64::from(depth_value) / 127.0).powi(2);
        let rate = 2.0 * 15_f64.powf(f64::from(rate_value) / 127.0);
        let delays = delays(&[(FLUTTER_DEPTH_CONTROLLER, depth_value), (FLUTTER_RATE_CONTROLLER, rate_value)], 12.0);
        let found = strongest_near(&delays, rate);
        let (fundamental, first_phase) = speed_component(&delays, found);
        let (harmonic, second_phase) = speed_component(&delays, 2.0 * found);
        let offset = (second_phase - 2.0 * first_phase).rem_euclid(2.0 * PI);
        // The largest excursion of the demodulated waveform over a cycle.
        let excursion = (0..10_000)
            .map(|step| {
                let angle = 2.0 * PI * f64::from(step) / 10_000.0;
                (fundamental * (angle + first_phase).sin() + harmonic * (2.0 * angle + second_phase).sin()).abs()
            })
            .fold(0.0, f64::max);
        println!(
            "flutter {:.4} % at {rate:.3} Hz: peak at {found:.3} Hz; fundamental {:.4} % ({:.3} F), harmonic {:.4} % \
             ({:.3} F), {offset:.3} rad on; excursion {:.3} F",
            depth * 100.0,
            fundamental * 100.0,
            fundamental / depth,
            harmonic * 100.0,
            harmonic / depth,
            excursion / depth
        );
        assert!((found / rate - 1.0).abs() <= 0.01, "the peak at {found} Hz for {rate} Hz");
        assert!((fundamental / (0.85 * depth) - 1.0).abs() <= 0.1, "fundamental {fundamental} for {depth}");
        assert!((harmonic / (0.35 * depth) - 1.0).abs() <= 0.1, "harmonic {harmonic} for {depth}");
        assert!((offset - 1.1).abs() <= 0.1, "the harmonic {offset} radians on");
        assert!((excursion / (1.185 * depth) - 1.0).abs() <= 0.1, "excursion {excursion} for {depth}");
    }
}

// Verifies DEC-7770, design section 11 item 3 for wow, and section 5
// (`wow = W × (0.7 sin(2π f_w t) + 0.7 n(t))`, `n` noise low-passed at
// `f_w` to a unit sine's variance), from the speed demodulated through
// the tape equation: the spectrum peaks at the set rate (±1 %), its sine
// part is 0.7 W (±10 %), and the deviation as a whole, sine and noise, is
// W in the sense of a sine's peak (√2 times its root mean square, ±10 %).
// At wow's rates the tape's averaging over 20 ms (sinc of 0.99 or more up
// to 2 Hz) leaves the speed `m(t) = −δ(t) ÷ τ₀`. The noise shares the
// sine's band, so the sine part is read over eight minutes: over one the
// noise near the rate read it 13 % high (0.794 W), over eight 2 % (0.716 W
// and 0.710 W, measured 5 December 2026), which is why it runs in a
// release build.
#[test]
#[cfg_attr(debug_assertions, ignore = "it measures eight minutes of wow: run it with --release")]
fn wow_moves_the_speed_by_its_depth_at_its_rate() {
    // (controller 107's value, 108's): 0.51 % at the default 0.89 Hz, and
    // the default 0.097 % at 1.92 Hz.
    for (depth_value, rate_value) in [(64_u8, 71_u8), (28, 96)] {
        let depth = 0.02 * (f64::from(depth_value) / 127.0).powi(2);
        let rate = 0.1 * 50_f64.powf(f64::from(rate_value) / 127.0);
        let delays = delays(&[(WOW_DEPTH_CONTROLLER, depth_value), (WOW_RATE_CONTROLLER, rate_value)], 480.0);
        let found = strongest_near(&delays, rate);
        let (sine_part, _) = speed_component(&delays, found);
        let time = samples_of(f64::from(SHORT_MS)) as f64;
        let speed: Vec<f64> = delays.iter().map(|delay| -delay / time).collect();
        let whole = 2_f64.sqrt() * rms(&speed);
        println!(
            "wow {:.4} % at {rate:.3} Hz: peak at {found:.3} Hz; sine part {:.4} % ({:.3} W), whole {:.4} % ({:.3} W)",
            depth * 100.0,
            sine_part * 100.0,
            sine_part / depth,
            whole * 100.0,
            whole / depth
        );
        assert!((found / rate - 1.0).abs() <= 0.01, "the peak at {found} Hz for {rate} Hz");
        assert!((sine_part / (0.7 * depth) - 1.0).abs() <= 0.1, "sine part {sine_part} for {depth}");
        assert!((whole / depth - 1.0).abs() <= 0.1, "whole {whole} for {depth}");
    }
}

/// The level of `samples` in a run of `length` from `first`, root mean
/// square.
fn level_at(samples: &[f64], first: usize, length: usize) -> f64 {
    rms(&samples[first..first + length])
}

// Verifies DEC-7770, design section 11 item 4: at 1 kHz with tone 16 kHz
// and low cut 20 Hz, drive 1 and a −30 dBFS input, successive repeats fall
// by 20 log10(feedback) (±0.3 dB).
#[test]
fn each_repeat_falls_by_the_feedback() {
    let period = samples_of(500.0);
    let burst = samples_of(100.0);
    let measured = samples_of(80.0);
    let input_level = 10_f64.powf(-30.0 / 20.0) * 2_f64.sqrt();
    for feedback in [20_u8, 40, 80, 100] {
        let mut echo = echo(TAPE_DEFAULT, &with(&STEADY, &with(&time(500), &[(FEEDBACK, feedback)])));
        let mut input = sine(input_level, TONE_HZ, burst);
        input.resize(period * 5 + burst, 0.0);
        let output = run(&mut echo, &input);
        let wanted = 20.0 * (f64::from(feedback) / 100.0).log10();
        let repeats: Vec<f64> = (1..=4).map(|repeat| level_at(&output, repeat * period + 10 * 48, measured)).collect();
        for (index, pair) in repeats.windows(2).enumerate() {
            let fall = dbfs(pair[1] / pair[0]);
            println!("feedback {feedback} %: a repeat {fall:.3} dB from the last (wanted {wanted:.3})");
            // At 20 % the fourth repeat is 72 dB below the input, 102 dB
            // below full scale, among the tape's 16-bit steps (measured
            // −14.36 dB for −13.98): only the first two falls are held
            // there.
            if feedback > 20 || index < 2 {
                assert!((fall - wanted).abs() <= 0.3, "feedback {feedback}: {fall} dB for {wanted}");
            }
        }
    }
}

/// The gain of one pass through the tape at `hz` with `settings`, measured
/// on a sine at −20 dBFS through head 4 at 20 ms.
fn pass_gain(settings: &[(u8, u8)], hz: f64) -> f64 {
    let level = 0.1;
    let mut echo = echo(TAPE_DEFAULT, &with(&with(&STEADY, &time(20)), settings));
    let length = samples_of(200.0);
    let output = run(&mut echo, &sine(level, hz, length));
    let steady = &output[samples_of(100.0)..];
    analog_support::amplitude(steady, hz / RATE) / level
}

// Verifies DEC-7770, design section 11 item 4, its second sentence: the
// tone filter's response is −3 dB at its frequency (±3 %), at the lowest,
// the default and the highest tone (controller 111 at 0, 74 and 127;
// 1.5 kHz × (32 ÷ 3)^(v ÷ 127), section 6), against its gain at 200 Hz.
#[test]
fn the_tone_is_3_db_down_at_its_frequency() {
    for value in [0_u8, 74, 127] {
        let wanted = 1_500.0 * (32.0_f64 / 3.0).powf(f64::from(value) / 127.0);
        let settings = [(TONE_CONTROLLER, value)];
        let reference = pass_gain(&settings, 200.0);
        let (mut low, mut high) = (0.5 * wanted, 1.5 * wanted.min(15_000.0));
        for _ in 0..14 {
            let middle = f64::midpoint(low, high);
            if dbfs(pass_gain(&settings, middle) / reference) > -3.0103 {
                low = middle;
            } else {
                high = middle;
            }
        }
        let found = f64::midpoint(low, high);
        println!(
            "tone {value}: −3 dB at {found:.1} Hz, wanted {wanted:.1} Hz ({:+.2} %)",
            100.0 * (found / wanted - 1.0)
        );
        assert!((found / wanted - 1.0).abs() <= 0.03, "tone {value}: {found} Hz for {wanted}");
    }
}

/// The drive at controller 113's value `value`: 16^(v ÷ 127) (design
/// section 6).
fn drive_of(value: u8) -> f64 {
    16_f64.powf(f64::from(value) / 127.0)
}

/// The amplitude of harmonic `harmonic` of `tanh(d x) ÷ d` for `x` a sine
/// of `amplitude`, in floating point.
fn tanh_harmonic(drive: f64, amplitude: f64, harmonic: u32) -> f64 {
    let steps = 100_000;
    let sum: f64 = (0..steps)
        .map(|step| {
            let angle = 2.0 * PI * f64::from(step) / f64::from(steps);
            (drive * amplitude * angle.sin()).tanh() / drive * (f64::from(harmonic) * angle).sin()
        })
        .sum();
    2.0 * sum / f64::from(steps)
}

// Verifies DEC-7770, design section 11 item 5: a 1 kHz sine at −12 dBFS
// recorded once at drive 2 (controller 113 at 32: 16^(32 ÷ 127) = 2.011):
// its level and its third harmonic match `tanh(d x) ÷ d` computed in
// floating point (±0.3 dB).
#[test]
fn saturation_is_the_tanh_curve() {
    let drive = drive_of(32);
    let amplitude = 10_f64.powf(-12.0 / 20.0);
    let mut echo = echo(TAPE_DEFAULT, &with(&STEADY, &with(&time(20), &[(SATURATION, 32)])));
    let output = run(&mut echo, &sine(amplitude, TONE_HZ, samples_of(300.0)));
    // A whole number of cycles of the steady part.
    let steady = &output[samples_of(100.0)..samples_of(300.0)];
    let fundamental = {
        let (a, b) = component(steady, TONE_HZ, RATE);
        a.hypot(b)
    };
    let third = {
        let (a, b) = component(steady, 3.0 * TONE_HZ, RATE);
        a.hypot(b)
    };
    let wanted_fundamental = tanh_harmonic(drive, amplitude, 1);
    let wanted_third = tanh_harmonic(drive, amplitude, 3);
    println!(
        "fundamental {:.3} dBFS (tanh {:.3}), third harmonic {:.3} dB (tanh {:.3})",
        dbfs(fundamental),
        dbfs(wanted_fundamental),
        dbfs(third / fundamental),
        dbfs(wanted_third / wanted_fundamental)
    );
    assert!(dbfs(fundamental / wanted_fundamental).abs() <= 0.3, "fundamental {fundamental}");
    assert!(dbfs(third / wanted_third).abs() <= 0.3, "third harmonic {third}");
}

// Verifies DEC-7770, design section 11 item 5, its last clause: aliased
// products are more than 70 dB below the sound. A tone whose harmonics'
// folds about the rates fall between its harmonics (1,031 Hz: no multiple
// of it is a multiple of 1 kHz below 72 kHz) at −12 dBFS and drive 2: the
// strongest component that is not a harmonic, against the fundamental.
#[test]
fn saturation_folds_nothing_within_70_db() {
    let hz = 1_031.0;
    let amplitude = 10_f64.powf(-12.0 / 20.0);
    let mut echo = echo(TAPE_DEFAULT, &with(&STEADY, &with(&time(20), &[(SATURATION, 32)])));
    let count = 1 << 16;
    let output = run(&mut echo, &sine(amplitude, hz, count + samples_of(100.0)));
    let spectrum = analog_support::spectrum(&output[samples_of(100.0)..]);
    let bin_hz = RATE / count as f64;
    let fundamental = spectrum[(hz / bin_hz).round() as usize];
    // Bins within 8 of a harmonic below the Nyquist frequency are the
    // harmonic's (the window's main lobe is four bins wide each way), and
    // the lowest 20 Hz the low cut's.
    let harmonic_near = |bin: usize| {
        let at = bin as f64 * bin_hz;
        let nearest = (at / hz).round() * hz;
        nearest >= hz && (at - nearest).abs() <= 8.0 * bin_hz
    };
    let strongest = (1..count / 2)
        .filter(|&bin| bin as f64 * bin_hz > 20.0 && !harmonic_near(bin))
        .map(|bin| spectrum[bin])
        .fold(0.0, f64::max);
    println!("the strongest component not a harmonic: {:.1} dB below the fundamental", -dbfs(strongest / fundamental));
    assert!(dbfs(strongest / fundamental) < -70.0, "{} dB", dbfs(strongest / fundamental));
}

// Verifies DEC-7770, design section 11 item 6: at feedback 110 % and drive
// 2 the loop's output settles at about −10 dBFS for a tone the loop's
// filters pass at unity (the design's describing function: amplitude
// 0.32, −9.9 dBFS; held here to ±1 dB), and never reaches full scale; and
// at the most feedback, 120 %, at every drive, the loop stays below full
// scale (design section 4 item 2).
#[test]
fn past_unity_feedback_the_loop_settles_below_full_scale() {
    let period = samples_of(100.0);
    for (feedback, drive_value) in [(110_u8, 32_u8), (120, 0), (120, 32), (120, 127)] {
        let mut echo =
            echo(TAPE_DEFAULT, &with(&STEADY, &with(&time(100), &[(FEEDBACK, feedback), (SATURATION, drive_value)])));
        let mut input = sine(0.03, TONE_HZ, period);
        input.resize(samples_of(12_000.0), 0.0);
        let output = run(&mut echo, &input);
        let highest = output.iter().fold(0.0_f64, |most, sample| most.max(sample.abs()));
        let settled = output[samples_of(10_000.0)..].iter().fold(0.0_f64, |most, sample| most.max(sample.abs()));
        println!(
            "feedback {feedback} %, drive {:.2}: settled peak {:.2} dBFS, highest {:.3} dBFS",
            drive_of(drive_value),
            dbfs(settled),
            dbfs(highest)
        );
        assert!(highest < 1.0, "feedback {feedback}, drive {drive_value}: {highest} of full scale");
        if feedback == 110 {
            assert!((dbfs(settled) + 9.9).abs() <= 1.0, "settled at {} dBFS", dbfs(settled));
        }
    }
}

// Verifies DEC-7770, design section 11 item 7 and section 10: at the
// defaults (feedback 40 %, 500 ms, drive 2, tone 6 kHz, wow and flutter),
// once the input stops the output is exactly zero within item 10's
// formula, time × ln(2²³) ÷ ln(1 ÷ feedback) (8.70 s), and the kernel is
// idle a tape's length after its last sound; its tail estimate is no
// shorter than the silence took.
#[test]
fn a_stopped_input_ends_in_exact_silence_and_then_idle() {
    let mut first = echo(TAPE_DEFAULT, &[]);
    let _ = run(&mut first, &sine(0.5, 440.0, samples_of(300.0)));
    let tail = first.tail().expect("a tail below unity feedback");
    let after = run_silent(&mut first, samples_of(20_000.0));
    let last = after.iter().rposition(|&sample| sample != 0).expect("the echo repeats");
    let formula = samples_of(500.0 * (2_f64.powi(23)).ln() / (1.0_f64 / 0.4).ln());
    println!(
        "last nonzero sample {:.3} s after the input, formula {:.3} s, tail estimate {:.3} s",
        last as f64 / RATE,
        formula as f64 / RATE,
        f64::from(tail) / RATE
    );
    assert!(last < formula, "the last sound {last} samples after, beyond {formula}");
    assert!(last < tail as usize, "the tail {tail} is shorter than the sound, {last}");

    // Idle once a tape's length has passed with nothing written: at most
    // a tape length (and its block) after the last sound heard.
    let mut second = echo(TAPE_DEFAULT, &[]);
    let _ = run(&mut second, &sine(0.5, 440.0, samples_of(300.0)));
    let tape = neoteletext_audio_instruments::effects::tapeecho::Setup { tape: TAPE_DEFAULT }.cells();
    let mut idle_at = None;
    for block in 0..(samples_of(20_000.0) / PULLED_BLOCK_SAMPLES) {
        let _ = run_silent(&mut second, PULLED_BLOCK_SAMPLES);
        if second.is_idle() {
            idle_at = Some((block + 1) * PULLED_BLOCK_SAMPLES);
            break;
        }
    }
    let idle_at = idle_at.expect("the echo goes idle");
    println!("idle {:.3} s after the input", idle_at as f64 / RATE);
    assert!(idle_at > last, "idle at {idle_at} before its last sound at {last}");
    assert!(idle_at <= last + tape + 2 * PULLED_BLOCK_SAMPLES, "idle at {idle_at}, its last sound at {last}");
}
