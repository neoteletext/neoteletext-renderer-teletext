//! Writes `src/effects/bandvocoder/tables.rs`, the band layouts and control
//! laws of the channel vocoder `bandvocoder` (DEC-7772,
//! `~/devel/synthesizer-reference/vocoder/design.md` sections 4, 5, 6 and 8),
//! to standard output:
//!
//! `cargo run -p neoteletext-audio-instruments --features bandvocoder --example bandvocoder_tables > crates/neoteletext-audio-instruments/src/effects/bandvocoder/tables.rs`
//!
//! For each band count it gives every band's two state-variable sections
//! (the poles of a fourth-order Butterworth band-pass made from the
//! second-order low-pass prototype, design section 4), the gain between the
//! sections that makes the pair's gain one at the band's centre as the
//! sections run (prewarped, at the output rate), the period of the centre
//! for the followers' times (section 5), the bands the unvoiced measure adds
//! up (section 6), the bands in an octave for the formant shift, and the
//! time the synthesis bank takes to ring out. Then the laws of controllers
//! 105, 106, 108 and 111 (section 8), one entry for each value.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "a table generator working in f64 on small integers"
)]

use core::f64::consts::PI;
use std::fmt::Write as _;

/// The band counts of controller 104 (design section 8).
const COUNTS: [usize; 6] = [8, 12, 16, 20, 24, 32];
/// The lowest band's centre, in hertz (design section 4).
const LOWEST: f64 = 100.0;
/// The highest band's centre, in hertz (design section 4).
const HIGHEST: f64 = 8_000.0;
/// The output rate, the crate's `SAMPLE_RATE`.
const RATE: f64 = 48_000.0;
/// Q28, Q31, Q30, Q24 and Q16.
const Q28: f64 = 268_435_456.0;
const Q31: f64 = 2_147_483_648.0;
const Q30: f64 = 1_073_741_824.0;
const Q24: f64 = 16_777_216.0;
const Q16: f64 = 65_536.0;
/// Microseconds in a second.
const MICROSECONDS: f64 = 1_000_000.0;
/// The unvoiced measure's high bands are those centred at this and above,
/// in hertz (design section 6).
const HIGH_FROM: f64 = 3_000.0;
/// The unvoiced measure's low bands are those centred at this and below,
/// in hertz (design section 6).
const LOW_TO: f64 = 1_100.0;
/// Time constants a decay is counted out to: e⁻²⁰ is below 2⁻²⁸, a level's
/// unit (design section 10, "20 release times").
const TIME_CONSTANTS_TO_ZERO: f64 = 20.0;
/// The bits of fraction of an effect's signal below full scale's 2²³
/// (`effects::FULL_SCALE`), and the shift the rectified sample is given
/// before its gain, so that the gain is below eight in Q28.
const FULL_SCALE_BITS: i32 = 23;
const RECTIFIER_SHIFT: i32 = 10;
/// Values of a controller.
const VALUES: usize = 128;
/// Controller 105's freeze value, which has no time.
const FREEZE: usize = 127;

/// The analogue response of a state-variable filter's band-pass output at
/// cutoff 1, damping 2R = 1 / `q`, at the normalised angular frequency
/// `w`: |jw / ((jw)² + jw / q + 1)|.
fn band_gain(w: f64, q: f64) -> f64 {
    let real = 1.0 - w * w;
    let imaginary = w / q;
    w / (real * real + imaginary * imaginary).sqrt()
}

/// A prewarped frequency: the analogue frequency at which a trapezoidal
/// filter at `hertz` has the response the analogue filter has there
/// (Zavalishin, "The Art of VA Filter Design", equation 3.13).
fn warped(hertz: f64) -> f64 {
    (PI * hertz / RATE).tan()
}

/// The coefficients of a state-variable section at `hertz` with quality
/// `q`, as Rust: the prewarped integrator gain g = tan(π f / rate) in Q31,
/// the feedback 2R + g in Q30 (2R = 1 / Q), and the loop's solution
/// 1 / (1 + 2R g + g²) in Q31 (Zavalishin, equations 3.13 and 4.14).
fn section(hertz: f64, q: f64) -> String {
    let g = warped(hertz);
    let damping = 1.0 / q;
    let feedback = damping + g;
    let solution = 1.0 / (1.0 + damping * g + g * g);
    assert!(g < 1.0 && feedback < 2.0 && solution < 1.0, "each coefficient fits its format");
    format!(
        "Section {{ gain: {}, feedback: {}, solution: {} }}",
        grouped((g * Q31).round() as i64),
        grouped((feedback * Q30).round() as i64),
        grouped((solution * Q31).round() as i64)
    )
}

