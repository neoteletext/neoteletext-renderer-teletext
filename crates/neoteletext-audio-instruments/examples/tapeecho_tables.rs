//! Writes `src/effects/tapeecho/tables.rs`, the tape echo's tables
//! (DEC-7770), to standard output:
//!
//! `cargo run -p neoteletext-audio-instruments --features tapeecho --example tapeecho_tables > crates/neoteletext-audio-instruments/src/effects/tapeecho/tables.rs`
//!
//! The tables are the record path's saturation curve, `tanh` over four
//! full scales either way in 1,025 points (`~/devel/synthesizer-reference/echo/design.md`
//! section 4 item 2), and each control's law of section 6 evaluated at
//! every controller value, in the units the kernel works in: frequency
//! steps, gains in fixed point, and the one-pole coefficients of the
//! time's inertia and of the 5 ms smoothing of section 6's last paragraph.
//! Everything that needs an exponential, a logarithm or a square root is
//! computed here, so that the kernel has none.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a table generator working in f64 on small integers"
)]

use std::fmt::Write as _;

/// The analogue blocks' table generator, for its half-band design.
#[path = "analog_tables.rs"]
#[allow(dead_code, reason = "only the half-band design is used here")]
mod analog_tables;

use core::f64::consts::{PI, SQRT_2};

/// The output rate, in hertz: the crate's `SAMPLE_RATE`.
const SAMPLE_RATE: f64 = 48_000.0;
/// Samples between two settings of the speed and the smoothed controls
/// (design section 5: "once every 64 samples").
const CONTROL_SAMPLES: f64 = 64.0;

/// Points of the saturation curve per full scale of its argument, as a
/// shift: 1,025 points over eight full scales (design section 4 item 2).
const TANH_STEPS_SHIFT: u32 = 7;
/// The curve's argument runs over this many full scales either way.
const TANH_RANGE: u32 = 4;
/// The curve's unity: Q30.
const TANH_ONE: f64 = (1u64 << 30) as f64;

/// The controller values of a law.
const VALUES: usize = 128;
/// A controller's largest value.
const TOP: f64 = 127.0;

/// Q31 and Q30, Q26 and Q24 unity.
const Q31: f64 = (1u64 << 31) as f64;
const Q30: f64 = (1u64 << 30) as f64;
const Q26: f64 = (1u64 << 26) as f64;
/// Q29 unity: the tone's integrator gain reaches 1.73.
const Q29: f64 = (1u64 << 29) as f64;
const Q24: f64 = (1u64 << 24) as f64;
/// A frequency step's unity: a whole cycle (`analog::frequency`).
const CYCLE: f64 = 4_294_967_296.0;

/// The record path's half-band filters: the farthest tap from the centre,
/// and the design attenuation in decibels. Flat to 16 kHz, the loop's
/// highest tone, within 0.0003 dB, and 89 dB down from 32 kHz, which is
/// what a doubling or a halving of 48 kHz folds onto 0 to 16 kHz; 0.5 dB
/// down at 20 kHz.
const HALF_BAND_REACH: usize = 17;
const HALF_BAND_ATTENUATION_DB: f64 = 90.0;

/// The design's laws (section 6).
const WOW_RATE_LOWEST_HZ: f64 = 0.1;
const WOW_RATE_SPAN: f64 = 50.0;
const WOW_DEPTH_MOST: f64 = 0.02;
const FLUTTER_RATE_LOWEST_HZ: f64 = 2.0;
const FLUTTER_RATE_SPAN: f64 = 15.0;
const FLUTTER_DEPTH_MOST: f64 = 0.005;
const TONE_LOWEST_HZ: f64 = 1_500.0;
const TONE_SPAN: f64 = 32.0 / 3.0;
const LOW_CUT_LOWEST_HZ: f64 = 20.0;
const LOW_CUT_SPAN: f64 = 25.0;
const DRIVE_SPAN: f64 = 16.0;
const HISS_QUIETEST_DB: f64 = -90.0;
const HISS_SPAN_DB: f64 = 50.0;
const INERTIA_LONGEST_S: f64 = 4.0;
const LENGTHENING_FACTOR: f64 = 1.77;
/// The spring's laws (design section 6, controllers 117 and 118), the
/// sections that set its loop's delay, and its DC block (section 8).
const SPRING_DECAY_LEAST: f64 = 0.4;
const SPRING_DECAY_SPAN: f64 = 0.5;
const SPRING_LENGTH_SHORTEST_MS: f64 = 30.0;
const SPRING_LENGTH_SPAN_MS: f64 = 50.0;
const SPRING_SECTIONS: f64 = 100.0;
const SPRING_STRETCH: f64 = 6.0;
const SPRING_ALLPASS: f64 = 0.62;
const SPRING_DC_HZ: f64 = 40.0;
/// Q28 and Q16 unity.
const Q28: f64 = (1u64 << 28) as f64;
const Q16: f64 = (1u64 << 16) as f64;

