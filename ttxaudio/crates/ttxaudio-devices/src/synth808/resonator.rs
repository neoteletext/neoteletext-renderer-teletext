//! The bridged-T resonator: the circuit five of the voices ring with, an
//! op-amp whose non-inverting input is driven and whose feedback is a
//! bridged T (two capacitors in series from the inverting input to the
//! output, a resistor across them, and a resistor from their centre to
//! ground), with, in some voices, a second resistor into the centre from
//! an inverted copy of the output.
//!
//! # Its equations
//!
//! With `Ca` the capacitor on the inverting input's side, `Cb` the one on
//! the output's, `Rf` the resistor across them, `G1` the conductance from
//! the centre to ground and a return of gain `-β` through `Rr` (`Gr =
//! 1/Rr`), an ideal op-amp gives, from the currents at the inverting input
//! and at the centre, the output
//!
//! `o = e + e · n1 s / (k2 s² + k1 s + k0)`
//!
//! with `k2 = Ca Cb Rf`, `k1 = Cb + Ca (1 - β Rf / Rr)`, `k0 = G1 + Gr` and
//! `n1 = Ca Rf (G1 + (1 + β) Gr)`: the input, and a two-pole band-pass
//! of it. Its frequency is `√(k0 / k2)` and its envelope falls as
//! `e^(-t k1 / (2 k2))`. Without a return (`Gr = 0`) this is the service
//! notes' figure 11 (specification section 4: f = 1/(2π√(R1 R2 C1 C2)));
//! with the toms' return of gain one through a resistor equal to `Rf`,
//! `k1` is `Cb` alone, so that the decay depends on `Ca` alone: 211 ms to
//! a tenth for the low tom's .056 µF, which the validation measures (211
//! to 216 ms). The derivation is this module's own, from the schematics'
//! values; every voice's figures computed by it are checked against the
//! validation in the voice's module.
//!
//! # How it is run
//!
//! The band-pass is two integrators in a loop, a Chamberlin
//! state-variable filter, with gains that need not be equal: the low
//! state moves by `Fb · band` each sample and the band state by `H e -
//! Fa · low - Fb d · band`, so that `Fa Fb = (T ω0)²`. `Fb` is fixed at
//! the resonator's own frequency and `Fa` is proportional to `k0`, the
//! centre's conductance, so that a sweep of that conductance (the bass
//! drum's pitch transistor, the toms' diodes) is a product with no square
//! root. The low state is then proportional to the voltage across the
//! input side's capacitor, which the circuit keeps when the conductance
//! changes: with `y` the band-pass part of the output, that voltage is
//! `-(y' + y k1/k2) Cb / k0` (from the currents at the centre), which is
//! the low state times a constant whatever `k0` is. A switch of the
//! conductance, as Q43's, leaves it where it was. At 192 kHz the loop's pitch is sharp of the analogue one by
//! `(ωT)² / 24` of itself: 0.03 % at 2.5 kHz, the highest any voice rings.
//!
//! Each state carries the fraction of a unit its products leave, so what
//! it adds up is exact however slowly it moves
//! ([`accumulate`]).

use crate::analog::fixed::{accumulate, limit};

use super::law::RATE;

/// Picofarads, ohms and picosiemens: a picosiemens is 10⁻¹² S, so a
/// conductance is `PICO / ohms` of them.
const PICO: u128 = 1_000_000_000_000;
/// Bits of fraction kept of ω² while it is worked out.
const OMEGA_SQUARED_BITS: u32 = 20;
/// Fraction bits of a step's square, Q62, before its root is taken.
const SQUARE_BITS: u32 = 62;
/// The fixed point of the loop's gains: Q31.
const LOOP_BITS: u32 = 31;
/// The fixed point of the input's gain: Q28.
const INPUT_BITS: u32 = 28;
/// The fixed point of a return's gain: Q16.
pub const RETURN_BITS: u32 = 16;
/// A return's gain of one.
pub const RETURN_ONE: i32 = 1 << RETURN_BITS;

