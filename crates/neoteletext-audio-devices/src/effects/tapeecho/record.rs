//! The record path (design section 4): from the record sum to the value
//! written on the tape. The sum is taken to twice the output rate by a
//! half-band interpolator, saturated there by `tanh(d·x) ÷ d` and brought
//! back by a half-band decimator; then the hiss, the tone, the low cut, and
//! the write rounded toward zero.

use super::super::FULL_SCALE;
use super::tables::{HALF_BAND, TANH, TANH_RANGE, TANH_STEPS_SHIFT};
use crate::analog::filter::{ONE_Q28, OnePole};
use crate::analog::fixed::{limit, mul_high, mul_high_unsigned, scale};
use crate::analog::oscillator::Noise;

/// The damping 2R of a two-pole low-pass with no peak, the square root
/// of two, in Q28 (the reciprocal of Q, `analog::filter::StateVariable`).
///
/// Source: design section 4 item 4 ("a two-pole low-pass with no peak ...
/// at a damping of `1 ÷ √2`", R being half the damping); Butterworth's
/// alignment. √2 × 2²⁸ = 379,625,062.5, cut to a whole number.
pub const BUTTERWORTH_DAMPING: i32 = 379_625_062;
// Its square is two in Q56, to within the last unit.
const _: () = {
    let damping = BUTTERWORTH_DAMPING as u64;
    let two = 2 * (ONE_Q28 as u64) * (ONE_Q28 as u64);
    assert!(damping * damping <= two && (damping + 1) * (damping + 1) > two);
};

/// Samples of the record sum the interpolator's filter spans: its taps
/// either side of the point it makes.
const WINDOW: usize = 2 * HALF_BAND.len();

/// The record path's delay at the output rate: the interpolator's centre
/// stands [`HALF_BAND`]'s taps behind its newest sample, and the
/// decimator's output half a sample less than as many again, so the
/// sample written now entered `2 × 9 - 1` = 17 samples ago. The heads
/// read that much nearer the record head, so that a head's time is its
/// share of the set time exactly (design section 11 item 1).
pub const RECORD_DELAY: u32 = (2 * HALF_BAND.len() - 1) as u32;
const _: () = assert!(RECORD_DELAY == 17);

/// The largest record sum taken: sixteen times full scale. Beyond four
/// times full scale the curve is flat in any case.
///
/// Source: own choice: far above anything the curve tells apart, and two
/// of it still add inside the analogue blocks' bound.
const SUM_LIMIT: i32 = 16 * FULL_SCALE;
// Two such samples add inside the interpolator's sums.
const _: () = assert!(SUM_LIMIT < crate::analog::LIMIT);

/// The curve's end in signal units: [`TANH_RANGE`] full scales.
const CURVE_END: u32 = TANH_RANGE * FULL_SCALE.cast_unsigned();
/// The index of [`TANH`]'s middle point, the argument zero.
const CURVE_MIDDLE: usize = (TANH.len() - 1) / 2;
/// The right shift from a signal to its index in [`TANH`], whose points
/// stand at every 1 / 128 of full scale.
const CURVE_INDEX_SHIFT: u32 = FULL_SCALE.trailing_zeros() - TANH_STEPS_SHIFT;
/// The mask of the part of a signal between two points.
const CURVE_FRACTION_MASK: u32 = (1 << CURVE_INDEX_SHIFT) - 1;
/// The left shift that brings that part to the top of a word.
const CURVE_FRACTION_SHIFT: u32 = u32::BITS - CURVE_INDEX_SHIFT;
const _: () = assert!(CURVE_END >> CURVE_INDEX_SHIFT == CURVE_MIDDLE as u32);
/// The drive's fraction bits (`tables::DRIVE`, Q26: own choice, room for
/// the drive's 16), and the left shift of
/// a magnitude within [`CURVE_END`] that makes the upper word of its
/// product with the drive the magnitude times the drive.
const DRIVE_BITS: u32 = 26;
const DRIVE_SHIFT: u32 = u32::BITS - DRIVE_BITS;
// The magnitude so shifted fits a word.
const _: () = assert!((CURVE_END as u64) << DRIVE_SHIFT <= 1 << 32);
/// The right shift from the upper word of the curve (Q30) times the
/// reciprocal drive (Q30), which is Q28, to a signal.
const CURVE_TO_SIGNAL_SHIFT: u32 = 30 + 30 - u32::BITS - FULL_SCALE.trailing_zeros();