/// The second harmonic's phase in the flutter, radians (design section 5).
const FLUTTER_HARMONIC_RADIANS: f64 = 1.1;
/// The shortest time constant of a smoothed control, seconds: section 6's
/// "a one-pole of 5 ms", which is also the time's with inertia 0.
const SMOOTHING_S: f64 = 0.005;

/// The variance of `Noise::tick_level` shifted to Q28, uniform from -1 to
/// 1, in units of one.
const UNIFORM_VARIANCE: f64 = 1.0 / 3.0;
/// The variance of a sine of peak one.
const UNIT_SINE_VARIANCE: f64 = 0.5;
/// The relative energy left in a filter's impulse response at which the
/// sum of its squares is taken as complete.
const IMPULSE_TAIL: f64 = 1.0e-15;

/// The share of the controller's range: v / 127.
fn share(value: usize) -> f64 {
    value as f64 / TOP
}

/// A frequency in hertz as a step at `rate`.
fn step(hertz: f64, rate: f64) -> u32 {
    (hertz / rate * CYCLE).round() as u32
}

/// A value in fixed point of unity `one`, held to the word.
fn fixed(value: f64, one: f64) -> u32 {
    (value * one).round().min(f64::from(u32::MAX)) as u32
}

/// The sum of the squares of the impulse response of the trapezoidal
/// state-variable low-pass (`analog::filter::StateVariable`, Zavalishin's
/// "The Art of VA Filter Design" rev. 2.1.2 equation 4.14) at a cutoff of
/// `hertz` at `rate` and a damping 2R of the square root of two: the
/// share of white noise's variance it passes.
fn noise_share(hertz: f64, rate: f64) -> f64 {
    let gain = (PI * hertz / rate).tan();
    let damping = SQRT_2;
    let solution = 1.0 / (1.0 + damping * gain + gain * gain);
    let (mut first, mut second) = (0.0f64, 0.0f64);
    let mut total = 0.0f64;
    let mut input = 1.0f64;
    let mut sample = 0u64;
    loop {
        let high = (input - damping * first - gain * first - second) * solution;
        let band = gain * high + first;
        let low = gain * band + second;
        first += 2.0 * gain * high;
        second += 2.0 * gain * band;
        input = 0.0;
        total += low * low;
        sample += 1;
        // The response is a decaying oscillation; once a long stretch adds
        // nothing measurable, the sum is complete.
        if sample > 1_000 && low * low < IMPULSE_TAIL * total && (first * first + second * second) < IMPULSE_TAIL {
            break;
        }
    }
    total
}

/// The tone's integrator gain, tan(π f ÷ the output rate), at controller
/// value `value`.
fn tone_gain(value: usize) -> f64 {
    (PI * TONE_LOWEST_HZ * TONE_SPAN.powf(share(value)) / SAMPLE_RATE).tan()
}

/// One table of a law, one entry per controller value.
fn law(of: impl Fn(usize) -> u32) -> Vec<u32> {
    (0..VALUES).map(of).collect()
}

/// A number with its thousands separated as rustfmt leaves them.
fn separated(value: i64) -> String {
    let digits = value.unsigned_abs().to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push('_');
        }
        out.push(digit);
    }
    if value < 0 { format!("-{out}") } else { out }
}