/// A bridged-T's parts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Parts {
    /// The capacitor on the inverting input's side, in picofarads.
    pub input_side: u32,
    /// The capacitor on the output's side, in picofarads.
    pub output_side: u32,
    /// The resistor across the two, in ohms.
    pub across: u32,
    /// The resistance from the centre to ground, in ohms.
    pub centre: u32,
    /// The resistor from the inverted output to the centre, in ohms; 0
    /// for none.
    pub returned: u32,
    /// The gain of that inversion, in Q16 ([`RETURN_ONE`] is one).
    pub return_gain: i32,
}

/// What a resonator is run with: the loop's gains, worked out from its
/// [`Parts`] where a control changes, never for each sample.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Coefficients {
    /// `Fa`, Q31, at the centre's own conductance.
    pub low: i32,
    /// `Fb`, Q31.
    pub band: i32,
    /// `Fb · d`, Q31: the loss of each sample; negative where the circuit
    /// would grow.
    pub loss: i32,
    /// `Fb · G`, Q28: the input's gain into the band state.
    pub input: i32,
}

/// `PICO / ohms`, or nothing for no resistor.
const fn picosiemens(ohms: u32) -> u128 {
    match PICO.checked_div(ohms as u128) {
        Some(value) => value,
        None => 0,
    }
}

/// `(T ω0)²` in Q62 for the parts' centre conductance `conductance` in
/// picosiemens.
const fn step_squared(parts: &Parts, conductance: u128) -> u128 {
    let product =
        (parts.input_side as u128).saturating_mul(parts.output_side as u128).saturating_mul(parts.across as u128);
    // ω² = G / (Rf Ca Cb), with G in picosiemens and C in picofarads:
    // the two 10⁻¹² meet in one PICO.
    let omega_squared =
        match conductance.saturating_mul(PICO).saturating_mul(1 << OMEGA_SQUARED_BITS).checked_div(product) {
            Some(value) => value,
            None => 0,
        };
    let rate_squared = (RATE as u128).saturating_mul(RATE as u128);
    match omega_squared.saturating_mul(1 << (SQUARE_BITS - OMEGA_SQUARED_BITS)).checked_div(rate_squared) {
        Some(value) => value,
        None => 0,
    }
}

/// The return's conductance times `β`, and the conductance itself, in
/// picosiemens.
const fn returned(parts: &Parts) -> (u128, u128) {
    let conductance = picosiemens(parts.returned);
    let gain = parts.return_gain.unsigned_abs() as u128;
    (conductance.saturating_mul(gain) >> RETURN_BITS, conductance)
}

/// A value held to a non-negative `i32`.
const fn unsigned_word(value: u128) -> i32 {
    if value > i32::MAX as u128 { i32::MAX } else { value as i32 }
}

/// [`PICO`], signed.
const PICO_SIGNED: i128 = 1_000_000_000_000;
const _: () = assert!(PICO_SIGNED.unsigned_abs() == PICO);

/// A value held to an `i32`.
const fn word(value: i128) -> i32 {
    if value > i32::MAX as i128 {
        i32::MAX
    } else if value < i32::MIN as i128 {
        i32::MIN
    } else {
        value as i32
    }
}

