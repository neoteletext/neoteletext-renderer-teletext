//! The tape's motion (design section 5), set once every 64 samples: the
//! time moving toward its setting by the inertia, the speed it gives, and
//! that speed wavering by wow and flutter.

use super::record::BUTTERWORTH_DAMPING;
use super::tables::FLUTTER_HARMONIC_PHASE;
use super::tape::BLOCK_SHIFT;
use crate::analog::filter::StateVariable;
use crate::analog::fixed::{accumulate, mul_high, reciprocal, scale};
use crate::analog::lfo::{Lfo, Shape};
use crate::analog::oscillator::Noise;

/// Bits of fraction of a time in samples.
///
/// Source: own choice: the longest time, 16,383 ms, is 786,384 samples,
/// below 2²⁰, so eight bits of fraction fit a word with its sign.
pub const TIME_BITS: u32 = 8;

/// Bits of fraction of the inertia's coefficients (`tables::INERTIA_*`).
const COEFFICIENT_BITS: u32 = 31;

/// Q31's one.
const ONE_Q31: i64 = 1 << 31;

/// The wow's two parts' weight, 0.7, in Q31.
///
/// Source: design section 5 (`wow = W × (0.7 sin(2π f_w t) + 0.7 n(t))`).
const WOW_SHARE: i32 = (ONE_Q31 * 7 / 10) as i32;
/// The flutter's fundamental's weight, 0.85, and its second harmonic's,
/// 0.35, in Q31.
///
/// Source: design section 5 (`flutter = F × (0.85 sin(2π f_f t) + 0.35
/// sin(4π f_f t + 1.1))`).
const FLUTTER_SHARES: (i32, i32) = ((ONE_Q31 * 85 / 100) as i32, (ONE_Q31 * 35 / 100) as i32);

/// The most the speed is moved either way by wow and flutter together,
/// Q31: a forty-first of it, so that the slowest speed is 40 ÷ 41 of the
/// set one and the tape holds 1.025 times the set time.
///
/// Source: design section 3 ("the ring holds the tape length times 1.025
/// (the most wow and flutter can slow the tape: 2.0 % plus 0.5 %)").
/// The design's sum takes each depth as the whole of its swing, but its
/// wow adds low-passed noise to the sine, whose peaks are unbounded; so
/// the sum is held here (own choice), which only the deepest settings
/// reach.
pub const MODULATION_LIMIT: i32 = (ONE_Q31 / 41) as i32;
/// The tape's length over the longest time: 41 ÷ 40, 1.025.
pub const SLOWEST: (u32, u32) = (41, 40);
const _: () = assert!(SLOWEST.0 * 1000 / SLOWEST.1 == 1025 && SLOWEST.0 - SLOWEST.1 == 1);

/// The seed of the wow's noise.
///
/// Source: own choice: any word but zero.
const WOW_SEED: u32 = 0x3C6E_F372;
/// The seed of the oscillators, which their sine does not use.
///
/// Source: own choice.
const OSCILLATOR_SEED: u32 = 1;

/// The right shift from the analogue blocks' control noise (from -2³⁰ to
/// 2³⁰) to Q28, inside the filter's bound.
const NOISE_SHIFT: u32 = 2;
/// The left shift that makes the upper word of a Q28 value times a Q24
/// gain (`tables::WOW_NOISE_GAIN`) a Q28 value.
const NOISE_GAIN_SHIFT: u32 = u32::BITS - 24;
/// The right shift from an oscillator's Q30 to Q28.
const SINE_SHIFT: u32 = 2;
/// The left shift that makes the upper word of a Q28 value times a Q31
/// depth a Q31 value.
const WOW_DEPTH_SHIFT: u32 = 31 + u32::BITS - 28 - 31;
/// The left shift that makes the upper word of a Q30 value times a Q31
/// depth a Q31 value.
const FLUTTER_DEPTH_SHIFT: u32 = 31 + u32::BITS - 30 - 31;

/// Wow and flutter: what moves the speed away from the set one.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Waver {
    wow: Lfo,
    noise: Noise,
    noise_filter: StateVariable,
    flutter: Lfo,
    /// The flutter's second harmonic, at twice its step, a phase ahead.
    harmonic: Lfo,
}

impl Waver {
    /// Wow and flutter at rest, their oscillators at the start of a cycle.
    pub fn new() -> Self {
        let sine = || {
            let mut lfo = Lfo::new(OSCILLATOR_SEED);
            lfo.set_shape(Shape::Sine);
            lfo
        };
        let mut harmonic = sine();
        // One step of the phase wanted, before both oscillators run with
        // the harmonic at twice the fundamental's step, keeps the
        // harmonic's phase twice the fundamental's plus that.
        harmonic.set_step(FLUTTER_HARMONIC_PHASE);
        let _ = harmonic.tick();
        Self { wow: sine(), noise: Noise::new(WOW_SEED), noise_filter: StateVariable::new(), flutter: sine(), harmonic }
    }