/// A table's entries, `to_a_line` to a line.
fn numbers<T: Copy + Into<i64>>(out: &mut String, values: &[T], to_a_line: usize) {
    for row in values.chunks(to_a_line) {
        let line: Vec<String> = row.iter().map(|&value| separated(value.into())).collect();
        writeln!(out, "    {},", line.join(", ")).expect("a string takes text");
    }
}

/// A law's table with its documentation.
fn table(out: &mut String, name: &str, documentation: &str, values: &[u32]) {
    writeln!(out).expect("a string takes text");
    for line in documentation.lines() {
        writeln!(out, "///{}{line}", if line.is_empty() { "" } else { " " }).expect("a string takes text");
    }
    writeln!(out, "#[rustfmt::skip]").expect("a string takes text");
    writeln!(out, "pub const {name}: [u32; {}] = [", values.len()).expect("a string takes text");
    numbers(out, values, 8);
    writeln!(out, "];").expect("a string takes text");
}

fn main() {
    let control_rate = SAMPLE_RATE / CONTROL_SAMPLES;
    let tick = CONTROL_SAMPLES / SAMPLE_RATE;
    let mut out = String::new();
    out.push_str(
        "//! The tape echo's tables (DEC-7770), written by `examples/tapeecho_tables.rs`:\n\
         //! do not edit.\n\
         //!\n\
         //! Source: `~/devel/synthesizer-reference/echo/design.md`, the section each\n\
         //! table names; every exponential, logarithm and square root of its laws is\n\
         //! taken by the generator in f64, so that the kernel has none.\n",
    );

    writeln!(
        out,
        "\n/// The rate the speed and the smoothed controls are set at, in hertz:\n\
         /// the output rate over 64 (design section 5).\n\
         pub const CONTROL_RATE: u32 = {};",
        separated(control_rate as i64)
    )
    .expect("a string takes text");

    curve(&mut out);
    let half_band = analog_tables::half_band(HALF_BAND_REACH, HALF_BAND_ATTENUATION_DB);
    writeln!(
        out,
        "\n/// The record path's half-band low-pass at twice the output rate: the\n\
         /// taps 1, 3, 5 ... {HALF_BAND_REACH} samples from the centre, in Q32; the centre tap is a\n\
         /// half and the even ones are zero. Kaiser's window for {HALF_BAND_ATTENUATION_DB} dB over a sinc\n\
         /// cutting at a quarter of the rate (`examples/analog_tables.rs`'s design):\n\
         /// flat to 16 kHz, the loop's highest tone, within 0.0003 dB, 0.5 dB down\n\
         /// at 20 kHz, and 89 dB down from 32 kHz, which is what doubling or\n\
         /// halving the output rate folds onto 0 to 16 kHz.\n\
         ///\n\
         /// Source: design section 4 item 2 (\"a half-band interpolator, the curve,\n\
         /// a half-band decimator\"); the length is an own choice, the shortest\n\
         /// whose folding is 70 dB down (design section 11 item 5) with a margin,\n\
         /// since the analogue blocks' sharp filter, flat to 20 kHz, costs more\n\
         /// than twice as much and the tone never passes above 16 kHz.\n\
         #[rustfmt::skip]\n\
         pub const HALF_BAND: [i32; {}] = [",
        half_band.len()
    )
    .expect("a string takes text");
    numbers(&mut out, &half_band, 8);
    writeln!(out, "];").expect("a string takes text");
    motion_laws(&mut out, control_rate);
    loop_laws(&mut out, tick);
    spring_laws(&mut out);
    print!("{out}");
}

