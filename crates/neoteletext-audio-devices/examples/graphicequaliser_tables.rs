//! Writes `src/effects/graphicequaliser/tables.rs`, the coefficients of the
//! ten band-shelving sections of the graphic equaliser `graphicequaliser`
//! (`neoteletext-common/docs/audio/graphicequaliser.md` GEQ-3 and GEQ-4;
//! DEC-8301 item 2), to standard output:
//!
//! `cargo run -p neoteletext-audio-devices --features graphicequaliser --example graphicequaliser_tables > crates/neoteletext-audio-devices/src/effects/graphicequaliser/tables.rs`
//!
//! Each band is Zavalishin's band-shelving filter ("The Art of VA Filter
//! Design" 2.1.2, section 10.6, equation 10.19),
//! H(s) = (s² + 2R M⁻¹ s + 1) ÷ (s² + 2R M s + 1), which is the input plus
//! (M⁻² − 1) · 2RM times the band-pass output of a state-variable filter of
//! damping 2RM (section 4.4), so its gain at the centre is M⁻². For each
//! band it gives the prewarped integrator gain g = tan(π f ÷ rate) of its
//! exact centre (equation 3.13), and for each whole decibel from −12 to +12
//! the section's feedback 2RM + g, the loop's solution
//! 1 ÷ (1 + 2RM g + g²) (equation 4.14) and the mix (M⁻² − 1) · 2RM. R is
//! sinh(ln 2 ÷ 2), one octave between the half-gain points (section 4.6,
//! equation 4.20). Last, the samples the slowest section takes to ring
//! down, the kernel's tail.
//!
//! The test `graphicequaliser_figures.rs` includes this file and holds the
//! committed table to what it computes.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "a table generator working in f64 on small integers"
)]
#![allow(dead_code, reason = "the test that includes this file uses some of it, the program the rest")]

use core::f64::consts::{LN_2, PI};
use std::fmt::Write as _;

/// The output rate, the crate's `SAMPLE_RATE`.
pub const RATE: f64 = 48_000.0;
/// The bands' centres are 1,000 Hz × 10^(3x ÷ 10) for x from this...
/// (GEQ-3; IEC 61260-1's base-ten octave ratio, 10^(3 ÷ 10)).
pub const FIRST_BAND: i32 = -5;
/// ...to this.
pub const LAST_BAND: i32 = 4;
/// The reference frequency of the base-ten series, in hertz (GEQ-3).
pub const REFERENCE_HERTZ: f64 = 1_000.0;
/// The base-ten octave ratio's exponent: 10^(3 ÷ 10) a band (GEQ-3).
pub const OCTAVE_EXPONENT: f64 = 0.3;
/// The bands.
pub const BANDS: usize = (LAST_BAND - FIRST_BAND + 1) as usize;
/// The most decibels a band is raised or cut (GEQ-3).
pub const MOST_DECIBELS: i32 = 12;
/// The gains of a band, whole decibels from −12 to +12.
pub const GAINS: usize = (2 * MOST_DECIBELS + 1) as usize;
/// One in Q29, the feedback's format (its largest, 2RM + g, is below 4).
pub const Q29: f64 = (1_u64 << 29) as f64;
/// One in Q30, the integrator gain's and the mix's format (each below 2).
pub const Q30: f64 = (1_u64 << 30) as f64;
/// One in Q31, the solution's format (it is below 1).
pub const Q31: f64 = (1_u64 << 31) as f64;
/// The largest magnitude a section's state keeps, `analog::LIMIT`, 2²⁹: a
/// tail is counted until a state at it would fall below one unit.
pub const LIMIT_BITS: f64 = 29.0;

/// The damping R of one octave between the half-gain points,
/// sinh(ln 2 ÷ 2) (Zavalishin, equation 4.20, Δ = 1 octave).
#[must_use]
pub fn damping_r() -> f64 {
    (LN_2 / 2.0).sinh()
}

/// Band `index`'s exact centre in hertz (GEQ-3).
#[must_use]
pub fn centre(index: usize) -> f64 {
    let x = FIRST_BAND + index as i32;
    REFERENCE_HERTZ * 10f64.powf(OCTAVE_EXPONENT * f64::from(x))
}

/// The prewarped integrator gain at `hertz`: the analogue frequency at
/// which a trapezoidal filter has the response the analogue filter has
/// there (Zavalishin, equation 3.13).
#[must_use]
pub fn warped(hertz: f64) -> f64 {
    (PI * hertz / RATE).tan()
}

/// M for `decibels` at the centre: the gain there is M⁻², so
/// M = 10^(−decibels ÷ 40).
#[must_use]
pub fn m_of(decibels: i32) -> f64 {
    10f64.powf(-f64::from(decibels) / 40.0)
}

/// One section's coefficients at a gain, as the kernel holds them: the
/// feedback 2RM + g in Q29, the solution in Q31 and the mix in Q30.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Coefficients {
    /// The feedback 2RM + g, Q29.
    pub feedback: i64,
    /// The loop's solution 1 ÷ (1 + 2RM g + g²), Q31.
    pub solution: i64,
    /// The mix (M⁻² − 1) · 2RM, Q30.
    pub mix: i64,
}

