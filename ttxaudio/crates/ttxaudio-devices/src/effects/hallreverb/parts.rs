//! The parts the reverb is made of: the one-pole low-pass of its input
//! filters and absorption shelves, the Schroeder all-pass, the cubic read
//! of a moving length, and the straight-line moves every setting makes
//! (`~/devel/synthesizer-reference/reverb/design.md` sections 2 to 4).
//!
//! Every product rounds toward zero ([`times`]), as the
//! effect path asks of every path inside a loop (effect-path.md section 8), so
//! that a silent reverb reaches exact zero. A halving is a division by two
//! that rounds toward zero too.

use crate::analog::LIMIT;
use crate::analog::filter::{CUTOFF_LIMIT, warp};
#[cfg(not(target_pointer_width = "64"))]
use crate::analog::fixed::amplify_toward_zero;
use crate::analog::fixed::{integrate, limit};

/// Bits between a Q31 coefficient and a Q28 one.
const Q31_TO_Q28: u32 = 3;

/// Bits of a Q28 gain's fraction.
const Q28_BITS: u32 = 28;

/// `value × gain` for a gain in Q28, rounded toward zero and held to
/// [`LIMIT`] either way: [`crate::analog::fixed::amplify_toward_zero`] to the last bit, for the
/// reverb's gains, which are all at most one in magnitude. Where the
/// processor's word is 64 bits it is the 64-bit product shifted, where
/// the engine's general product takes the product's halves apart for its
/// bound: the kernel measured 104 µs a block on oldvga with this, 117 µs
/// with that. Elsewhere it is that product.
#[inline]
#[must_use]
pub const fn times(value: i32, gain: i32) -> i32 {
    #[cfg(target_pointer_width = "64")]
    {
        /// The part of a product below a Q28 result's last unit.
        const REMAINDER: i64 = (1 << Q28_BITS) - 1;
        let product = (value as i64).wrapping_mul(gain as i64);
        // A negative product is moved up by all but a unit before the
        // shift, which rounds down, so that it rounds toward zero.
        let rounded = product.wrapping_add((product >> 63) & REMAINDER) >> Q28_BITS;
        if rounded > LIMIT as i64 {
            LIMIT
        } else if rounded < (LIMIT as i64).saturating_neg() {
            -LIMIT
        } else {
            rounded as i32
        }
    }
    #[cfg(not(target_pointer_width = "64"))]
    {
        amplify_toward_zero(value, gain)
    }
}

/// `value` halved, rounded toward zero.
#[inline]
#[must_use]
pub const fn halve(value: i32) -> i32 {
    value.wrapping_div(2)
}

/// `value` held to `bound` either way.
#[inline]
#[must_use]
pub const fn hold(value: i32, bound: i32) -> i32 {
    if value > bound {
        bound
    } else if value < bound.saturating_neg() {
        bound.saturating_neg()
    } else {
        value
    }
}

/// A one-pole low-pass's coefficient: G = g ÷ (1 + g) for the prewarped
/// integrator gain g (Zavalishin, "The Art of VA Filter Design", equations
/// 3.13 and 3.29, the same as `analog::filter::OnePole`'s), in Q31 for its
/// integrator and in Q28 for its output's product.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Coefficient {
    q31: i32,
    q28: i32,
}

impl Coefficient {
    /// G in Q28.
    #[must_use]
    pub const fn q28(self) -> i32 {
        self.q28
    }

    /// The coefficient of a cutoff given as a frequency step, held to
    /// [`CUTOFF_LIMIT`].
    #[must_use]
    pub fn of(step: u32) -> Self {
        let q31 = warp(step, CUTOFF_LIMIT);
        Self { q31, q28: q31 >> Q31_TO_Q28 }
    }
}

/// A one-pole low-pass, the trapezoidal integrator of `analog::filter`'s
/// `OnePole` (Zavalishin section 3.10: `v = (x − s) G`, `y = v + s`, `s =
/// y + v`), whose bilinear response has its zero at the Nyquist frequency
/// (design.md section 4).
///
/// It differs from `OnePole` in its output product, which rounds toward
/// zero where `OnePole`'s rounds down: inside the loop a product rounded
/// down leaves a negative signal at −1 for ever. Its integrator carries
/// the fraction of a unit its products leave, as `OnePole`'s does, so that
/// it integrates exactly however low its cutoff; with no input its state
/// then reaches exactly zero, and the fraction left over, below a unit, is
/// never seen at its output.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Pole {
    state: i32,
    fraction: u32,
}

impl Pole {
    /// One sample of `input` through the low-pass of `coefficient`.
    #[inline]
    pub fn low_pass(&mut self, input: i32, coefficient: Coefficient) -> i32 {
        // Both within LIMIT, so their difference is within a word.
        let difference = limit(input).wrapping_sub(self.state);
        let output = self.state.wrapping_add(times(difference, coefficient.q28));
        self.state = limit(self.state.wrapping_add(integrate(difference, coefficient.q31, &mut self.fraction)));
        output
    }