/// The saturation curve.
fn curve(out: &mut String) {
    let steps = 1usize << TANH_STEPS_SHIFT;
    let points = 2 * TANH_RANGE as usize * steps + 1;
    let points_of: Vec<i32> = (0..points)
        .map(|index| {
            let argument = (index as f64 - (TANH_RANGE as usize * steps) as f64) / steps as f64;
            (argument.tanh() * TANH_ONE).round() as i32
        })
        .collect();
    writeln!(
        out,
        "\n/// Points of [`TANH`] per full scale of its argument, as a shift.\n\
         pub const TANH_STEPS_SHIFT: u32 = {TANH_STEPS_SHIFT};\n\
         /// [`TANH`]'s argument runs from minus this many full scales to as many.\n\
         pub const TANH_RANGE: u32 = {TANH_RANGE};\n\
         /// `tanh(x)` in Q30 for x from -4 to 4 at every 1 / 128: the record\n\
         /// path's saturation curve, read with a straight line between points.\n\
         /// It is odd, `TANH[1024 - i] = -TANH[i]`, and rises all the way.\n\
         ///\n\
         /// Source: design section 4 item 2 (\"a table of `tanh` over ±4 in 1,025\n\
         /// points, interpolated linearly\"); Downing and Terjesen section 4 and\n\
         /// Chowdhury DAFx-19 section 3.2 for a static sigmoid curve.\n\
         #[rustfmt::skip]\n\
         pub const TANH: [i32; {points}] = ["
    )
    .expect("a string takes text");
    numbers(out, &points_of, 8);
    writeln!(out, "];").expect("a string takes text");
}

/// The laws of the wow and the flutter.
fn motion_laws(out: &mut String, control_rate: f64) {
    table(
        out,
        "WOW_RATE",
        "The wow's rate as a frequency step at [`CONTROL_RATE`]: 0.1 Hz × 50^(v ÷\n127), 0.1 to 5 Hz.\n\nSource: design section 6, controller 108.",
        &law(|value| step(WOW_RATE_LOWEST_HZ * WOW_RATE_SPAN.powf(share(value)), control_rate)),
    );
    table(
        out,
        "WOW_NOISE_GAIN",
        "The gain, Q24, that gives the wow's noise, uniform from -1 to 1 through\n\
         the two-pole low-pass at the wow's rate (damping the square root of\n\
         two, at [`CONTROL_RATE`]), the variance of a sine of peak one: for each\n\
         rate of [`WOW_RATE`], the square root of 0.5 over a third of the sum of\n\
         the squares of the filter's impulse response.\n\n\
         Source: design section 5 (\"`n` white noise through a two-pole low-pass at\n\
         `f_w` scaled to the variance of a unit sine\").",
        &law(|value| {
            let hertz = WOW_RATE_LOWEST_HZ * WOW_RATE_SPAN.powf(share(value));
            fixed((UNIT_SINE_VARIANCE / (UNIFORM_VARIANCE * noise_share(hertz, control_rate))).sqrt(), Q24)
        }),
    );
    table(
        out,
        "WOW_DEPTH",
        "The wow's depth W, Q31 of the speed: 2.0 % × (v ÷ 127)².\n\nSource: design section 6, controller 107.",
        &law(|value| fixed(WOW_DEPTH_MOST * share(value).powi(2), Q31)),
    );
    table(
        out,
        "FLUTTER_RATE",
        "The flutter's rate as a frequency step at [`CONTROL_RATE`]: 2 Hz × 15^(v ÷\n127), 2 to 30 Hz.\n\nSource: design section 6, controller 110.",
        &law(|value| step(FLUTTER_RATE_LOWEST_HZ * FLUTTER_RATE_SPAN.powf(share(value)), control_rate)),
    );
    table(
        out,
        "FLUTTER_DEPTH",
        "The flutter's depth F, Q31 of the speed: 0.5 % × (v ÷ 127)².\n\nSource: design section 6, controller 109.",
        &law(|value| fixed(FLUTTER_DEPTH_MOST * share(value).powi(2), Q31)),
    );
    writeln!(
        out,
        "\n/// The phase of the flutter's second harmonic, 1.1 radians, in units of\n\
         /// 2⁻³² cycle.\n\
         ///\n\
         /// Source: design section 5 (`0.35 sin(4π f_f t + 1.1)`).\n\
         pub const FLUTTER_HARMONIC_PHASE: u32 = {};",
        separated(i64::from(step(FLUTTER_HARMONIC_RADIANS / (2.0 * PI), 1.0)))
    )
    .expect("a string takes text");
}

