//! The diode ladder: a four-pole low-pass whose stages are pairs of diodes
//! with a capacitor across each rung, driven by a differential pair at its
//! foot and read across its top capacitor.
//!
//! # The circuit's equations
//!
//! Each arm of the ladder carries half the ladder's current, more or less
//! what the pair at the foot steers into it, and the voltage across a pair
//! of diodes is the logarithm of the ratio of its two currents. With every
//! voltage counted in units of twice the thermal voltage, which is
//! [`UNIT`] here, the capacitors' voltages u₁ (the lowest) to u₄ follow
//!
//! ```text
//! du₁/dt = w₁ (tanh(x)       - tanh(u₁ - u₂))
//! du₂/dt = w  (tanh(u₁ - u₂) - tanh(u₂ - u₃))
//! du₃/dt = w  (tanh(u₂ - u₃) - tanh(u₃ - u₄))
//! du₄/dt = w  (tanh(u₃ - u₄) - tanh(u₄))
//! ```
//!
//! where x is the voltage across the pair's inputs, w = I / (4 Vt C) for a
//! ladder current I, a thermal voltage Vt and a capacitor C, and w₁ is w
//! for the lowest capacitor. Unlike the transistor ladder's, the stages
//! load one another: each term is the current of one pair of diodes, and
//! it charges the capacitor below as it discharges the one above.
//!
//! Source: Marco Civolani and Federico Fontana, "A nonlinear digital model
//! of the EMS VCS3 voltage-controlled filter" (DAFx-08), equations 14 to
//! 19, with one pair of diodes at the top of each arm and each diode's
//! emission coefficient at one, as a transistor wired as a diode has it;
//! Timothy Stinchcombe, "Diode ladder filters", whose transfer function for
//! a lowest capacitor of half the others, 1 / (8 a⁴C⁴s⁴ + 32 a³C³s³ +
//! 40 a²C²s² + 16 aCs + 1) with a = 2 Vt / I, is these equations made
//! straight (1 / (2 a C) is w).
//!
//! # What reads it, and what closes the loop
//!
//! The top capacitor is read by an amplifier through coupling capacitors,
//! and that amplifier's input draws current from the ladder's top: a
//! resistor in series with a capacitor across u₄, the amplifier seeing the
//! voltage across the resistor ([`DiodeLadder::set_reader`]). Where the
//! ladder's current is small, that load is a large share of it and takes
//! resonance away.
//!
//! Resonance is whatever the instrument feeds back from what the amplifier
//! reads to the pair's other input. That path is the instrument's own, and
//! a delay of one sample in it would move a resonance that stands a
//! fraction of a degree from oscillation. So [`DiodeLadder::tick`] takes
//! the path as a function: what is subtracted from the input for a given
//! reading, at this instant; and solves the ladder and the path together.
//!
//! # The method
//!
//! As [`super::filter`]'s: every integrator trapezoidal (Zavalishin, "The
//! Art of VA Filter Design", rev. 2.1.2, section 3.9), each `tanh(v)`
//! written `v - e(v)` with the excess `e` taken as known, the equations
//! that are then linear solved exactly, and the excesses read again from
//! the solution: [`PASSES`] times in all, the first from the excesses of
//! the sample before. The linear equations are three-term, each stage
//! with its neighbours, and are solved by elimination from the top
//! (Zavalishin, section 5.10, solves the same ladder so); the path's
//! answer is taken as a straight line of the slope the caller gives
//! through the value its function gives, so that a path that is a straight
//! line is solved exactly.
//!
//! # Bounds
//!
//! Every parameter value is valid. The cutoff is held to a quarter of the
//! sampling rate and, below that, to where the lowest stage's integrator
//! gain would reach one; the slope to [`SLOPE_LIMIT`]; every state to
//! [`LIMIT`](super::LIMIT). Setting the cutoff costs five quotients by
//! [`ratio`], and no division.

use super::STEP_LIMIT;
use super::filter::{ONE_Q28, PASSES, SATURATION, excess, warp};
use super::fixed::{accumulate, integrate, limit, mul_high, ratio, scale};

/// Twice the thermal voltage, as a signal: the voltage across a pair of
/// diodes, or across the inputs of a differential pair, at which its
/// current is `tanh(1)` of all it can be. It is the level
/// [`excess`] bends at.
pub const UNIT: i32 = SATURATION;

/// Stages of the ladder.
const STAGES: usize = 4;
/// One in Q31, less a unit.
const ONE_Q31: i32 = i32::MAX;
/// One in Q29, the fixed point the denominators are gathered in: the
/// largest, 1 + 2g + m, is below four.
const ONE_Q29: u32 = 1 << 29;
/// The right shift from a Q31 number to Q29.
const TO_Q29: u32 = 2;
/// One in Q25: the fixed point of a Q31 share times a Q26 slope.
const ONE_Q25: u32 = 1 << (31 + SLOPE_BITS - 32);

