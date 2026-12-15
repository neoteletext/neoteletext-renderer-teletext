//! Writes `src/mixer/spectrum/tables.rs`, the octave band meter's filters
//! (DEC-8301 item 3.2), to standard output:
//!
//! `cargo run -p neoteletext-audio-mix --example spectrum_tables > crates/neoteletext-audio-mix/src/mixer/spectrum/tables.rs`
//!
//! Ten bands at the exact base-ten octave midband frequencies,
//! 1,000 × 10^(3x ÷ 10) hertz for x from −5 to 4 (IEC 61260-1, the
//! base-ten ratio G = 10^(3 ÷ 10); ISO 266's nominal 31.5 hertz to 16
//! kilohertz). Each band is a fourth-order Butterworth band-pass, the
//! second-order Butterworth low-pass (poles e^(±j3π/4)) taken through the
//! low-pass to band-pass substitution (Zavalishin, "The Art of VA Filter
//! Design" 2.1.2, section 4.6, equation 4.16), whose two pole pairs are two
//! two-pole state-variable band-pass sections (section 4.4), one either
//! side of the centre, with the gain between them that makes the pair's
//! gain one at the centre.
//!
//! The bands are designed on the bilinear transform's warped frequency
//! axis, μ(f) = tan(π f ÷ rate) (section 3.8), so that no section needs
//! prewarping of its own. Section 4.6 (page 116) prewarps a band-pass at two
//! points of the designer's choosing; these are the band's centre and the
//! next band's centre below it. The centre is exact, and the band's
//! half-power points lie either side of it at half the warped distance to
//! that neighbour, so that a band's gain at its neighbour's centre is the
//! analogue design's, about −13.3 decibels, at every rate (DEC-8301 item
//! 3.2: "about −13 dB at the next band's centre"). Far below the rate's
//! half the warped axis is the true one, and the half-power points are the
//! octave band's edges, the centre times G^(±1/2); near it the bands
//! narrow, as every bilinear design does.
//!
//! A band is metered at a rate only if its centre is at most
//! [`PRESENT_SHARE`] of the rate: above that it would narrow to under
//! about two thirds of an octave. Tables are written for each of
//! [`RATES`], the rates an output device offers; at any other rate the
//! meter has no bands.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a table generator working in f64 on small integers"
)]

use core::f64::consts::{FRAC_1_SQRT_2, PI};
use std::fmt::Write as _;

/// The bands (DEC-8301 item 3.1).
pub const BANDS: usize = 10;
/// The lowest band's x in 1,000 × 10^(3x ÷ 10).
pub const LOWEST_EXPONENT: i32 = -5;
/// The reference frequency of the base-ten octave series, in hertz (IEC
/// 61260-1, 1 kilohertz).
pub const REFERENCE_HZ: f64 = 1_000.0;
/// The rates the tables are made for, in hertz: those audio output
/// devices are opened at, from the telephone's 8 kHz to 192 kHz.
pub const RATES: [u32; 12] =
    [8_000, 11_025, 16_000, 22_050, 24_000, 32_000, 44_100, 48_000, 88_200, 96_000, 176_400, 192_000];
/// The highest share of the rate a metered band's centre may be. At 0.4,
/// the 15.85 kHz band at 44.1 kHz (0.36 of the rate) keeps half-power
/// points 0.73 of an octave apart; the 7.94 kHz band at 16 kHz (0.50)
/// would be left a fifth of an octave wide.
pub const PRESENT_SHARE: f64 = 0.4;
/// Q31 and Q30.
const Q31: f64 = 2_147_483_648.0;
const Q30: f64 = 1_073_741_824.0;
/// Time constants an impulse response is summed over: e⁻²⁰ of what it
/// starts at is left.
const TIME_CONSTANTS: f64 = 20.0;

/// The base-ten octave ratio, G = 10^(3 ÷ 10) (IEC 61260-1).
#[must_use]
pub fn octave_ratio() -> f64 {
    10.0_f64.powf(0.3)
}

/// Band `index`'s exact midband frequency, in hertz.
#[must_use]
pub fn centre(index: usize) -> f64 {
    REFERENCE_HZ * octave_ratio().powi(LOWEST_EXPONENT + i32::try_from(index).unwrap_or(i32::MAX))
}

/// The warped frequency of `hertz` at `rate`: the trapezoidal integrator's
/// gain g (Zavalishin, equation 3.13, section 3.8).
fn warped(hertz: f64, rate: f64) -> f64 {
    (PI * hertz / rate).tan()
}

/// A complex number.
#[derive(Clone, Copy)]
struct Complex(f64, f64);

impl Complex {
    fn add(self, other: Self) -> Self {
        Self(self.0 + other.0, self.1 + other.1)
    }
    fn mul(self, other: Self) -> Self {
        Self(self.0 * other.0 - self.1 * other.1, self.0 * other.1 + self.1 * other.0)
    }
    fn div(self, other: Self) -> Self {
        let size = other.0 * other.0 + other.1 * other.1;
        Self((self.0 * other.0 + self.1 * other.1) / size, (self.1 * other.0 - self.0 * other.1) / size)
    }
    fn scale(self, by: f64) -> Self {
        Self(self.0 * by, self.1 * by)
    }
    fn size(self) -> f64 {
        self.0.hypot(self.1)
    }
    fn sqrt(self) -> Self {
        let size = self.size();
        Self(f64::midpoint(size, self.0).sqrt(), f64::midpoint(size, -self.0).sqrt().copysign(self.1))
    }
}