    /// One step at the control rate: `1 + wow + flutter` less one, in Q31,
    /// held to [`MODULATION_LIMIT`], for the wow's rate (a frequency step
    /// at the control rate), its noise's gain (Q24) and depth (Q31), and
    /// the flutter's rate and depth (design section 5).
    pub fn tick(
        &mut self,
        wow_rate: u32,
        noise_gain: u32,
        wow_depth: u32,
        flutter_rate: u32,
        flutter_depth: u32,
    ) -> i32 {
        self.wow.set_step(wow_rate);
        self.noise_filter.set(wow_rate, BUTTERWORTH_DAMPING);
        self.flutter.set_step(flutter_rate);
        self.harmonic.set_step(flutter_rate.wrapping_mul(2));

        let sine = self.wow.tick() >> SINE_SHIFT;
        let noise = self.noise_filter.tick(self.noise.tick_level() >> NOISE_SHIFT).low;
        let noise = mul_high(noise, noise_gain.cast_signed()) << NOISE_GAIN_SHIFT;
        let wow = scale(sine.saturating_add(noise), WOW_SHARE);
        let wow = mul_high(wow, wow_depth.cast_signed()) << WOW_DEPTH_SHIFT;

        let flutter =
            scale(self.flutter.tick(), FLUTTER_SHARES.0).saturating_add(scale(self.harmonic.tick(), FLUTTER_SHARES.1));
        let flutter = mul_high(flutter, flutter_depth.cast_signed()) << FLUTTER_DEPTH_SHIFT;

        wow.saturating_add(flutter).clamp(-MODULATION_LIMIT, MODULATION_LIMIT)
    }
}

/// The time and the speed it gives (design sections 3 and 5).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Speed {
    /// The set time and the time as it stands, in samples with
    /// [`TIME_BITS`] of fraction.
    wanted: i32,
    now: i32,
    /// What the inertia's one-pole holds below the time's last bit.
    fraction: u32,
    /// What a block's advance holds below a coordinate unit, Q16.
    carry: u32,
}

/// Bits of fraction a block's advance is computed with, carried from one
/// block to the next so that the speed is exact on average.
///
/// Source: own choice: the fraction carried keeps the speed's average to
/// within 2⁻¹⁶ of a coordinate unit a block, against the 87,381 units a
/// block advances at the longest time; whole units alone would leave the
/// longest time some samples long.
const CARRY_BITS: u32 = 16;
/// The mask of the carried fraction.
const CARRY_MASK: u64 = (1 << CARRY_BITS) - 1;
/// A block's advance at a time of one sample, in coordinate units with
/// [`CARRY_BITS`] of fraction, is 2^(30 + 6 + 16); at a time with
/// [`TIME_BITS`] of fraction, this many bits over the time.
const ADVANCE_BITS: u32 = 30 + BLOCK_SHIFT + CARRY_BITS + TIME_BITS;
/// The right shift from the reciprocal's 2⁶³ to [`ADVANCE_BITS`].
const ADVANCE_SHIFT: u32 = 63 - ADVANCE_BITS;

impl Speed {
    /// A time of `wanted` samples (with [`TIME_BITS`] of fraction),
    /// standing there.
    pub const fn new(wanted: i32) -> Self {
        Self { wanted, now: wanted, fraction: 0, carry: 0 }
    }

    /// Sets the time, which the inertia moves toward from where it stands.
    pub const fn set(&mut self, wanted: i32) {
        self.wanted = wanted;
    }

    /// The time moves to where it is set at once: the tape starts from
    /// rest, or from silence after it was idle.
    pub const fn settle(&mut self) {
        self.now = self.wanted;
        self.fraction = 0;
        self.carry = 0;
    }

    /// The longest of the set time and the time as it stands, in samples.
    pub fn longest(&self) -> u32 {
        (self.now.max(self.wanted).max(0).cast_unsigned()) >> TIME_BITS
    }

    /// One step of the inertia at the control rate, with coefficients in
    /// Q31 for a time shortening and lengthening: the time moves a share
    /// of the way to where it is set, each step's remainder carried so that
    /// it arrives exactly. Then the advance of the next block.
    pub fn tick(&mut self, shortening: u32, lengthening: u32, modulation: i32) -> u32 {
        let difference = self.wanted.wrapping_sub(self.now);
        let coefficient = if difference > 0 { lengthening } else { shortening };
        let moved = accumulate(difference, coefficient.cast_signed(), COEFFICIENT_BITS, &mut self.fraction);
        self.now = self.now.wrapping_add(moved);
        self.advance(modulation)
    }

    /// The advance of a block, its 64 samples' coordinate units: 64 ×
    /// 2³⁰ ÷ the time (design section 3: "the speed in coordinate units per
    /// sample is `2^30 ÷ (time in samples)`"), from the reciprocal of the
    /// time (`analog::fixed::reciprocal`), not a division; times `1 +
    /// modulation`. What falls below a unit is carried to the next block.
    pub fn advance(&mut self, modulation: i32) -> u32 {
        let time = self.now.max(1).cast_unsigned();
        let shift = time.leading_zeros();
        let inverse = u64::from(reciprocal(time << shift)) << shift;
        let nominal = inverse >> ADVANCE_SHIFT;
        // The advance is below 2⁴³ and the modulation below 2³¹: their
        // product needs more than 64 bits, once a block.
        let nominal = i128::from(nominal);
        let wavered = nominal.saturating_add(nominal.saturating_mul(i128::from(modulation)) >> 31);
        let total = u64::try_from(wavered).unwrap_or(0).saturating_add(u64::from(self.carry));
        self.carry = u32::try_from(total & CARRY_MASK).unwrap_or(0);
        u32::try_from(total >> CARRY_BITS).unwrap_or(u32::MAX)
    }
}