/// Fraction bits of a slope.
pub const SLOPE_BITS: u32 = 26;
/// The largest slope [`DiodeLadder::tick`] takes: 32, less a unit. The
/// ladder with a lowest capacitor of half the others oscillates at 17
/// (Stinchcombe: s⁴ + 2^(11/4) s³ + 10 √2 s² + 2^(13/4) s + 1 + k has
/// roots on the imaginary axis at k = 17).
pub const SLOPE_LIMIT: i32 = i32::MAX;
/// The left shift from the upper word of a product by a slope to the
/// product.
const SLOPE_SHIFT: u32 = 32 - SLOPE_BITS;

/// The largest ratio of the other capacitors to the lowest, in Q28.
///
/// Source: own choice: the fixed point's room.
pub const BOTTOM_LIMIT: i32 = 4 * ONE_Q28;

/// `value * slope` for a slope in Q26, held to [`LIMIT`](super::LIMIT)
/// either way.
#[inline]
#[must_use]
pub const fn steepen(value: i32, slope: i32) -> i32 {
    /// The product at which the result reaches the bound.
    const BOUND: i32 = super::LIMIT >> SLOPE_SHIFT;
    let product = mul_high(value, slope);
    if product >= BOUND {
        super::LIMIT
    } else if product <= -BOUND {
        -super::LIMIT
    } else {
        product << SLOPE_SHIFT
    }
}

/// One over a denominator in Q29 that is at least one, in Q31.
#[inline]
const fn inverse(denominator: u32) -> i32 {
    (ratio(ONE_Q29, denominator) >> 1).cast_signed()
}

/// g = G / (1 - G) in Q31 for G = g / (1 + g) in Q31 below a half.
#[inline]
const fn unwarp(warped: i32) -> i32 {
    let warped = warped.cast_unsigned();
    (ratio(warped, ONE_Q31.cast_unsigned().wrapping_sub(warped)) >> 1).cast_signed()
}

/// What [`DiodeLadder::tick`] gives.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Top {
    /// The voltage across the top capacitor.
    pub top: i32,
    /// What the amplifier that reads it sees: the same, less what its
    /// coupling capacitors hold ([`DiodeLadder::set_reader`]).
    pub read: i32,
}

/// The diode ladder.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct DiodeLadder {
    /// The ratio of the other capacitors to the lowest, in Q28.
    bottom: i32,
    /// The integrator gain g of the upper stages and g₁ of the lowest, in
    /// Q31, and the most g may be for g₁ to stay below one.
    gain: i32,
    bottom_gain: i32,
    gain_limit: i32,
    /// The reader: G of its coupling capacitors' corner, its load's
    /// integrator gain, and that gain over 1 + the coupling's, all in Q31.
    coupling_gain: i32,
    load_gain: i32,
    load: i32,
    /// What the elimination divides by, as reciprocals in Q31, from the
    /// lowest stage to the top.
    inverses: [i32; STAGES],
    /// How much of each stage reaches the next: the lowest's share of the
    /// pair's current, then each upper stage's of the stage below, in Q31.
    shares: [i32; STAGES],
    /// How much of the pair's current reaches the top in the same sample,
    /// in Q31.
    through: i32,
    /// The slope the loop was last closed for, and one over one and the
    /// loop's gain within a sample, in Q31.
    slope: i32,
    closure: i32,
    states: [i32; STAGES],
    fractions: [u32; STAGES],
    /// What the coupling capacitors hold, and the fractions of it and of
    /// the load's charge.
    coupled: i32,
    coupled_fraction: u32,
    load_fraction: u32,
    /// The excess of the pair's input and of each pair of diodes, as last
    /// read, and the reading they were read at.
    excesses: [i32; STAGES + 1],
    read: i32,
}

impl Default for DiodeLadder {
    fn default() -> Self {
        Self::new()
    }
}

impl DiodeLadder {
    /// A ladder at rest, closed, its four capacitors equal and nothing
    /// reading it but an amplifier that draws no current.
    #[must_use]
    pub const fn new() -> Self {
        let mut ladder = Self {
            bottom: ONE_Q28,
            gain: 0,
            bottom_gain: 0,
            gain_limit: ONE_Q31,
            coupling_gain: 0,
            load_gain: 0,
            load: 0,
            inverses: [ONE_Q31; STAGES],
            shares: [0; STAGES],
            through: 0,
            slope: 0,
            closure: ONE_Q31,
            states: [0; STAGES],
            fractions: [0; STAGES],
            coupled: 0,
            coupled_fraction: 0,
            load_fraction: 0,
            excesses: [0; STAGES + 1],
            read: 0,
        };
        ladder.solve();
        ladder
    }