/// `tanh(d·x) ÷ d` of a signal `value`, x being its share of full scale,
/// for a drive `drive` in Q26 and its reciprocal `inverse` in Q30 (design
/// section 4 item 2). It is odd and rounds toward zero, and it is no
/// larger in magnitude than its argument, to within the last bit of the
/// drive and its reciprocal: the curve lies below its tangent and is read
/// by straight lines between its points, which lie below it too.
#[inline]
#[must_use]
pub fn saturate(value: i32, drive: u32, inverse: u32) -> i32 {
    let magnitude = value.unsigned_abs().min(CURVE_END);
    let argument = mul_high_unsigned(magnitude << DRIVE_SHIFT, drive).min(CURVE_END);
    let index = CURVE_MIDDLE.wrapping_add((argument >> CURVE_INDEX_SHIFT) as usize);
    let point = TANH.get(index).map_or(0, |&point| point.cast_unsigned());
    // At the curve's end there is no point after it; the share is zero.
    let next = TANH.get(index.wrapping_add(1)).map_or(point, |&next| next.cast_unsigned());
    let between = (argument & CURVE_FRACTION_MASK) << CURVE_FRACTION_SHIFT;
    // The curve rises all the way, so the step to the next is positive.
    let curve = point.wrapping_add(mul_high_unsigned(next.wrapping_sub(point), between));
    let taken = (mul_high_unsigned(curve, inverse) >> CURVE_TO_SIGNAL_SHIFT).cast_signed();
    if value < 0 { taken.wrapping_neg() } else { taken }
}

/// A half-band interpolator: one sample in, two out at twice the rate,
/// with the taps of [`HALF_BAND`].
#[derive(Clone, PartialEq, Eq, Debug)]
struct Interpolator {
    /// The last [`WINDOW`] samples, kept twice over, so that they always
    /// stand in one run, oldest first, from [`Interpolator::next`].
    history: [i32; 2 * WINDOW],
    /// Where the next sample goes, below [`WINDOW`].
    next: usize,
}

impl Interpolator {
    const fn new() -> Self {
        Self { history: [0; 2 * WINDOW], next: 0 }
    }

    /// Takes a sample and gives two at twice the rate: the sample
    /// [`HALF_BAND`]'s taps back, and the one halfway after it. The
    /// zeros a doubling inserts are not computed: the half-band filter's
    /// taps at an even distance from its centre are zero but the centre,
    /// a half, so the first output is the sample itself (the half doubled,
    /// as the inserted zeros halve the level), and the second is twice the
    /// sum of the taps over the pairs of samples either side.
    #[inline]
    fn process(&mut self, sample: i32) -> (i32, i32) {
        let sample = sample.clamp(-SUM_LIMIT, SUM_LIMIT);
        for place in [self.next, self.next.wrapping_add(WINDOW)] {
            if let Some(slot) = self.history.get_mut(place) {
                *slot = sample;
            }
        }
        self.next = if self.next.wrapping_add(1) >= WINDOW { 0 } else { self.next.wrapping_add(1) };
        let window = self.history.get(self.next..self.next.wrapping_add(WINDOW)).unwrap_or(&[]);
        // The older half ends at the centre; the newer starts just after it.
        let (older, newer) = window.split_at_checked(HALF_BAND.len()).unwrap_or((&[], &[]));
        // The tap at 2j + 1 from the middle weighs the samples j before
        // the centre and j after the one following it.
        let between =
            older.iter().rev().zip(newer).zip(&HALF_BAND).fold(0i32, |sum, ((&before, &after), &tap)| {
                sum.wrapping_add(mul_high(before.wrapping_add(after), tap))
            });
        (older.last().copied().unwrap_or(0), limit(between.wrapping_mul(2)))
    }
}

