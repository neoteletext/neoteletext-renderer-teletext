//! One band of a filter bank, and the follower that measures a band's
//! level (design sections 4 and 5).

use super::tables::{FULL_SCALE_BITS, RECTIFIER_SHIFT};
use super::{Band, LEVEL_LIMIT, Section};
use crate::analog::fixed::{mul_high, mul_high_unsigned, scale};
use crate::effects::FULL_SCALE;

// The rectifier's gain was made for this crate's full scale.
const _: () = assert!(FULL_SCALE == 1 << FULL_SCALE_BITS);

/// The largest magnitude a band's input is held to: four times an
/// effect's full scale, above the most any input reaches (the carrier's
/// channel, the own carrier's eight voices and the sibilance noise, each at
/// most full scale, section 7 and [`super::carrier`]). Held there, and the
/// sections being stable, no state passes its word: a section's states
/// reach at most the sum of its impulse response's magnitudes (below 16
/// for a Q of 10) times its input.
const INPUT_LIMIT: i32 = 4 * FULL_SCALE;
const _: () = assert!(INPUT_LIMIT <= i32::MAX >> 5);

/// The shift from the product of a state and a Q30 coefficient's upper
/// word to the state's units.
const Q30_SHIFT: u32 = 2;
/// The shift from the product of a state and a Q31 coefficient's upper
/// word to the state's units.
const Q31_SHIFT: u32 = 1;

/// One two-pole band-pass section: the state-variable filter of
/// [`crate::analog::filter::StateVariable`], the same equations
/// (Zavalishin, "The Art of VA Filter Design", equation 4.14), written for
/// its band-pass output alone, with its coefficients from [`super::tables`]:
/// four products a sample where the general filter, which gives every
/// output, holds every signal to its bound and carries each integrator's
/// fraction of a unit, takes nine.
///
/// The fractions are not carried: measured on oldvga, carrying them took
/// 7.8 ns a section, against 3.7 ns, which the ceiling of 120 µs a block
/// at 20 bands (DEC-7769 item 9) cannot afford across 80 sections. What is
/// lost is below a 16-bit sample: a signal carries 8 bits of fraction
/// below the sample's unit ([`crate::effects::FRACTION_BITS`]), so a step
/// cut to a unit is a 256th of a sample's unit; the lowest band
/// (g = 0.0065) is deaf only to signals below 1 ÷ g units, 0.6 of a
/// sample's unit, under the gate's default of −84 dBFS; and the
/// integrators' floors leave each band at most a fraction of a sample's
/// unit from zero, which the idle test then empties (design section 10).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct TwoPole {
    coefficients: Section,
    states: [i32; 2],
}

impl TwoPole {
    #[inline]
    fn tick(&mut self, input: i32) -> i32 {
        let Section { gain, feedback, solution } = self.coefficients;
        let [first, second] = self.states;
        // The high-pass output solves the loop; each integrator then moves
        // by twice g times what it integrates, and the band-pass output is
        // the first state moved by half that.
        let fed = input.wrapping_sub(mul_high(first, feedback) << Q30_SHIFT).wrapping_sub(second);
        let high = mul_high(fed, solution) << Q31_SHIFT;
        let half_step = mul_high(high, gain) << Q31_SHIFT;
        let band = first.wrapping_add(half_step);
        let second_step = mul_high(band, gain) << Q31_SHIFT;
        self.states = [band.wrapping_add(half_step), second.wrapping_add(second_step).wrapping_add(second_step)];
        band
    }
}

/// A fourth-order Butterworth band-pass: two two-pole band-pass sections,
/// one either side of the centre, with the gain that makes the pair's gain
/// one at the centre between them (design section 4).
///
/// The gain sits between the sections, not after them, so that what the
/// first passes to the second is never more than the first section's peak
/// (its Q, at most 10) times the input.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct BandPass {
    sections: [TwoPole; 2],
    /// The gain between the sections, Q31, below one.
    between: i32,
}

impl BandPass {
    /// Sets the band to `band`, keeping what it holds.
    pub fn set(&mut self, band: &Band) {
        for (section, coefficients) in self.sections.iter_mut().zip(band.sections) {
            section.coefficients = coefficients;
        }
        self.between = band.between;
    }

    /// One sample of `input`, held to [`INPUT_LIMIT`] by the caller
    /// ([`held`]), through the first section: what [`BandPass::second`]
    /// takes. The two halves are apart so that a bank can run each across
    /// all its bands in turn.
    #[inline]
    pub fn first(&mut self, input: i32) -> i32 {
        let [first, _] = &mut self.sections;
        first.tick(input)
    }

    /// The first section's output through the gain between and the second
    /// section: the band's output.
    #[inline]
    pub fn second(&mut self, middle: i32) -> i32 {
        let [_, second] = &mut self.sections;
        second.tick(scale(middle, self.between))
    }