/// One band as designed: its two sections' warped cutoffs, their Q, and
/// the gain between them.
pub struct Design {
    /// The two sections' cutoffs on the warped axis, lower first.
    pub cutoffs: [f64; 2],
    /// The Q both sections share.
    pub q: f64,
    /// The gain between the sections that makes the pair's gain one at
    /// the centre.
    pub between: f64,
}

/// The gain of a section's band-pass output, the state-variable filter's
/// `y_BP` = s ÷ (s² + s ÷ Q + 1) at cutoff one (Zavalishin, section 4.4),
/// at `hertz` and `rate`, its cutoff `cutoff` on the warped axis: s is the
/// bilinear transform's (z − 1) ÷ (z + 1) over the cutoff.
fn section_response(hertz: f64, rate: f64, cutoff: f64, q: f64) -> Complex {
    let angle = 2.0 * PI * hertz / rate;
    let z = Complex(angle.cos(), angle.sin());
    let s = z.add(Complex(-1.0, 0.0)).div(z.add(Complex(1.0, 0.0))).scale(1.0 / cutoff);
    s.div(s.mul(s).add(s.scale(1.0 / q)).add(Complex(1.0, 0.0)))
}

/// The band's gain at `hertz`, the sections and the gain between.
#[must_use]
pub fn band_gain(design: &Design, hertz: f64, rate: f64) -> f64 {
    design.cutoffs.iter().map(|&cutoff| section_response(hertz, rate, cutoff, design.q).size()).product::<f64>()
        * design.between
}

/// Band `index` at `rate`: the poles of the fourth-order Butterworth
/// band-pass on the warped axis, centred at the centre's warped frequency
/// w₀, its half-power points w₀ × (w₀ ÷ w₋)^(±1/2), w₋ the warped centre of
/// the band below. The low-pass to band-pass substitution s → (s² + w₀²) ÷
/// (B s) takes the prototype's pole p to the roots of s² − p B s + w₀² = 0;
/// of the four, the two above the real axis are the sections' (each the
/// pole of a conjugate pair), their distance from the origin the cutoff
/// and Q = |p| ÷ (−2 Re p) (Zavalishin, equation 4.13).
///
/// # Panics
///
/// If the two sections do not share their Q, which a Butterworth
/// band-pass always does.
#[must_use]
pub fn design(index: usize, rate: u32) -> Design {
    let rate = f64::from(rate);
    let middle = centre(index);
    let w0 = warped(middle, rate);
    let below = warped(middle / octave_ratio(), rate);
    let half = (w0 / below).sqrt();
    let width = w0 * half - w0 / half;
    let pole = Complex(-FRAC_1_SQRT_2, FRAC_1_SQRT_2).scale(width);
    let root = pole.mul(pole).add(Complex(-4.0 * w0 * w0, 0.0)).sqrt();
    let mut poles = [pole.add(root).scale(0.5), pole.add(root.scale(-1.0)).scale(0.5)];
    poles.sort_by(|a, b| a.size().total_cmp(&b.size()));
    let q = poles[0].size() / (-2.0 * poles[0].0);
    let q_other = poles[1].size() / (-2.0 * poles[1].0);
    assert!((q - q_other).abs() < 1.0e-9, "the two sections of a Butterworth band-pass share their Q");
    let mut design = Design { cutoffs: [poles[0].size(), poles[1].size()], q, between: 1.0 };
    design.between = 1.0 / band_gain(&design, middle, rate);
    design
}

/// The band is metered at `rate`.
#[must_use]
pub fn present(index: usize, rate: u32) -> bool {
    centre(index) <= PRESENT_SHARE * f64::from(rate)
}

/// A section's coefficients in Q31: d = 1 ÷ (1 + g ÷ Q + g²), g d and g² d,
/// each below one for any cutoff (Zavalishin, section 4.4, the band-pass
/// form of page 111).
///
/// # Panics
///
/// If a coefficient does not fit Q31, which none of the bands at the
/// rates written does.
#[must_use]
pub fn coefficients(cutoff: f64, q: f64) -> [i64; 3] {
    let solution = 1.0 / (1.0 + cutoff / q + cutoff * cutoff);
    let values = [solution, cutoff * solution, cutoff * cutoff * solution];
    assert!(values.iter().all(|&value| (0.0..1.0).contains(&value)), "each fits Q31");
    values.map(|value| (value * Q31).round() as i64)
}

/// The gain between the sections in Q30.
///
/// # Panics
///
/// If the gain does not fit Q30, which no band's does.
#[must_use]
pub fn between(design: &Design) -> i64 {
    assert!(design.between < 2.0, "the gain between fits Q30");
    (design.between * Q30).round() as i64
}