/// A half-band decimator, two samples in and one out, with the taps of
/// [`HALF_BAND`] and the arithmetic of the analogue blocks'
/// (`analog::decimator::Decimator`), its history kept twice over so that
/// the filter reads it in one run.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Decimator {
    /// The last [`DECIMATOR_WINDOW`] samples, twice over, oldest first
    /// from [`Decimator::next`].
    history: [i32; 2 * DECIMATOR_WINDOW],
    /// Where the next sample goes, below [`DECIMATOR_WINDOW`].
    next: usize,
}

/// Samples the decimator's filter spans: its taps either side of its
/// centre, both ways at every other sample, and the centre.
const DECIMATOR_WINDOW: usize = 4 * HALF_BAND.len() - 1;
/// The samples of the decimator's window up to its centre, which ends it.
const DECIMATOR_TO_CENTRE: usize = 2 * HALF_BAND.len();

impl Decimator {
    const fn new() -> Self {
        Self { history: [0; 2 * DECIMATOR_WINDOW], next: 0 }
    }

    fn push(&mut self, sample: i32) {
        // Two samples at the bound still add inside 32 bits.
        let sample = limit(sample);
        for place in [self.next, self.next.wrapping_add(DECIMATOR_WINDOW)] {
            if let Some(slot) = self.history.get_mut(place) {
                *slot = sample;
            }
        }
        self.next = if self.next.wrapping_add(1) >= DECIMATOR_WINDOW { 0 } else { self.next.wrapping_add(1) };
    }

    /// Takes two samples, the earlier first, and gives the one sample of
    /// half the rate at the instant of the second less the filter's reach.
    #[inline]
    fn process(&mut self, earlier: i32, later: i32) -> i32 {
        self.push(earlier);
        self.push(later);
        let window = self.history.get(self.next..self.next.wrapping_add(DECIMATOR_WINDOW)).unwrap_or(&[]);
        let (older, newer) = window.split_at_checked(DECIMATOR_TO_CENTRE).unwrap_or((&[], &[]));
        // The centre ends the older part; the taps stand at odd distances
        // either side of it.
        let (centre, before) = older.split_last().unwrap_or((&0, &[]));
        let taps = before.iter().rev().step_by(2).zip(newer.iter().step_by(2)).zip(&HALF_BAND);
        taps.fold(*centre >> 1, |sum, ((&before, &after), &tap)| {
            sum.wrapping_add(mul_high(before.wrapping_add(after), tap))
        })
    }
}

/// Bits of fraction of the tone's integrator gain (`tables::TONE_GAIN`).
///
/// Source: own choice: the gain reaches 1.73 at 16 kHz, so two bits of
/// whole number above the fraction.
const TONE_GAIN_BITS: u32 = 29;
/// The left shift that makes the upper word of a signal times a Q29
/// coefficient the product.
const TONE_GAIN_SHIFT: u32 = u32::BITS - TONE_GAIN_BITS;
/// The damping of no peak in Q29, the tone's gain's fixed point.
const TONE_DAMPING: i32 = BUTTERWORTH_DAMPING << (TONE_GAIN_BITS - ONE_Q28.trailing_zeros());
/// The left shift that makes the upper word of a signal times a Q31
/// coefficient the product.
const SOLUTION_SHIFT: u32 = u32::BITS - 31;

/// The loop's tone: a two-pole low-pass with no peak at the output rate,
/// the state-variable filter of `analog::filter::StateVariable` with its
/// low-pass output alone (Zavalishin, "The Art of VA Filter Design" rev.
/// 2.1.2, equation 4.14), its integrators' gain held in Q29 so that the
/// cutoff reaches the design's 16 kHz, a third of the rate, where
/// `StateVariable` stops at a quarter (design section 4 item 4).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Tone {
    /// g, the integrators' gain, Q29; 2R + g, Q29; and 1 ÷ (1 + 2R g +
    /// g²), Q31.
    gain: i32,
    feedback: i32,
    solution: i32,
    /// The two integrators' states.
    band: i32,
    low: i32,
}