/// One band: its centre, its two sections' frequencies and their Q.
struct Band {
    centre: f64,
    sections: [f64; 2],
    q: f64,
}

/// The bands of a count: the poles of each fourth-order Butterworth
/// band-pass whose −3 dB edges are the centre times r^(±1/2), from the
/// second-order Butterworth low-pass prototype (poles e^(±j3π/4)) by the
/// low-pass to band-pass transform s → (s² + w0²) / (B s).
fn bands(count: usize) -> Vec<Band> {
    let ratio = (HIGHEST / LOWEST).powf(1.0 / (count - 1) as f64);
    (0..count)
        .map(|index| {
            let centre = LOWEST * ratio.powi(index as i32);
            let (low, high) = (centre / ratio.sqrt(), centre * ratio.sqrt());
            let width = high - low;
            let w0 = centre;
            // The prototype pole in the upper half plane, -1/√2 + j/√2; each
            // gives the band-pass poles s² - p B s + w0² = 0, of which the
            // two in the upper half plane are the sections'.
            let (pr, pi) = (-(0.5_f64).sqrt(), (0.5_f64).sqrt());
            let (br, bi) = (pr * width, pi * width);
            // The discriminant (pB)² - 4 w0², and its square root.
            let (dr, di) = (br * br - bi * bi - 4.0 * w0 * w0, 2.0 * br * bi);
            let modulus = (dr * dr + di * di).sqrt();
            let (sr, si) = (f64::midpoint(modulus, dr).sqrt(), f64::midpoint(modulus, -dr).sqrt().copysign(di));
            let poles =
                [(f64::midpoint(br, sr), f64::midpoint(bi, si)), (f64::midpoint(br, -sr), f64::midpoint(bi, -si))];
            let mut sections = poles.map(|(real, imaginary)| (real.hypot(imaginary), real, imaginary));
            // The conjugate of a pole below the axis is the section's.
            for section in &mut sections {
                section.2 = section.2.abs();
            }
            sections.sort_by(|a, b| a.0.total_cmp(&b.0));
            let q = sections[0].0 / (-2.0 * sections[0].1);
            Band { centre, sections: [sections[0].0, sections[1].0], q }
        })
        .collect()
}

/// A whole number as Rust writes it readably: groups of three digits
/// joined by underscores from five digits on.
fn grouped(value: i64) -> String {
    let digits = value.unsigned_abs().to_string();
    let sign = if value < 0 { "-" } else { "" };
    if digits.len() < 5 {
        return format!("{sign}{digits}");
    }
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push('_');
        }
        out.push(digit);
    }
    format!("{sign}{out}")
}

