//! Each voice's ten octave band levels (DEC-8301 item 3.2), metered where
//! its peak is (RULE-32): what a port reports as a channel's `"bands"` to a
//! script that watches them. Each band is a fourth-order band-pass of two
//! two-pole state-variable sections (Zavalishin, "The Art of VA Filter
//! Design" 2.1.2, section 4.4), designed and tabulated by
//! `examples/spectrum_tables.rs` ([`tables`]); its level is the largest
//! magnitude of its output since it was last asked for.

use super::VOICES;
use crate::mixer::meter::PEAK_FULL_SCALE;

mod tables;

/// The octave bands a voice is metered in (DEC-8301 item 3.1): centres at
/// the exact base-ten octave midband frequencies 1,000 × 10^(3x ÷ 10)
/// hertz for x from −5 to 4, 31.62 hertz to 15.85 kilohertz (IEC 61260-1;
/// ISO 266's nominal 31.5 hertz to 16 kilohertz), lowest first.
pub const SPECTRUM_BANDS: usize = 10;

/// The bits of fraction a band's signal carries below a sample's unit.
/// Eight keep the lowest band's smallest step, g d of 0.0004 at 192 kHz
/// times a quiet signal, above the rounding a step is cut to, while a
/// full-scale input (2¹⁵ × 2⁸) times [`tables::STATE_GAIN_BOUND`] stays
/// within a word.
const FRACTION_BITS: u32 = 8;
/// The largest magnitude a band's input is held to, in its units.
const INPUT_LIMIT: i32 = (PEAK_FULL_SCALE as i32) << FRACTION_BITS;
/// What an input sample is multiplied by to give it [`FRACTION_BITS`].
const INPUT_SCALE: i32 = 1 << FRACTION_BITS;
/// The least input sample metered: the most negative of full scale.
const INPUT_LEAST: i32 = -(PEAK_FULL_SCALE as i32);
// Held there, no state passes its word: each reaches at most its impulse
// response's summed magnitude times the input.
const _: () = assert!(INPUT_LIMIT.checked_mul(tables::STATE_GAIN_BOUND).is_some(), "the states fit a word");
/// The shift from a product with a Q31 coefficient to the signal's units.
const Q31_SHIFT: u32 = 31;
/// The shift from a product with a Q30 coefficient to the signal's units.
const Q30_SHIFT: u32 = 30;

/// A two-pole section's coefficients, each in Q31 and below one for any
/// cutoff: with g the section's warped cutoff and Q its quality,
/// `solution` d = 1 ÷ (1 + g ÷ Q + g²), `gain` g d, and `square` g² d.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Section {
    solution: i32,
    gain: i32,
    square: i32,
}

/// A band's two sections and the gain between them, in Q30, that makes
/// the pair's gain one at the band's centre.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Band {
    sections: [Section; 2],
    between: i32,
}

impl Band {
    /// A band not metered at a rate: it passes nothing.
    const ABSENT: Self = Self { sections: [Section { solution: 0, gain: 0, square: 0 }; 2], between: 0 };
}

/// One rate's bands: the lowest `present` of them are metered.
struct Rate {
    hertz: u32,
    bands: &'static [Band; SPECTRUM_BANDS],
    present: usize,
}

/// `value` times `coefficient` over 2^`shift`, rounded down. Within the
/// bounds above it fits a word.
#[inline]
fn product(value: i32, coefficient: i32, shift: u32) -> i32 {
    let wide = i64::from(value).wrapping_mul(i64::from(coefficient)) >> shift;
    // The bound on the states holds the product within a word.
    wide as i32
}

/// One sample through a section; its band-pass output. Zavalishin's
/// band-pass form (section 4.4, page 111): y = d (g (x − s₂) + s₁), the
/// first integrator's state moving to 2y − s₁ and the second's by 2 g y.
/// With g multiplied in, y = d s₁ + g d (x − s₂) and g y = g d s₁ +
/// g² d (x − s₂), so that each coefficient is below one however high the
/// cutoff, where g alone reaches 21 for the top band at 44.1 kHz.
#[inline]
fn section(states: &mut [i32; 2], coefficients: &Section, input: i32) -> i32 {
    let [first, second] = *states;
    let fed = input.wrapping_sub(second);
    let band =
        product(first, coefficients.solution, Q31_SHIFT).wrapping_add(product(fed, coefficients.gain, Q31_SHIFT));
    let moved = product(first, coefficients.gain, Q31_SHIFT).wrapping_add(product(fed, coefficients.square, Q31_SHIFT));
    *states = [band.wrapping_add(band).wrapping_sub(first), second.wrapping_add(moved).wrapping_add(moved)];
    band
}

/// The band filters of every voice, and each band's largest magnitude
/// since it was last asked for, inline in the mixer.
#[derive(Clone, Debug)]
pub(super) struct Bank {
    bands: &'static [Band],
    /// Each voice's bands' four states: two for each section.
    states: [[[[i32; 2]; 2]; SPECTRUM_BANDS]; VOICES],
    /// Each voice's bands' largest output magnitude, in the band's units.
    peaks: [[u32; SPECTRUM_BANDS]; VOICES],
}

impl Bank {
    /// The bank for a mixer at `rate_hz`: no bands at a rate the tables
    /// were not made for.
    pub(super) fn new(rate_hz: u32) -> Self {
        let bands = tables::RATES
            .iter()
            .find(|rate| rate.hertz == rate_hz)
            .and_then(|rate| rate.bands.get(..rate.present))
            .unwrap_or_default();
        Self { bands, states: [[[[0; 2]; 2]; SPECTRUM_BANDS]; VOICES], peaks: [[0; SPECTRUM_BANDS]; VOICES] }
    }

    /// How many bands are metered, the lowest first.
    pub(super) fn present(&self) -> usize {
        self.bands.len()
    }

    /// Empties voice `voice`'s filters and its peaks.
    pub(super) fn clear(&mut self, voice: usize) {
        if let Some(states) = self.states.get_mut(voice) {
            *states = [[[0; 2]; 2]; SPECTRUM_BANDS];
        }
        if let Some(peaks) = self.peaks.get_mut(voice) {
            *peaks = [0; SPECTRUM_BANDS];
        }
    }

    /// Voice `voice`'s band peaks since this was last called, on the scale
    /// of a voice's peak, 0 to [`PEAK_FULL_SCALE`]; they start again from 0.
    pub(super) fn take(&mut self, voice: usize) -> [u16; SPECTRUM_BANDS] {
        let Some(peaks) = self.peaks.get_mut(voice) else { return [0; SPECTRUM_BANDS] };
        let taken = core::mem::take(peaks);
        taken.map(|peak| {
            u16::try_from((peak >> FRACTION_BITS).min(u32::from(PEAK_FULL_SCALE))).unwrap_or(PEAK_FULL_SCALE)
        })
    }

    /// Notes one output sample of voice `voice` in its bands.
    #[inline]
    pub(super) fn note(&mut self, voice: usize, value: i32) {
        let (Some(states), Some(peaks)) = (self.states.get_mut(voice), self.peaks.get_mut(voice)) else { return };
        let input = value.clamp(INPUT_LEAST, i32::from(PEAK_FULL_SCALE)).saturating_mul(INPUT_SCALE);
        for ((band, [first, second]), peak) in self.bands.iter().zip(states.iter_mut()).zip(peaks.iter_mut()) {
            let [lower, upper] = &band.sections;
            let middle = product(section(first, lower, input), band.between, Q30_SHIFT);
            let output = section(second, upper, middle);
            *peak = (*peak).max(output.unsigned_abs());
        }
    }
}

#[cfg(test)]
mod tests;