impl Tone {
    const fn new() -> Self {
        Self { gain: 0, feedback: TONE_DAMPING, solution: i32::MAX, band: 0, low: 0 }
    }

    /// Sets the gain g (Q29) and the loop's solution (Q31) of a cutoff
    /// (`tables::TONE_GAIN`, `tables::TONE_SOLUTION`).
    fn set(&mut self, gain: u32, solution: u32) {
        self.gain = gain.cast_signed();
        self.feedback = TONE_DAMPING.saturating_add(self.gain);
        self.solution = solution.cast_signed();
    }

    /// One sample: the low-pass output.
    #[inline]
    fn tick(&mut self, input: i32) -> i32 {
        let fed =
            limit(input).saturating_sub(mul_high(self.band, self.feedback) << TONE_GAIN_SHIFT).saturating_sub(self.low);
        let high = mul_high(limit(fed), self.solution) << SOLUTION_SHIFT;
        let high_step = mul_high(high, self.gain) << TONE_GAIN_SHIFT;
        let band = limit(high_step.wrapping_add(self.band));
        let band_step = mul_high(band, self.gain) << TONE_GAIN_SHIFT;
        let low = limit(band_step.wrapping_add(self.low));
        // The trapezoidal integrators' states: each output and its step
        // again.
        self.band = limit(band.wrapping_add(high_step));
        self.low = limit(low.wrapping_add(band_step));
        low
    }
}

/// The record path's state.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Record {
    interpolator: Interpolator,
    decimator: Decimator,
    tone: Tone,
    low_cut: OnePole,
    hiss: Noise,
}

/// The hiss's generator's seed.
///
/// Source: own choice: any word but zero.
const HISS_SEED: u32 = 0x7A9E_0001;

impl Record {
    /// A record path at rest.
    pub const fn new() -> Self {
        Self {
            interpolator: Interpolator::new(),
            decimator: Decimator::new(),
            tone: Tone::new(),
            low_cut: OnePole::new(),
            hiss: Noise::new(HISS_SEED),
        }
    }

    /// Sets the tone by its integrators' gain (Q29) and its loop's solution
    /// (Q31), and the low cut as a frequency step.
    pub fn set_filters(&mut self, tone_gain: u32, tone_solution: u32, low_cut: u32) {
        self.tone.set(tone_gain, tone_solution);
        self.low_cut.set_cutoff(low_cut);
    }

    /// Empties the record path.
    pub fn clear(&mut self) {
        self.interpolator = Interpolator::new();
        self.decimator = Decimator::new();
        self.tone = Tone::new();
        self.low_cut.reset();
    }

    /// One sample of the record sum, `sum`, through the path, for a drive
    /// in Q26, its reciprocal in Q30 and a hiss gain in Q31: the signal
    /// to be written, [`RECORD_DELAY`] samples after it. The hiss is added
    /// before the tone, so that the tone shapes it (design section 2
    /// item 5).
    #[inline]
    pub fn process(&mut self, sum: i32, drive: u32, inverse: u32, hiss: u32) -> i32 {
        let (earlier, later) = self.interpolator.process(sum);
        let saturated = self.decimator.process(saturate(earlier, drive, inverse), saturate(later, drive, inverse));
        let hissed =
            if hiss == 0 { saturated } else { saturated.wrapping_add(scale(self.hiss.tick(), hiss.cast_signed())) };
        self.low_cut.high_pass(self.tone.tick(hissed))
    }
}

/// The 16-bit cell of signal `value`, rounded toward zero and held to a
/// sample's range: with feedback below 100 % and no input, every repeat
/// is then smaller than the last, and the tape decays to exact zero
/// (design section 4 item 5).
#[inline]
#[must_use]
pub fn cell_of(value: i32) -> i16 {
    /// The right shift from a signal to a sample.
    const SHIFT: u32 = super::super::FRACTION_BITS;
    let magnitude = (value.unsigned_abs() >> SHIFT).min(i16::MAX.cast_unsigned().into());
    let magnitude = i16::try_from(magnitude).unwrap_or(i16::MAX);
    if value < 0 { magnitude.wrapping_neg() } else { magnitude }
}