    /// One sample of `input` through the shelf `direct × x + from_state ×
    /// s`, where `s` is the state of the low-pass of `coefficient`: a shelf
    /// `b + (a − b) LP` written out, since the low-pass's output is `s +
    /// G (x − s)`, so that `b + (a − b) LP` is `(b + (a − b) G) x + (a − b)
    /// (1 − G) s`, two products where it was three: the kernel measured
    /// 78 µs a block on oldvga with this form, 89 µs with the other.
    #[inline]
    pub fn shelf(&mut self, input: i32, coefficient: Coefficient, direct: i32, from_state: i32) -> i32 {
        let input = limit(input);
        let difference = input.wrapping_sub(self.state);
        let output = times(input, direct).saturating_add(times(self.state, from_state));
        self.state = limit(self.state.wrapping_add(integrate(difference, coefficient.q31, &mut self.fraction)));
        output
    }

    /// The state, which the idle test reads: zero once the filter is at
    /// rest.
    #[must_use]
    pub const fn state(&self) -> i32 {
        self.state
    }

    /// Empties the filter.
    pub const fn clear(&mut self) {
        self.state = 0;
        self.fraction = 0;
    }
}

/// One sample through a Schroeder all-pass of gain `gain` (Q28) whose
/// ring, `ring`, is its delay and whose oldest sample is at `head`:
/// `v = x − g d`, written; `y = d + g v` (Schroeder and Logan 1961; the
/// form of Dattorro 1997 Part 1, Fig. 1). Its transfer function is `(g +
/// z^−M) ÷ (1 + g z^−M)`, of magnitude one at every frequency. What is
/// written is held to `bound`, and so is what is given.
#[inline]
pub fn all_pass(ring: &mut [i32], head: usize, input: i32, gain: i32, bound: i32) -> (i32, i32) {
    let Some(cell) = ring.get_mut(head) else { return (input, 0) };
    let delayed = *cell;
    let written = hold(input.saturating_sub(times(delayed, gain)), bound);
    *cell = written;
    (hold(delayed.saturating_add(times(written, gain)), bound), written)
}

/// The same all-pass with a gain of a half, whose products are halvings
/// (design.md section 2 item 8, "a shift").
#[inline]
pub fn half_all_pass(ring: &mut [i32], head: usize, input: i32, bound: i32) -> (i32, i32) {
    let Some(cell) = ring.get_mut(head) else { return (input, 0) };
    let delayed = *cell;
    let written = hold(input.saturating_sub(halve(delayed)), bound);
    *cell = written;
    (hold(delayed.saturating_add(halve(written)), bound), written)
}

/// The value between `newer` and `older` at `fraction` (Q28, 0 to 1) of
/// the way from the first to the second, on the cubic through the four
/// samples that has at each of the middle two the slope of the line
/// between its neighbours (Catmull and Rom, "A class of local
/// interpolating splines", 1974): `after` is the sample newer than
/// `newer`, `before` the one older than `older`. It is the read of
/// `analog::chorus`, whose gain is at most one at every frequency and
/// fraction (design.md section 3), with each product rounded toward zero,
/// held to `bound`.
///
/// With the doubled coefficients `c1 = older − after`, `c2 = 2 after − 5
/// newer + 4 older − before` and `c3 = before − after + 3 (newer −
/// older)`, the value is `newer + (t ÷ 2)(c1 + t (c2 + t c3))`. The sums
/// are taken in 64 bits: for samples within 2²⁸ each coefficient is within
/// 2³², and each product with a fraction within 2⁶⁰, so nothing is held
/// and nothing wraps, on any processor. With its sums held from wrapping
/// in 32 bits the cubic was 30 of the kernel's 104 µs a block on oldvga;
/// in 64 bits the kernel measured 89 µs.
#[inline]
#[must_use]
pub fn cubic(after: i32, newer: i32, older: i32, before: i32, fraction: i32, bound: i32) -> i32 {
    /// Q28's bits.
    const SHIFT: u32 = Q28_BITS;
    /// The part of a product below a Q28 result's last unit.
    const REMAINDER: i64 = (1 << SHIFT) - 1;
    /// The product of a sum and a fraction, in Q28, rounded toward zero.
    #[inline]
    const fn part(value: i64, fraction: i64) -> i64 {
        let product = value.wrapping_mul(fraction);
        product.wrapping_add((product >> 63) & REMAINDER) >> SHIFT
    }
    let (after, newer, older, before) = (i64::from(after), i64::from(newer), i64::from(older), i64::from(before));
    let t = i64::from(fraction);
    let first = older.wrapping_sub(after);
    let second = (after << 1).wrapping_sub(newer.wrapping_mul(5)).wrapping_add(older << 2).wrapping_sub(before);
    let third = before.wrapping_sub(after).wrapping_add(newer.wrapping_sub(older).wrapping_mul(3));
    let inner = second.wrapping_add(part(third, t));
    let middle = first.wrapping_add(part(inner, t));
    let value = newer.wrapping_add(part(middle, t.wrapping_div(2)));
    let bound = i64::from(bound);
    let held = if value > bound {
        bound
    } else if value < bound.saturating_neg() {
        bound.saturating_neg()
    } else {
        value
    };
    i32::try_from(held).unwrap_or(0)
}

