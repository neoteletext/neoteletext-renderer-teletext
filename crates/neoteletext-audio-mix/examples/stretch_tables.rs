//! Writes `src/stretch/tables.rs`, the time stretcher's crossfade curve
//! (DEC-8301 item 1.5), to standard output:
//!
//! `cargo run -p neoteletext-audio-mix --example stretch_tables > crates/neoteletext-audio-mix/src/stretch/tables.rs`
//!
//! The curve is the rising half of a raised-cosine (Hann) window,
//! sin²(π t ÷ 2) for t from 0 to 1, in [`CROSSFADE_POINTS`] + 1 points.
//! Two frames overlapped by half under a Hann window sum to a constant
//! (the window's halves are sin² and cos², whose sum is one), which is why
//! the stretcher's frames are overlapped by half under it. The stretcher
//! fades the next frame in by this curve and the previous one out by its
//! complement, unity less the curve, so that the weights sum to unity
//! exactly in integers whatever rounding the table holds. The sine is
//! computed here, so that the stretcher has none (REQ-GEN-016).

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a table generator working in f64 on small integers"
)]

use core::f64::consts::FRAC_PI_2;
use std::fmt::Write as _;

/// Intervals of the curve: its points are at t = k ÷ 256. Enough that a
/// straight line between two points is within one unit of the curve's
/// 2¹⁵ (the curve's second derivative is at most π²/2, so the error
/// between points is at most π²/2 × (1/256)² ÷ 8 × 2¹⁵, 0.03 of a unit).
pub const CROSSFADE_POINTS: usize = 256;
/// Unity in the curve's fixed point, Q15: the same as the stretcher's
/// `CROSSFADE_UNITY`.
pub const UNITY: f64 = 32_768.0;

/// The curve, its points from t = 0 to t = 1.
#[must_use]
pub fn crossfade() -> Vec<u16> {
    (0..=CROSSFADE_POINTS)
        .map(|point| {
            let t = point as f64 / CROSSFADE_POINTS as f64;
            ((FRAC_PI_2 * t).sin().powi(2) * UNITY).round() as u16
        })
        .collect()
}

/// The table file, as Rust.
#[must_use]
pub fn source() -> String {
    let mut out = String::new();
    let w = &mut out;
    writeln!(w, "//! The time stretcher's crossfade curve, written by").unwrap();
    writeln!(w, "//! `examples/stretch_tables.rs`: do not edit.").unwrap();
    writeln!(w).unwrap();
    writeln!(w, "/// Intervals of [`CROSSFADE`]: its points are at t = k ÷ {CROSSFADE_POINTS}.").unwrap();
    writeln!(w, "pub const CROSSFADE_POINTS: usize = {CROSSFADE_POINTS};").unwrap();
    writeln!(w, "/// sin²(π t ÷ 2) at t = k ÷ {CROSSFADE_POINTS} for k from 0 to {CROSSFADE_POINTS}, in Q15:").unwrap();
    writeln!(w, "/// the rising half of a Hann window, from 0 to 32,768.").unwrap();
    writeln!(w, "#[rustfmt::skip]").unwrap();
    writeln!(w, "pub const CROSSFADE: [u16; CROSSFADE_POINTS + 1] = [").unwrap();
    for row in crossfade().chunks(12) {
        let row: Vec<String> = row.iter().map(u16::to_string).collect();
        writeln!(w, "    {},", row.join(", ")).unwrap();
    }
    writeln!(w, "];").unwrap();
    out
}

fn main() {
    print!("{}", source());
}