/// Band `index`'s integrator gain in Q30 and its coefficients at each gain,
/// −12 dB first.
///
/// # Panics
///
/// If the band's warped centre does not fit Q30 (below 2), which no centre
/// of the ten at the rates written does.
#[must_use]
pub fn band(index: usize) -> (i64, Vec<Coefficients>) {
    let g = warped(centre(index));
    assert!(g < 2.0, "g fits Q30");
    let r = damping_r();
    let sections = (-MOST_DECIBELS..=MOST_DECIBELS)
        .map(|decibels| {
            let m = m_of(decibels);
            let damping = 2.0 * r * m;
            let feedback = damping + g;
            let solution = 1.0 / (1.0 + damping * g + g * g);
            let mix = (m.powi(-2) - 1.0) * damping;
            assert!(feedback < 4.0 && solution < 1.0 && mix.abs() < 2.0, "each coefficient fits its format");
            Coefficients {
                feedback: (feedback * Q29).round() as i64,
                solution: (solution * Q31).round() as i64,
                mix: (mix * Q30).round() as i64,
            }
        })
        .collect();
    (((g * Q30).round()) as i64, sections)
}

/// The samples in which the slowest section rings down from a state at
/// `analog::LIMIT` to below one unit: the lowest band at +12 dB, whose
/// damping 2RM is the least. Its poles' envelope decays as
/// e^(−(2RM ÷ 2) ω t) with ω = 2 · rate · g in radians a second, a time
/// constant of 1 ÷ (2RM g) samples, and ln 2²⁹ time constants take a state
/// at the limit below a unit.
#[must_use]
pub fn ring_samples() -> u32 {
    let g = warped(centre(0));
    let least_damping = 2.0 * damping_r() * m_of(MOST_DECIBELS);
    let time_constant = 1.0 / (least_damping * g);
    let constants = (LIMIT_BITS * LN_2).ceil();
    (constants * time_constant).ceil() as u32
}

/// A whole number as Rust writes it readably: groups of three digits
/// joined by underscores from five digits on.
#[must_use]
pub fn grouped(value: i64) -> String {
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

/// The table file's text.
#[must_use]
pub fn text() -> String {
    let mut out = String::new();
    let w = &mut out;
    writeln!(w, "//! The coefficients of `graphicequaliser`'s ten band-shelving sections,").unwrap();
    writeln!(w, "//! written by `examples/graphicequaliser_tables.rs`: do not edit.").unwrap();
    writeln!(w, "//!").unwrap();
    writeln!(w, "//! Source: `neoteletext-common/docs/audio/graphicequaliser.md` GEQ-3 and").unwrap();
    writeln!(w, "//! GEQ-4 (DEC-8301 item 2): Zavalishin, \"The Art of VA Filter Design\"").unwrap();
    writeln!(w, "//! 2.1.2, equations 3.13, 4.14, 4.20 and 10.19, at {RATE} Hz, with").unwrap();
    writeln!(w, "//! R = sinh(ln 2 / 2) = {:.6}.", damping_r()).unwrap();
    writeln!(w).unwrap();
    writeln!(w, "use super::{{Band, Section}};").unwrap();
    writeln!(w).unwrap();
    writeln!(w, "/// Each band, lowest first: its integrator gain g in Q30, and for each").unwrap();
    writeln!(w, "/// whole decibel from -12 to +12 its section's feedback 2RM + g in Q29,").unwrap();
    writeln!(w, "/// the loop's solution 1 / (1 + 2RM g + g²) in Q31 and the mix").unwrap();
    writeln!(w, "/// (M⁻² - 1) 2RM in Q30.").unwrap();
    writeln!(w, "#[rustfmt::skip]").unwrap();
    writeln!(w, "pub const BANDS: [Band; {BANDS}] = [").unwrap();
    for index in 0..BANDS {
        let (gain, sections) = band(index);
        writeln!(
            w,
            "    // {:.2} Hz (x = {}): g = {:.6}.",
            centre(index),
            FIRST_BAND + index as i32,
            warped(centre(index))
        )
        .unwrap();
        writeln!(w, "    Band {{").unwrap();
        writeln!(w, "        gain: {},", grouped(gain)).unwrap();
        writeln!(w, "        sections: [").unwrap();
        for (decibels, section) in (-MOST_DECIBELS..=MOST_DECIBELS).zip(&sections) {
            writeln!(
                w,
                "            Section {{ feedback: {}, solution: {}, mix: {} }}, // {decibels:+} dB",
                grouped(section.feedback),
                grouped(section.solution),
                grouped(section.mix)
            )
            .unwrap();
        }
        writeln!(w, "        ],").unwrap();
        writeln!(w, "    }},").unwrap();
    }
    writeln!(w, "];").unwrap();
    writeln!(w).unwrap();
    let ring = ring_samples();
    writeln!(w, "/// Samples in which the slowest section, the lowest band at +12 dB, rings").unwrap();
    writeln!(
        w,
        "/// down from a state at `analog::LIMIT` to below one unit: {:.0} ms.",
        f64::from(ring) / RATE * 1_000.0
    )
    .unwrap();
    writeln!(w, "pub const RING_SAMPLES: u32 = {};", grouped(ring.into())).unwrap();
    out
}

fn main() {
    print!("{}", text());
}