    /// Sets the ratio of each of the three upper capacitors to the lowest,
    /// in Q28, held between one and [`BOTTOM_LIMIT`]: one for four equal
    /// capacitors, two for a lowest of half the others. It divides, and
    /// belongs where an instrument is made.
    pub fn set_bottom(&mut self, ratio: i32) {
        self.bottom = ratio.clamp(ONE_Q28, BOTTOM_LIMIT);
        // g₁ = g × ratio stays below one.
        let limit = (i64::from(ONE_Q31) << 28).checked_div(i64::from(self.bottom)).unwrap_or(0);
        self.gain_limit = i32::try_from(limit).unwrap_or(ONE_Q31).saturating_sub(1);
        self.set_gain(self.gain);
    }

    /// Sets what reads the top capacitor: a resistor R in series with a
    /// capacitor Cc across it. `load` is the frequency step of 1 / (2 pi R
    /// C), C being an upper capacitor of the ladder, and `coupling` that
    /// of 1 / (2 pi R Cc), each held to a quarter of the sampling rate.
    /// Both at zero, as a ladder is made, nothing is drawn and the reading
    /// is the top capacitor's voltage.
    pub fn set_reader(&mut self, load: u32, coupling: u32) {
        self.coupling_gain = warp(coupling, STEP_LIMIT);
        self.load_gain = unwarp(warp(load, STEP_LIMIT.wrapping_sub(1)));
        // m = g(load) / (1 + g(coupling)), and 1 / (1 + g) is 1 - G.
        self.load = scale(self.load_gain, ONE_Q31.wrapping_sub(self.coupling_gain));
        self.solve();
    }

    /// Sets the cutoff: the frequency step of w / (2 pi), the rate of each
    /// upper stage (for a lowest capacitor of half the others, the
    /// resonance comes at the square root of two times it). It is held to
    /// a quarter of the sampling rate and to where the lowest stage's
    /// gain would reach one.
    pub fn set(&mut self, cutoff: u32) {
        // Short of a quarter of the rate, where g would be one.
        self.set_gain(unwarp(warp(cutoff, STEP_LIMIT.wrapping_sub(1))));
    }

    fn set_gain(&mut self, gain: i32) {
        self.gain = gain.clamp(0, self.gain_limit);
        self.bottom_gain = mul_high(self.gain, self.bottom) << 4;
        self.solve();
    }

    /// The elimination's coefficients for the gains as they stand
    /// (Zavalishin, section 5.10): from the top, each stage's output as a
    /// share of the stage below and a part that is known.
    const fn solve(&mut self) {
        let (g, g1) = (self.gain, self.bottom_gain);
        let (gq, g1q) = (g.cast_unsigned() >> TO_Q29, g1.cast_unsigned() >> TO_Q29);
        // (1 + 2g + m) u₄ - g u₃ = r₄.
        let c4 = inverse(ONE_Q29.wrapping_add(gq.wrapping_mul(2)).wrapping_add(self.load.cast_unsigned() >> TO_Q29));
        let a4 = scale(g, c4);
        // (1 + 2g - g a) u - g (the stage below) = r, a the share above.
        let c3 = inverse(ONE_Q29.wrapping_add(gq.wrapping_mul(2)).wrapping_sub(scale(g, a4).cast_unsigned() >> TO_Q29));
        let a3 = scale(g, c3);
        let c2 = inverse(ONE_Q29.wrapping_add(gq.wrapping_mul(2)).wrapping_sub(scale(g, a3).cast_unsigned() >> TO_Q29));
        let a2 = scale(g, c2);
        // (1 + g₁ - g₁ a₂) u₁ = r₁ + g₁ (the pair's current).
        let c1 = inverse(ONE_Q29.wrapping_add(g1q).wrapping_sub(scale(g1, a2).cast_unsigned() >> TO_Q29));
        let a1 = scale(g1, c1);
        self.inverses = [c1, c2, c3, c4];
        self.shares = [a1, a2, a3, a4];
        self.through = scale(scale(scale(a1, a2), a3), a4);
        self.close(self.slope);
    }

    /// One over one and the gain around the loop within a sample, for a
    /// path of `slope`.
    const fn close(&mut self, slope: i32) {
        self.slope = slope;
        // G × slope in Q25, where 32 is still inside a word, times what
        // the reader passes.
        let around = scale(mul_high(self.through, slope), ONE_Q31.wrapping_sub(self.coupling_gain));
        let denominator = ONE_Q25.wrapping_add(around.cast_unsigned());
        self.closure = (ratio(ONE_Q25, denominator) >> 1).cast_signed();
    }