/// The sum of the magnitudes of the impulse responses of the band's four
/// states and its output, the largest: the most any of them can reach for
/// an input of one, whatever the input does.
pub fn state_gain(design: &Design, rate: u32) -> f64 {
    let lowest = design.cutoffs[0].atan() * f64::from(rate) / PI;
    let length = (TIME_CONSTANTS * design.q / (PI * lowest) * f64::from(rate)).ceil() as usize;
    let sections = design.cutoffs.map(|cutoff| {
        let solution = 1.0 / (1.0 + cutoff / design.q + cutoff * cutoff);
        (solution, cutoff * solution, cutoff * cutoff * solution)
    });
    let mut states = [[0.0_f64; 2]; 2];
    let mut sums = [0.0_f64; 5];
    for sample in 0..length {
        let mut signal = if sample == 0 { 1.0 } else { 0.0 };
        for (number, ((solution, gain, square), state)) in sections.iter().zip(&mut states).enumerate() {
            let fed = signal - state[1];
            let band = solution * state[0] + gain * fed;
            let low = gain * state[0] + square * fed;
            *state = [2.0 * band - state[0], state[1] + 2.0 * low];
            sums[2 * number] += state[0].abs();
            sums[2 * number + 1] += state[1].abs();
            signal = if number == 0 { band * design.between } else { band };
        }
        sums[4] += signal.abs();
    }
    sums.into_iter().fold(0.0, f64::max)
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

/// The table file, as Rust.
#[must_use]
pub fn source() -> String {
    let mut out = String::new();
    let w = &mut out;
    writeln!(w, "//! The octave band meter's filters, written by `examples/spectrum_tables.rs`:").unwrap();
    writeln!(w, "//! do not edit. Each band's two state-variable band-pass sections, in Q31,").unwrap();
    writeln!(w, "//! and the gain between them, in Q30, at each rate.").unwrap();
    writeln!(w).unwrap();
    writeln!(w, "use super::{{Band, Rate, Section}};").unwrap();
    writeln!(w).unwrap();
    let mut worst = 0.0_f64;
    let mut rates = String::new();
    for rate in RATES {
        let count = (0..BANDS).filter(|&index| present(index, rate)).count();
        writeln!(rates, "    Rate {{ hertz: {}, bands: &BANDS_{rate}, present: {count} }},", grouped(rate.into()))
            .unwrap();
        writeln!(w, "/// The bands at {rate} hertz: the lowest {count} are metered.").unwrap();
        writeln!(w, "#[rustfmt::skip]").unwrap();
        writeln!(w, "const BANDS_{rate}: [Band; {BANDS}] = [").unwrap();
        for index in 0..BANDS {
            if !present(index, rate) {
                writeln!(w, "    // {:.1} Hz: not metered.", centre(index)).unwrap();
                writeln!(w, "    Band::ABSENT,").unwrap();
                continue;
            }
            let design = design(index, rate);
            worst = worst.max(state_gain(&design, rate));
            let neighbours: Vec<String> = [index.checked_sub(1), Some(index + 1)]
                .into_iter()
                .flatten()
                .filter(|&other| other < BANDS && centre(other) < f64::from(rate) / 2.0)
                .map(|other| format!("{:.1}", 20.0 * band_gain(&design, centre(other), f64::from(rate)).log10()))
                .collect();
            let hertz = design.cutoffs.map(|cutoff| cutoff.atan() * f64::from(rate) / PI);
            writeln!(
                w,
                "    // {:.1} Hz: sections at {:.1} and {:.1} Hz, Q {:.3}, {:.3} between; {} dB at the neighbours' centres.",
                centre(index),
                hertz[0],
                hertz[1],
                design.q,
                design.between,
                neighbours.join(" and ")
            )
            .unwrap();
            let sections = design.cutoffs.map(|cutoff| {
                let [solution, gain, square] = coefficients(cutoff, design.q).map(grouped);
                format!("Section {{ solution: {solution}, gain: {gain}, square: {square} }}")
            });
            writeln!(
                w,
                "    Band {{ sections: [{}, {}], between: {} }},",
                sections[0],
                sections[1],
                grouped(between(&design))
            )
            .unwrap();
        }
        writeln!(w, "];").unwrap();
        writeln!(w).unwrap();
    }
    writeln!(w, "/// Each rate's bands.").unwrap();
    writeln!(w, "#[rustfmt::skip]").unwrap();
    writeln!(w, "pub const RATES: [Rate; {}] = [", RATES.len()).unwrap();
    w.push_str(&rates);
    writeln!(w, "];").unwrap();
    writeln!(w).unwrap();
    writeln!(w, "/// The most any section's state or a band's output reaches for an input of").unwrap();
    writeln!(w, "/// one, whatever the input does, rounded up: the largest sum of the magnitudes").unwrap();
    writeln!(w, "/// of their impulse responses over every band at every rate ({worst:.2}).").unwrap();
    writeln!(w, "pub const STATE_GAIN_BOUND: i32 = {};", worst.ceil() as i64).unwrap();
    out
}

fn main() {
    print!("{}", source());
}