/// A table that only the spring uses.
fn spring_table(out: &mut String, name: &str, documentation: &str, values: &[u32]) {
    let mut text = String::new();
    table(&mut text, name, documentation, values);
    out.push_str(&text.replacen("#[rustfmt::skip]", "#[cfg(feature = \"spring\")]\n#[rustfmt::skip]", 1));
}

/// The spring's laws and its DC block's pole.
fn spring_laws(out: &mut String) {
    // The cascade's group delay at the lowest frequencies, in samples:
    // K (1 - a) ÷ (1 + a) a section.
    let cascade = SPRING_SECTIONS * SPRING_STRETCH * (1.0 - SPRING_ALLPASS) / (1.0 + SPRING_ALLPASS);
    spring_table(
        out,
        "SPRING_DELAY",
        "The spring loop's delay in samples, Q16: the spring length, 30 + 50 v ÷\n\
         127 ms, less its cascade's delay at the lowest frequencies, 100 × 6 ×\n\
         (1 - 0.62) ÷ (1 + 0.62) = 140.7 samples, so that the low frequencies\n\
         repeat at the spring length.\n\n\
         Source: design section 6, controller 118, and section 8.",
        &law(|value| {
            let milliseconds = SPRING_LENGTH_SHORTEST_MS + SPRING_LENGTH_SPAN_MS * share(value);
            fixed(milliseconds * SAMPLE_RATE / 1_000.0 - cascade, Q16)
        }),
    );
    spring_table(
        out,
        "SPRING_DECAY",
        "The spring loop's gain's magnitude, Q28 (the gain is negative): 0.4 +\n\
         0.5 v ÷ 127, 0.4 to 0.9.\n\n\
         Source: design section 6, controller 117.",
        &law(|value| fixed(SPRING_DECAY_LEAST + SPRING_DECAY_SPAN * share(value), Q28)),
    );
    writeln!(
        out,
        "\n/// The pole r of the spring loop's DC block, (1 - z^-1) ÷ (1 - r z^-1),\n\
         /// in Q28: e^(-2π 40 ÷ 48,000), a cut at 40 Hz.\n\
         ///\n\
         /// Source: design section 8 (\"a 40 Hz DC block (their `H_dc`)\"); Gamper,\n\
         /// Parker and Välimäki, section 2.\n\
         #[cfg(feature = \"spring\")]\n\
         pub const SPRING_DC_POLE: i32 = {};",
        separated(i64::from(fixed((-2.0 * PI * SPRING_DC_HZ / SAMPLE_RATE).exp(), Q28)))
    )
    .expect("a string takes text");
}