    /// Empties the band.
    pub fn reset(&mut self) {
        for section in &mut self.sections {
            section.states = [0; 2];
        }
    }
}

/// A band's input held to [`INPUT_LIMIT`].
#[inline]
pub const fn held(input: i32) -> i32 {
    if input > INPUT_LIMIT {
        INPUT_LIMIT
    } else if input < -INPUT_LIMIT {
        -INPUT_LIMIT
    } else {
        input
    }
}

/// `value` times `keep`, a Q31 coefficient below one, rounded toward
/// zero: what a follower keeps of its distance from where it is going. A
/// distance is within ±2³⁰.
///
/// Rounded toward zero, the distance shrinks by at least a unit every
/// sample, so a follower arrives exactly, and a level falling to silence
/// reaches exact zero (Dattorro 1997, "Effect Design, Part 1", section
/// 1.3.4; effect-path.md section 8 item 2).
#[inline]
pub const fn kept(value: i32, keep: i32) -> i32 {
    let sign = select_mask(value < 0);
    let magnitude = scale(value.unsigned_abs().cast_signed(), keep);
    // The sign put back without a branch: (m ^ s) - s is -m where s is all
    // ones, and m where it is zero.
    (magnitude ^ sign).wrapping_sub(sign)
}

/// All ones where `condition` holds, zero where not: for choosing without a
/// branch.
#[inline]
pub const fn select_mask(condition: bool) -> i32 {
    (condition as i32).wrapping_neg()
}

/// The level of a band sample, rectified, in Q28, at the band's rectifier
/// gain ([`Keeps::rectifier`], in units of 2^-(32 − [`RECTIFIER_SHIFT`])),
/// held to [`LEVEL_LIMIT`].
#[inline]
pub const fn rectified(sample: i32, gain: u32) -> i32 {
    /// The upper word at which the level reaches its bound.
    const BOUND: u32 = LEVEL_LIMIT.cast_unsigned() >> RECTIFIER_SHIFT;
    // Rounded down, which for a magnitude is toward zero.
    let product = mul_high_unsigned(sample.unsigned_abs(), gain);
    if product >= BOUND { LEVEL_LIMIT } else { (product << RECTIFIER_SHIFT).cast_signed() }
}

/// `signal` at `gain`, a band's gain in Q28 within [`LEVEL_LIMIT`]: a
/// synthesis band's output. It is on no loop's path, so it rounds down,
/// the cheaper product; a gain of zero gives exact zero.
#[inline]
pub const fn banded(signal: i32, gain: i32) -> i32 {
    /// Q28 against the Q32 of the upper word.
    const SHIFT: u32 = 4;
    // A held input passes a band at most 16 times over, inside 2²⁹, and a
    // gain is within 2²⁹: the upper word is within 2²⁶ and the shift fits.
    mul_high(signal, gain) << SHIFT
}

/// What a follower keeps of its distance each sample, Q31, for each way
/// and stage, and its band's rectifier gain.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Keeps {
    /// The rectifier's gain: [`super::tables::RECTIFIER_GAIN`] at the follower's
    /// calibration ([`super::tables::FOLLOWER`]), so that a full-scale sine
    /// at the band's centre settles at a level of one.
    pub rectifier: u32,
    /// The first stage, rising.
    pub attack: i32,
    /// The first stage, falling.
    pub release: i32,
    /// The second stage, either way.
    pub smooth: i32,
}

/// A two-stage envelope follower (design section 5): a one-pole with an
/// attack and a release toward the rectified band, then a one-pole that
/// smooths what ripple is left. Levels are in Q28, never negative.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Follower {
    first: i32,
    second: i32,
}

impl Follower {
    /// One sample of the rectified band: the level.
    #[inline]
    pub fn tick(&mut self, rectified: i32, keeps: &Keeps) -> i32 {
        // Chosen by a mask, not a branch: the rectified band crosses the
        // level twice a cycle, which no predictor follows.
        let rising = select_mask(rectified > self.first);
        let keep = (keeps.attack & rising) | (keeps.release & !rising);
        self.first = rectified.wrapping_add(kept(self.first.wrapping_sub(rectified), keep));
        self.second = self.first.wrapping_add(kept(self.second.wrapping_sub(self.first), keeps.smooth));
        self.second
    }
}

/// `level` (Q28) times `gain` (Q24), held to [`LEVEL_LIMIT`]: a band's gain
/// from its level and the sensitivity (design section 3 stage 9).
#[inline]
pub const fn sensitised(level: i32, gain: i32) -> i32 {
    /// The Q24 of the gain against the Q32 of the product's upper word.
    const SHIFT: u32 = 8;
    /// The upper word at which the result reaches the bound.
    const BOUND: i32 = LEVEL_LIMIT >> SHIFT;
    let product = mul_high(level, gain);
    if product >= BOUND { LEVEL_LIMIT } else { product << SHIFT }
}