impl Coefficients {
    /// The loop of `parts`, with `Fb` at the frequency of the centre's
    /// own conductance.
    #[must_use]
    pub const fn of(parts: &Parts) -> Self {
        let (scaled_return, return_conductance) = returned(parts);
        let centre = picosiemens(parts.centre);
        let squared = step_squared(parts, centre.saturating_add(return_conductance));
        let band = squared.isqrt();
        let low = match squared.checked_div(band) {
            Some(value) => value,
            None => 0,
        };
        // k1 / k2 · T = (Cb + Ca (1 - β Rf / Rr)) / (Ca Cb Rf RATE), the
        // return's share worked out over Rr · 2^16.
        let (input_side, output_side) = (parts.input_side as i128, parts.output_side as i128);
        let product = input_side.saturating_mul(output_side).saturating_mul(parts.across as i128);
        let (numerator, denominator) = if parts.returned == 0 {
            (input_side.saturating_add(output_side), product)
        } else {
            let scale = (parts.returned as i128).saturating_mul(RETURN_ONE as i128);
            let back = input_side.saturating_mul(parts.return_gain as i128).saturating_mul(parts.across as i128);
            (
                input_side.saturating_add(output_side).saturating_mul(scale).saturating_sub(back),
                product.saturating_mul(scale),
            )
        };
        let loss = match numerator
            .saturating_mul(PICO_SIGNED)
            .saturating_mul(1 << LOOP_BITS)
            .checked_div(denominator.saturating_mul(RATE as i128))
        {
            Some(value) => word(value),
            None => 0,
        };
        // Fb G = T (G1 + (1 + β) Gr) / Cb.
        let drive = centre.saturating_add(return_conductance).saturating_add(scaled_return);
        let input = match drive
            .saturating_mul(1 << INPUT_BITS)
            .checked_div((parts.output_side as u128).saturating_mul(RATE as u128))
        {
            Some(value) => unsigned_word(value),
            None => 0,
        };
        Self { low: unsigned_word(low), band: unsigned_word(band), loss, input }
    }

    /// `Fa` and the input's gain for another conductance from the centre to
    /// ground, `centre` ohms, with `Fb` and the loss kept: the same
    /// resonator with a part switched across its centre.
    #[must_use]
    pub const fn with_centre(self, parts: &Parts, centre: u32) -> Self {
        let mut other = *parts;
        other.centre = centre;
        let (scaled_return, return_conductance) = returned(&other);
        let conductance = picosiemens(centre).saturating_add(return_conductance);
        let squared = step_squared(&other, conductance);
        let low = match squared.checked_div(if self.band > 0 { self.band.unsigned_abs() as u128 } else { 0 }) {
            Some(value) => unsigned_word(value),
            None => 0,
        };
        let drive = conductance.saturating_add(scaled_return);
        let input = match drive
            .saturating_mul(1 << INPUT_BITS)
            .checked_div((parts.output_side as u128).saturating_mul(RATE as u128))
        {
            Some(value) => unsigned_word(value),
            None => 0,
        };
        Self { low, input, ..self }
    }
}

/// The resonator's band-pass: two states and what each holds below a unit.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Resonator {
    low: i32,
    band: i32,
    fractions: [u32; 4],
}

impl Resonator {
    /// A resonator at rest.
    #[must_use]
    pub const fn new() -> Self {
        Self { low: 0, band: 0, fractions: [0; 4] }
    }

    /// One sample of input `input`, with the loop's gains `coefficients`
    /// and `Fa` given as `low` (the coefficients' own, or swept): the
    /// band-pass part of the output, which the voice adds to its input.
    /// Its band is held to `rail` either way, as the op-amp's output is.
    #[inline]
    pub fn tick(&mut self, input: i32, coefficients: &Coefficients, low: i32, rail: i32) -> i32 {
        let [low_fraction, input_fraction, back_fraction, loss_fraction] = &mut self.fractions;
        self.low = limit(self.low.wrapping_add(accumulate(self.band, coefficients.band, LOOP_BITS, low_fraction)));
        let driven = accumulate(input, coefficients.input, INPUT_BITS, input_fraction);
        let back = accumulate(self.low, low, LOOP_BITS, back_fraction);
        let lost = accumulate(self.band, coefficients.loss, LOOP_BITS, loss_fraction);
        self.band = self
            .band
            .saturating_add(driven)
            .saturating_sub(back)
            .saturating_sub(lost)
            .clamp(rail.saturating_neg(), rail);
        self.band
    }

    /// Adds `value` to the band state, held to `rail`: a second input,
    /// already scaled to the state.
    #[inline]
    pub fn push(&mut self, value: i32, rail: i32) {
        self.band = self.band.saturating_add(value).clamp(rail.saturating_neg(), rail);
    }

    /// Whether both states are below `quiet` in magnitude.
    #[must_use]
    pub const fn quiet(&self, quiet: i32) -> bool {
        self.low.unsigned_abs() < quiet.unsigned_abs() && self.band.unsigned_abs() < quiet.unsigned_abs()
    }
}