fn main() {
    let mut out = String::new();
    let w = &mut out;
    writeln!(w, "//! The band layouts and control laws of `bandvocoder`, written by").unwrap();
    writeln!(w, "//! `examples/bandvocoder_tables.rs`: do not edit.").unwrap();
    writeln!(w, "//!").unwrap();
    writeln!(w, "//! Source: `~/devel/synthesizer-reference/vocoder/design.md` sections 4, 5, 6").unwrap();
    writeln!(w, "//! and 8 (DEC-7772): the bands' span, counts and slopes, the followers'").unwrap();
    writeln!(w, "//! proportions, the unvoiced measure's bands and the controllers' laws. The").unwrap();
    writeln!(w, "//! sections are the poles of the Butterworth band-pass computed here, as").unwrap();
    writeln!(w, "//! `provenance/designs/effects-bench/vocoder_bands.py` computes them.").unwrap();
    writeln!(w).unwrap();
    writeln!(w, "use super::{{Band, Calibration, Layout, Section}};").unwrap();
    writeln!(w).unwrap();

    let mut layouts = String::new();
    for count in COUNTS {
        let bands = bands(count);
        let ratio = (HIGHEST / LOWEST).powf(1.0 / (count - 1) as f64);
        writeln!(
            w,
            "/// The {count} bands, centres {:.0} Hz to {:.0} Hz in steps of 2^{:.4}: each",
            LOWEST,
            HIGHEST,
            ratio.log2()
        )
        .unwrap();
        writeln!(w, "/// band's sections' coefficients, the gain between them in Q31, and its").unwrap();
        writeln!(w, "/// centre's period in microseconds.").unwrap();
        writeln!(w, "#[rustfmt::skip]").unwrap();
        writeln!(w, "const BANDS_{count}: [Band; {count}] = [").unwrap();
        for band in &bands {
            let sections = band.sections.map(|hertz| section(hertz, band.q));
            // The sections as they run: each prewarped to its own frequency,
            // so its peak falls there; their gain at the centre, divided out.
            let at_centre = warped(band.centre);
            let gain: f64 = band.sections.iter().map(|&hertz| band_gain(at_centre / warped(hertz), band.q)).product();
            let between = (Q31 / gain).round() as i64;
            assert!(between < 1 << 31, "the gain between the sections is below one");
            let period = (MICROSECONDS / band.centre).round() as u32;
            writeln!(
                w,
                "    // {:.1} Hz: sections at {:.1} and {:.1} Hz, {:.3} at the centre.",
                band.centre, band.sections[0], band.sections[1], gain
            )
            .unwrap();
            writeln!(
                w,
                "    Band {{ sections: [{}, {}], between: {}, period_microseconds: {} }},",
                sections[0],
                sections[1],
                grouped(between),
                grouped(period.into())
            )
            .unwrap();
        }
        writeln!(w, "];").unwrap();
        writeln!(w).unwrap();

        let q = bands[0].q;
        let low_bands = bands.iter().filter(|band| band.centre <= LOW_TO).count();
        let high_first = bands.iter().position(|band| band.centre >= HIGH_FROM).unwrap();
        let per_octave = ((count - 1) as f64 / (HIGHEST / LOWEST).log2() * Q16).round() as i64;
        // The slowest section of the synthesis bank: a two-pole section's
        // envelope decays with time constant Q / (π f).
        let slowest = bands[0].sections[0];
        let ring = (TIME_CONSTANTS_TO_ZERO * q / (PI * slowest) * RATE).ceil() as u32;
        writeln!(
            layouts,
            "    // {count} bands: Q {q:.3}; {low_bands} bands to {LOW_TO} Hz, from band {high_first} at {HIGH_FROM} Hz and above."
        )
        .unwrap();
        writeln!(
            layouts,
            "    Layout {{ bands: &BANDS_{count}, low_bands: {low_bands}, high_first: {high_first}, bands_per_octave: {}, ring_samples: {} }},",
            grouped(per_octave),
            grouped(ring.into())
        )
        .unwrap();
    }

    writeln!(w, "/// The layout of each band count, in the order of controller 104's ranges.").unwrap();
    writeln!(w, "#[rustfmt::skip]").unwrap();
    writeln!(w, "pub const LAYOUTS: [Layout; {}] = [", COUNTS.len()).unwrap();
    w.push_str(&layouts);
    writeln!(w, "];").unwrap();
    writeln!(w).unwrap();

    // The rectified sample to a level: a full-scale sine's rectified mean,
    // 2/π of 2²³, is one in Q28.
    let rectifier = PI / 2.0 * f64::from(2_i32.pow((28 - FULL_SCALE_BITS) as u32)) * 2.0_f64.powi(32 - RECTIFIER_SHIFT);
    assert!(rectifier < 2.0_f64.powi(32), "the rectifier's gain fits a word");
    writeln!(w, "/// The left shift of the upper word of a rectified band sample's product").unwrap();
    writeln!(w, "/// with [`RECTIFIER_GAIN`].").unwrap();
    writeln!(w, "pub const RECTIFIER_SHIFT: u32 = {RECTIFIER_SHIFT};").unwrap();
    writeln!(w, "/// The gain, in units of 2^-(32 − {RECTIFIER_SHIFT}), that makes a band sample's magnitude a")
        .unwrap();
    writeln!(w, "/// level in Q28 whose mean is one for a full-scale sine at the band's centre,").unwrap();
    writeln!(w, "/// before the follower's calibration ([`FOLLOWER`]): π/2 times 2^(28 − {FULL_SCALE_BITS}).").unwrap();
    writeln!(w, "pub const RECTIFIER_GAIN: u32 = {};", grouped(rectifier.round() as i64)).unwrap();
    writeln!(w, "/// The bits of an effect signal's full scale this table was made for.").unwrap();
    writeln!(w, "pub const FULL_SCALE_BITS: u32 = {FULL_SCALE_BITS};").unwrap();
    writeln!(w).unwrap();

    write_follower(w);
    write_laws(w);
    print!("{}", out.trim_end_matches('\n'));
    println!();
}