    /// One sample. `input` is the voltage at the pair's one input;
    /// `feedback` gives what stands at its other input, which is
    /// subtracted, for a reading of the top ([`Top::read`]) at this
    /// instant, and must change nothing: it is asked [`PASSES`] times.
    /// `slope` is how much its answer rises for a rise of the reading, in
    /// Q26, held between zero and [`SLOPE_LIMIT`]: exact for a path that
    /// is a straight line, and for any other the nearer the better.
    #[inline]
    pub fn tick(&mut self, input: i32, slope: i32, mut feedback: impl FnMut(i32) -> i32) -> Top {
        let slope = slope.max(0);
        if slope != self.slope {
            self.close(slope);
        }
        let input = limit(input);
        let [c1, c2, c3, c4] = self.inverses;
        let [a1, a2, a3, a4] = self.shares;
        let (g, g1) = (self.gain, self.bottom_gain);
        let [s1, s2, s3, s4] = self.states;
        let passed = ONE_Q31.wrapping_sub(self.coupling_gain);
        let held = scale(self.coupled, passed);
        let mut used = self.excesses;
        let mut drops = [0i32; STAGES + 1];
        let mut top = 0;
        for _ in 0..PASSES {
            used = self.excesses;
            let [e0, e1, e2, e3, e4] = used;
            // Each stage's equation with its excesses on the known side.
            let r1 = s1.wrapping_add(scale(e1, g1));
            let r2 = s2.wrapping_add(scale(e2.wrapping_sub(e1), g));
            let r3 = s3.wrapping_add(scale(e3.wrapping_sub(e2), g));
            let r4 = s4.wrapping_add(scale(e4.wrapping_sub(e3), g)).wrapping_add(scale(self.coupled, self.load));
            // From the top down: what of each stage is known.
            let b4 = scale(limit(r4), c4);
            let b3 = scale(limit(r3.wrapping_add(scale(b4, g))), c3);
            let b2 = scale(limit(r2.wrapping_add(scale(b3, g))), c2);
            let b1 = scale(limit(r1.wrapping_add(scale(b2, g1))), c1);
            // And what of the top is, with no current from the pair.
            let rest = limit(scale(limit(scale(limit(scale(b1, a2).wrapping_add(b2)), a3).wrapping_add(b3)), a4))
                .wrapping_add(b4);
            // The path as a line through its answer for the last reading:
            // top (1 + G k p) = G (x - fed + k (read + p held) - e₀) + rest.
            let fed = limit(feedback(self.read));
            let line = steepen(self.read.wrapping_add(held), slope);
            let drive = limit(input.wrapping_sub(fed).wrapping_add(line).wrapping_sub(e0));
            top = scale(limit(scale(drive, self.through).wrapping_add(rest)), self.closure);
            let read = scale(top.wrapping_sub(self.coupled), passed);
            let pair = limit(input.wrapping_sub(fed).wrapping_sub(steepen(read.wrapping_sub(self.read), slope)));
            // From the foot up.
            let u1 = limit(b1.wrapping_add(scale(pair.wrapping_sub(e0), a1)));
            let u2 = limit(scale(u1, a2).wrapping_add(b2));
            let u3 = limit(scale(u2, a3).wrapping_add(b3));
            top = limit(scale(u3, a4).wrapping_add(b4));
            drops = [pair, u1.wrapping_sub(u2), u2.wrapping_sub(u3), u3.wrapping_sub(top), top];
            self.excesses = drops.map(excess);
            self.read = scale(top.wrapping_sub(self.coupled), passed);
        }
        // Each pair's current as the last solution had it, and each
        // capacitor moved on by what enters less what leaves.
        let mut currents = [0i32; STAGES + 1];
        for ((current, &drop), &excess) in currents.iter_mut().zip(&drops).zip(&used) {
            *current = drop.wrapping_sub(excess);
        }
        let gains = [g1, g, g, g];
        for (((state, fraction), pair), &gain) in
            self.states.iter_mut().zip(&mut self.fractions).zip(currents.windows(2)).zip(&gains)
        {
            if let [enters, leaves] = *pair {
                *state = limit(state.wrapping_add(integrate(enters.wrapping_sub(leaves), gain, fraction)));
            }
        }
        if let Some(state) = self.states.last_mut() {
            let drawn = accumulate(self.read, self.load_gain, 30, &mut self.load_fraction);
            *state = limit(state.wrapping_sub(drawn));
        }
        let charging = top.wrapping_sub(self.coupled);
        self.coupled =
            limit(self.coupled.wrapping_add(integrate(charging, self.coupling_gain, &mut self.coupled_fraction)));
        Top { top, read: self.read }
    }

    /// Empties the ladder and what reads it.
    pub const fn reset(&mut self) {
        self.states = [0; STAGES];
        self.fractions = [0; STAGES];
        self.coupled = 0;
        self.coupled_fraction = 0;
        self.load_fraction = 0;
        self.excesses = [0; STAGES + 1];
        self.read = 0;
    }
}