/// A value moving in a straight line to where it was last set, a step at
/// a time over a fixed count of steps: the 5 ms of every setting's move
/// (MIDI-83, design.md section 6: "Every change is smoothed over 5 ms or
/// more").
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Ramp<const N: usize> {
    now: [i32; N],
    target: [i32; N],
    step: [i32; N],
    /// Steps left; none once the values stand at their targets.
    left: u32,
}

impl<const N: usize> Ramp<N> {
    /// Values standing at `values`.
    #[must_use]
    pub const fn at(values: [i32; N]) -> Self {
        Self { now: values, target: values, step: [0; N], left: 0 }
    }

    /// The values as they stand.
    #[must_use]
    pub const fn now(&self) -> &[i32; N] {
        &self.now
    }

    /// The values moved to.
    #[must_use]
    pub const fn target(&self) -> &[i32; N] {
        &self.target
    }

    /// Whether a move is under way.
    #[must_use]
    pub const fn moving(&self) -> bool {
        self.left > 0
    }

    /// Each value's step.
    #[must_use]
    pub const fn steps(&self) -> &[i32; N] {
        &self.step
    }

    /// Steps left of the move under way.
    #[must_use]
    pub const fn left(&self) -> u32 {
        self.left
    }

    /// Moves to `values` from where the values stand, in `steps` steps;
    /// at once for none. It divides, so it belongs where a control
    /// changes.
    pub fn go(&mut self, values: [i32; N], steps: u32) {
        self.target = values;
        let count = i64::from(steps);
        if count == 0 {
            self.now = values;
            self.left = 0;
            return;
        }
        for ((step, &now), &target) in self.step.iter_mut().zip(&self.now).zip(&values) {
            let distance = i64::from(target).saturating_sub(i64::from(now));
            *step = i32::try_from(distance.checked_div(count).unwrap_or(0)).unwrap_or(0);
        }
        self.left = steps;
    }

    /// `count` steps, as many calls to [`Ramp::advance`] would take.
    pub fn advance_by(&mut self, count: usize) {
        let count = u32::try_from(count).unwrap_or(u32::MAX);
        if count == 0 || self.left == 0 {
            return;
        }
        if count >= self.left {
            self.now = self.target;
            self.left = 0;
            return;
        }
        self.left = self.left.saturating_sub(count);
        let taken = i32::try_from(count).unwrap_or(i32::MAX);
        for (now, &step) in self.now.iter_mut().zip(&self.step) {
            *now = now.saturating_add(step.saturating_mul(taken));
        }
    }

    /// One step; at the last the values stand exactly at their targets.
    #[inline]
    pub fn advance(&mut self) {
        if self.left == 0 {
            return;
        }
        self.left = self.left.saturating_sub(1);
        if self.left == 0 {
            self.now = self.target;
        } else {
            for (now, &step) in self.now.iter_mut().zip(&self.step) {
                *now = now.saturating_add(step);
            }
        }
    }
}

/// The largest signal the network's lines hold: 2²⁸, 30 dB above a
/// channel's full scale ([`crate::effects::FULL_SCALE`]) and half
/// [`LIMIT`], so that a line's value and an all-pass's sum of two stay
/// inside a word.
///
/// Source: own choice. At it the matrix's sums fit a word with two
/// halvings (the kernel's fast transform); the cubic's doubled coefficients, sums
/// of up to twelve samples, are held from wrapping and could only reach a
/// word's end for samples alternating near the limit, a signal already
/// clipping. Measured over 20 s: a full-scale 440 Hz sine held into the
/// longest decay peaks 18 dB above full scale at the output, and
/// full-scale noise 9 dB; the output carries a line's own level (sixteen
/// lines summed and divided by four), so the lines peak about 24 dB above
/// full scale at the tank's scale ([`super::TANK_SHIFT`]), some 6 dB
/// inside this limit.
pub const LINE_LIMIT: i32 = 1 << 28;
const _: () = assert!(LINE_LIMIT == 32 * crate::effects::FULL_SCALE && LINE_LIMIT * 2 == LIMIT);