/// The lowest and highest octave of the follower's calibration, as the
/// ratio of the first stage's release to the attack asked. The highest
/// covers an attack of 1 ms against a release of 2.56 s (2^11.9). The
/// lowest is a quarter: below it, an attack set much slower than the
/// release, the follower settles far under the mean with a ripple that is
/// no longer small, the model fails, and the quarter's calibration is
/// used (an attack of 100 ms against the shortest release, 3.3 ms, is
/// 2^-4.9).
const FOLLOWER_OCTAVES: (i32, i32) = (-2, 13);
/// Steps of the calibration in each octave, as a shift: eight, evenly in
/// the ratio within the octave.
const FOLLOWER_STEPS_SHIFT: i32 = 3;
/// The share of its final level a rising follower is timed to, 1 - 1/e
/// (design section 11 item 3: "rises to 63 % in the attack time").
const RISE_SHARE: f64 = 0.632_120_558_828_557_7;
/// The step of the follower's averaged equation, in its attack's time
/// constants.
const FOLLOWER_STEP: f64 = 1.0e-4;

/// Over half a cycle of a full-wave rectified sine, |sin θ| for θ from 0
/// to π: how far it stands above `level` in all, and below it.
fn above_and_below(level: f64) -> (f64, f64) {
    let level = level.min(1.0 - 1.0e-12);
    let crossing = level.asin();
    (2.0 * crossing.cos() - level * (PI - 2.0 * crossing), level * 2.0 * crossing - 2.0 * (1.0 - crossing.cos()))
}

/// Where a one-pole follower whose release is `ratio` times its attack
/// settles on a full-wave rectified sine of peak one, its ripple taken as
/// small: where what it gains while the sine is above it matches what it
/// loses while below, at rates one and 1/`ratio`.
fn settled(ratio: f64) -> f64 {
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..64 {
        let level = f64::midpoint(low, high);
        let (above, below) = above_and_below(level);
        if ratio * above > below {
            low = level;
        } else {
            high = level;
        }
    }
    low
}

/// The time, in time constants of the attack, in which that follower
/// rises from nothing to [`RISE_SHARE`] of where it settles: its averaged
/// equation, de/du = (above(e) − below(e) ÷ ratio) ÷ π, by Runge and
/// Kutta's fourth order.
fn rise(ratio: f64) -> f64 {
    let target = RISE_SHARE * settled(ratio);
    let slope = |level: f64| {
        let (above, below) = above_and_below(level);
        (above - below / ratio) / PI
    };
    let (mut level, mut time) = (0.0_f64, 0.0_f64);
    loop {
        let k1 = slope(level);
        let k2 = slope(level + FOLLOWER_STEP * k1 / 2.0);
        let k3 = slope(level + FOLLOWER_STEP * k2 / 2.0);
        let k4 = slope(level + FOLLOWER_STEP * k3);
        let next = level + FOLLOWER_STEP * (k1 + 2.0 * k2 + 2.0 * k3 + k4) / 6.0;
        if next >= target {
            return time + FOLLOWER_STEP * (target - level) / (next - level);
        }
        level = next;
        time += FOLLOWER_STEP;
    }
}