/// The laws of the loop's filters, its saturation and hiss, and the
/// one-pole coefficients of the inertia and the smoothing.
fn loop_laws(out: &mut String, tick: f64) {
    table(
        out,
        "TONE_GAIN",
        "The loop's tone, its two-pole low-pass at the output rate, 1.5 kHz × (32\n\
         ÷ 3)^(v ÷ 127), 1.5 to 16 kHz, as its trapezoidal integrators' gain g =\n\
         tan(π f ÷ 48,000) in Q29 (Zavalishin, \"The Art of VA Filter Design\" rev.\n\
         2.1.2, equation 3.13).\n\n\
         Source: design section 6, controller 111.",
        &law(|value| fixed(tone_gain(value), Q29)),
    );
    table(
        out,
        "TONE_SOLUTION",
        "For each [`TONE_GAIN`], 1 ÷ (1 + √2 g + g²) in Q31: what solves the\n\
         two-pole's loop with no delay in it for its high-pass output, at the\n\
         damping of no peak (Zavalishin equation 4.14, as\n\
         `analog::filter::StateVariable`).\n\n\
         Source: design section 4 item 4.",
        &law(|value| {
            let gain = tone_gain(value);
            fixed(1.0 / (1.0 + SQRT_2 * gain + gain * gain), Q31)
        }),
    );
    table(
        out,
        "LOW_CUT",
        "The loop's low cut, its one-pole high-pass, as a frequency step at the\n\
         output rate: 20 Hz × 25^(v ÷ 127), 20 to 500 Hz.\n\n\
         Source: design section 6, controller 112.",
        &law(|value| step(LOW_CUT_LOWEST_HZ * LOW_CUT_SPAN.powf(share(value)), SAMPLE_RATE)),
    );
    table(
        out,
        "DRIVE",
        "The saturation's drive d, Q26: 16^(v ÷ 127), 1 to 16.\n\nSource: design section 6, controller 113.",
        &law(|value| fixed(DRIVE_SPAN.powf(share(value)), Q26)),
    );
    table(
        out,
        "INVERSE_DRIVE",
        "The reciprocal of [`DRIVE`], Q30: the saturation's ceiling, 1 ÷ d of full\nscale.\n\n\
         Source: design section 4 item 2 (`tanh(d·x) ÷ d`).",
        &law(|value| fixed(DRIVE_SPAN.powf(-share(value)), Q30)),
    );
    table(
        out,
        "HISS",
        "The hiss's gain, Q31, on the analogue blocks' white noise (uniform\n\
         between -2²⁴ and 2²⁴, `analog::oscillator::Noise::tick`): none at 0;\n\
         otherwise the gain that gives the noise the RMS level of a sine whose\n\
         peak is -90 + 50 (v - 1) ÷ 126 dB of full scale (AES17's dBFS, 0 dBFS\n\
         being a full-scale sine's RMS): 10^(dB ÷ 20) × √3 ÷ (2 √2), since the\n\
         uniform noise's RMS is 2²⁴ ÷ √3 and full scale 2²³.\n\n\
         Source: design section 6, controller 114; the reference level is an\n\
         own choice (AES17's), since the design names none.",
        &law(|value| {
            if value == 0 {
                0
            } else {
                let decibels = HISS_QUIETEST_DB + HISS_SPAN_DB * (value as f64 - 1.0) / (TOP - 1.0);
                fixed(10f64.powf(decibels / 20.0) * 3f64.sqrt() / (2.0 * SQRT_2), Q31)
            }
        }),
    );
    let one_pole = |seconds: f64| fixed(1.0 - (-tick / seconds.max(SMOOTHING_S)).exp(), Q31);
    table(
        out,
        "INERTIA_SHORTENING",
        "The time's one-pole coefficient, Q31, for each step of [`CONTROL_RATE`]\n\
         while the time shortens: 1 - e^(-T ÷ τ) for T = 64 samples and τ = 4 s ×\n\
         (v ÷ 127)², held to at least 5 ms.\n\n\
         Source: design section 6, controller 115, and section 5; the floor of\n\
         5 ms is section 6's smoothing of the time at inertia 0, kept for every\n\
         value below it (own choice: a shorter one would step the speed, and the\n\
         pitch, at the control rate).",
        &law(|value| one_pole(INERTIA_LONGEST_S * share(value).powi(2))),
    );
    table(
        out,
        "INERTIA_LENGTHENING",
        "As [`INERTIA_SHORTENING`], while the time lengthens: τ times 1.77.\n\n\
         Source: design section 5 (Downing and Terjesen section 3.2's 1.89 s and\n\
         1.07 s, whose ratio is 1.77).",
        &law(|value| one_pole(LENGTHENING_FACTOR * INERTIA_LONGEST_S * share(value).powi(2))),
    );
    writeln!(
        out,
        "\n/// The one-pole coefficient, Q31, of a 5 ms time constant at each step of\n\
         /// [`CONTROL_RATE`]: how the filter frequencies, the drive, the hiss and\n\
         /// the wow and flutter settings move to a new value.\n\
         ///\n\
         /// Source: design section 6, last paragraph (\"filter frequencies by a\n\
         /// one-pole of 5 ms\").\n\
         pub const SMOOTHING: u32 = {};",
        separated(i64::from(one_pole(SMOOTHING_S)))
    )
    .expect("a string takes text");
}