/// The follower's calibration (design sections 5 and 11 items 3 and 4).
/// A follower whose release is slower than its attack settles above a
/// rectified sine's mean, toward its peak, and rises more slowly than its
/// attack's time constant, since it gains only while the sine stands above
/// it. For each ratio ρ of the release to the attack asked, this gives the
/// share of the attack asked the first stage's time constant takes, so that
/// the follower rises to 63 % in the attack asked, and the gain that brings
/// where it then settles on a sine back to the sine's mean, so that a
/// full-scale sine's level is one. With the attack's time constant τ, the
/// ratio is k = release ÷ τ, and the rise takes rise(k) τ: k solves
/// k = ρ rise(k), and τ is the attack asked over rise(k).
fn write_follower(w: &mut String) {
    let steps = 1 << FOLLOWER_STEPS_SHIFT;
    writeln!(w, "/// The lowest octave of [`FOLLOWER`]'s ratio.").unwrap();
    writeln!(w, "pub const FOLLOWER_LOWEST_OCTAVE: i32 = {};", FOLLOWER_OCTAVES.0).unwrap();
    writeln!(w, "/// Steps of [`FOLLOWER`] in each octave, as a shift.").unwrap();
    writeln!(w, "pub const FOLLOWER_STEPS_SHIFT: u32 = {FOLLOWER_STEPS_SHIFT};").unwrap();
    writeln!(w, "/// The follower's calibration for the ratio ρ of the release to the attack asked,").unwrap();
    writeln!(w, "/// ρ = 2^o × (1 + s ÷ {steps}) at entry (o − [`FOLLOWER_LOWEST_OCTAVE`]) × {steps} + s: the")
        .unwrap();
    writeln!(w, "/// share of the attack asked that the first stage's time constant takes, Q30,").unwrap();
    writeln!(w, "/// and the gain that makes a sine's settled level its mean, Q28. Computed on").unwrap();
    writeln!(w, "/// the follower's equation averaged over each cycle, its ripple taken as small.").unwrap();
    writeln!(w, "#[rustfmt::skip]").unwrap();
    let count = (FOLLOWER_OCTAVES.1 - FOLLOWER_OCTAVES.0) * steps + 1;
    writeln!(w, "pub const FOLLOWER: [Calibration; {count}] = [").unwrap();
    for index in 0..count {
        let octave = FOLLOWER_OCTAVES.0 + index.div_euclid(steps);
        let step = index.rem_euclid(steps);
        let wanted = 2.0_f64.powi(octave) * (1.0 + f64::from(step) / f64::from(steps));
        // k = ρ rise(k), by bisection on log k: k − ρ rise(k) grows with k.
        let (mut low, mut high) = (-24.0_f64, 24.0_f64);
        for _ in 0..60 {
            let middle = f64::midpoint(low, high);
            let ratio = middle.exp2();
            if ratio > wanted * rise(ratio) {
                high = middle;
            } else {
                low = middle;
            }
        }
        let ratio = low.exp2();
        let attack = 1.0 / rise(ratio);
        let level = 2.0 / PI / settled(ratio);
        assert!(attack < 4.0 && level < 8.0, "each fits its format");
        writeln!(
            w,
            "    Calibration {{ attack: {}, level: {} }}, // ρ {wanted:.4}: k {ratio:.4}",
            grouped((attack * Q30).round() as i64),
            grouped((level * Q28).round() as i64)
        )
        .unwrap();
    }
    writeln!(w, "];").unwrap();
    writeln!(w).unwrap();
}

/// The controllers' laws, one entry for each value.
fn write_laws(w: &mut String) {
    let table = |w: &mut String, name: &str, kind: &str, doc: &str, values: Vec<i64>| {
        writeln!(w, "{doc}").unwrap();
        writeln!(w, "#[rustfmt::skip]").unwrap();
        writeln!(w, "pub const {name}: [{kind}; {}] = [", values.len()).unwrap();
        for row in values.chunks(8) {
            let row: Vec<String> = row.iter().copied().map(grouped).collect();
            writeln!(w, "    {},", row.join(", ")).unwrap();
        }
        writeln!(w, "];").unwrap();
        writeln!(w).unwrap();
    };
    table(
        w,
        "RELEASE_MICROSECONDS",
        "u32",
        "/// Controller 105, release: 5 ms × 2^(v ÷ 14) for v of 0 to 126, in microseconds;\n/// 127 is freeze.",
        (0..FREEZE).map(|v| (5_000.0 * (v as f64 / 14.0).exp2()).round() as i64).collect(),
    );
    table(
        w,
        "ATTACK_MICROSECONDS",
        "u32",
        "/// Controller 106, attack: 1 ms × 100^(v ÷ 127) for v of 1 to 127, in\n/// microseconds; 0 is auto, written 0.",
        (0..VALUES)
            .map(|v| if v == 0 { 0 } else { (1_000.0 * 100.0_f64.powf(v as f64 / 127.0)).round() as i64 })
            .collect(),
    );
    table(
        w,
        "SENSITIVITY_Q24",
        "i32",
        "/// Controller 108, sensitivity: 2^((v − 32) ÷ 16) in Q24, −12 dB to +35.6 dB.",
        (0..VALUES).map(|v| (Q24 * ((v as f64 - 32.0) / 16.0).exp2()).round() as i64).collect(),
    );
    table(
        w,
        "GATE_Q28",
        "i32",
        "/// Controller 111, the gate's threshold as a level in Q28: 0 off, otherwise\n/// −96 + v ÷ 2 dB of a full-scale sine's level.",
        (0..VALUES)
            .map(|v| if v == 0 { 0 } else { (Q28 * 10.0_f64.powf((-96.0 + v as f64 / 2.0) / 20.0)).round() as i64 })
            .collect(),
    );
}
