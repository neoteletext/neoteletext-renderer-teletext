//! The reverb's own controllers, their laws and their defaults
//! (`~/devel/synthesizer-reference/reverb/design.md` section 6), and the
//! decay law that turns a decay time into each line's gain (section 4).
//!
//! Every law is worked out in integers where a control changes, never for
//! each sample: a time or a frequency through base-2 logarithms the
//! compiler works out and the engine's exponential
//! ([`crate::analog::octave::raise`]).

use super::design::{DIFFUSER_GAINS, DIFFUSER_LENGTHS, DIFFUSERS, LINES, LOOP_LENGTHS, ONE_Q28, PRE_DELAY_MOST};
use crate::SAMPLE_RATE;
use crate::analog::LIMIT;
use crate::analog::octave::{OCTAVE, OCTAVE_BITS, raise};
use crate::midi::DATA_MAX;

/// Decay, the middle band's reverberation time (T60): 0 to 126 is
/// `0.1 s × 600^(v ÷ 126)`, 127 freezes.
pub const DECAY: u8 = 102;
/// Pre-delay: `500 ms × (v ÷ 127)²`.
pub const PRE_DELAY: u8 = 103;
/// Size: accepted and changing nothing, since the size is fixed at 0.80
/// ([`super::design::SIZE`], DEC-7771 version 3).
pub const SIZE: u8 = 104;
/// Damping, the high band's decay as a share of the middle's:
/// `10^(−v ÷ 127)`, 1 to 0.1.
pub const DAMPING: u8 = 105;
/// Bass, the low band's decay as a multiple of the middle's:
/// `0.5 × 4^(v ÷ 127)`, 0.5 to 2.
pub const BASS: u8 = 106;
/// Modulation depth: `32 × v ÷ 127` samples, 0 to 32.
pub const DEPTH: u8 = 107;
/// The early reflections' level: MIDI-82's square law.
pub const EARLY_LEVEL: u8 = 108;
/// The input's high cut: `1 kHz × 20^(v ÷ 127)`, 1 to 20 kHz.
pub const HIGH_CUT: u8 = 109;
/// The input's low cut: `20 Hz × 20^(v ÷ 127)`, 20 to 400 Hz.
pub const LOW_CUT: u8 = 110;

/// The reverb's own controllers, in order from [`DECAY`].
///
/// Source: design.md section 6 ("single controllers 102 to 110, undefined
/// in MIDI 1.0 (MIDI-78 rule 5)").
pub const CONTROLS: usize = 9;
const _: () = assert!(LOW_CUT - DECAY + 1 == CONTROLS as u8);
const _: () = assert!(DECAY == crate::effects::common::FAMILY_FIRST);

/// Each controller's value at the start, from [`DECAY`] on: decay 59
/// (1.99 s), pre-delay 25 (19.4 ms), size 106 (0.80), damping 50 (0.40),
/// bass 80 (1.20), depth 48 (12.1 samples), early level 64 (−11.9 dB), high
/// cut 98 (10.1 kHz) and low cut 29 (39.9 Hz).
///
/// Source: design.md section 6, the column "Default" (own choices of the
/// design, to be judged by ear).
pub const DEFAULTS: [u8; CONTROLS] = [59, 25, 106, 50, 80, 48, 64, 98, 29];

/// The decay value that freezes.
///
/// Source: design.md section 6 ("127: freeze").
pub const FREEZE: u8 = DATA_MAX;

/// The steps of the decay's law below freeze: 126.
const DECAY_STEPS: i64 = FREEZE as i64 - 1;
/// The controllers' largest value, as the laws divide by it.
const TOP: i64 = DATA_MAX as i64;

/// `log2(numerator ÷ denominator)` in octaves with [`OCTAVE_BITS`] of
/// fraction, rounded to the nearest, for both from 1 to 2⁴⁰; nothing for
/// either outside that.
///
/// The whole octaves come from the numbers' top bits; the fraction is found
/// a bit at a time by squaring the ratio, brought into one to two, and
/// halving it whenever the square reaches two (the textbook binary
/// logarithm).
#[allow(clippy::arithmetic_side_effects, reason = "evaluated by the compiler alone: every caller is a constant item")]
const fn log2(numerator: u64, denominator: u64) -> i32 {
    /// Bits of the ratio's fraction while it is squared.
    const RATIO_BITS: u32 = 62;
    /// The largest argument, so that the ratio's shifts stay in a u128.
    const MOST: u64 = 1 << 40;
    if numerator == 0 || denominator == 0 || numerator > MOST || denominator > MOST {
        return 0;
    }
    let mut whole = numerator.bit_width().cast_signed() - denominator.bit_width().cast_signed();
    // ratio = numerator ÷ (denominator × 2^whole), in Q62, within [1/2, 2).
    let mut ratio = if whole >= 0 {
        ((numerator as u128) << RATIO_BITS) / ((denominator as u128) << whole)
    } else {
        ((numerator as u128) << (RATIO_BITS.cast_signed() - whole)) / denominator as u128
    };
    if ratio < 1 << RATIO_BITS {
        ratio <<= 1;
        whole -= 1;
    }
    // One bit more than kept, for the rounding.
    let mut fraction: i64 = 0;
    let mut bit = 0;
    while bit <= OCTAVE_BITS {
        ratio = (ratio * ratio) >> RATIO_BITS;
        fraction <<= 1;
        if ratio >= 2 << RATIO_BITS {
            ratio >>= 1;
            fraction |= 1;
        }
        bit += 1;
    }
    ((whole as i64) * (OCTAVE as i64) + ((fraction + 1) >> 1)) as i32
}

/// Milliseconds in a second.
const MS_PER_SECOND: u64 = 1_000;

/// The shortest decay, in milliseconds.
///
/// Source: design.md section 6, controller 102 ("0.1 s × 600^(v ÷ 126)").
const DECAY_SHORTEST_MS: u64 = 100;
/// The ratio of the longest decay to the shortest: 60 s ÷ 0.1 s.
///
/// Source: design.md section 6, controller 102 ("0.1 to 60 s").
const DECAY_RANGE: u64 = 600;
/// `log2` of the shortest decay in samples, 4,800.
const LOG2_DECAY_SHORTEST: i32 = log2(SAMPLE_RATE as u64 * DECAY_SHORTEST_MS, MS_PER_SECOND);
/// `log2` of [`DECAY_RANGE`].
const LOG2_DECAY_RANGE: i32 = log2(DECAY_RANGE, 1);

/// The fall a decay time is measured over, as a ratio of amplitudes: 60 dB
/// is a thousandth.
///
/// Source: Schroeder 1962 eq. 15 (`T = 3τ ÷ log|1/g|`: three decades of
/// amplitude in the reverberation time).
const DECAY_FALL: u64 = 1_000;
/// `log2` of [`DECAY_FALL`]: the octaves an amplitude falls in a decay
/// time, 9.966.
const LOG2_DECAY_FALL: i32 = log2(DECAY_FALL, 1);
/// Ten: the base of the damping's law.
const TEN: u64 = 10;
/// `log2(10)`.
const LOG2_TEN: i32 = log2(TEN, 1);
/// The ratio of the highest cutoff of each input filter to its lowest.
///
/// Source: design.md section 6, controllers 109 and 110 ("× 20^(v ÷ 127)").
const CUT_RANGE: u64 = 20;
/// `log2(20)`.
const LOG2_CUT_RANGE: i32 = log2(CUT_RANGE, 1);

/// Each line's `log2(LOG2_DECAY_FALL × m_i)`, the octaves its gain must
/// fall in a pass of its loop for a decay time of one sample: `m_i`
/// ([`LOOP_LENGTHS`]) is the line and its all-pass (design.md section 4).
const LOG2_LOOP_FALLS: [i32; LINES] = {
    let mut falls = [0; LINES];
    let mut index = 0;
    while index < LINES {
        #[allow(clippy::indexing_slicing, clippy::arithmetic_side_effects, reason = "evaluated by the compiler alone")]
        {
            falls[index] = log2(LOG2_DECAY_FALL as u64 * LOOP_LENGTHS[index] as u64, 1 << OCTAVE_BITS);
            index += 1;
        }
    }
    falls
};

/// The decay time in samples of decay value `value`, as its `log2` in
/// octaves; nothing for freeze.
#[must_use]
pub fn decay_log2(value: u8) -> Option<i32> {
    if value >= FREEZE {
        return None;
    }
    let steps = i64::from(value).saturating_mul(i64::from(LOG2_DECAY_RANGE)).checked_div(DECAY_STEPS).unwrap_or(0);
    i32::try_from(i64::from(LOG2_DECAY_SHORTEST).saturating_add(steps)).ok()
}

/// The damping's octaves: `log2(10^(−v ÷ 127))`, from 0 down to −3.32.
#[must_use]
pub fn damping_octaves(value: u8) -> i32 {
    let octaves = i64::from(value.min(DATA_MAX)).saturating_mul(i64::from(LOG2_TEN)).checked_div(TOP).unwrap_or(0);
    i32::try_from(octaves.saturating_neg()).unwrap_or(0)
}

/// The least of the bass's multiple, in octaves: 0.5.
///
/// Source: design.md section 6, controller 106 ("0.5 × 4^(v ÷ 127)").
const BASS_LEAST_OCTAVES: i64 = -(OCTAVE as i64);
/// The bass's range in octaves: 4 is two.
const BASS_RANGE_OCTAVES: i64 = 2 * OCTAVE as i64;

/// The bass's octaves: `log2(0.5 × 4^(v ÷ 127))`, from −1 to 1.
#[must_use]
pub fn bass_octaves(value: u8) -> i32 {
    let span = i64::from(value.min(DATA_MAX)).saturating_mul(BASS_RANGE_OCTAVES).checked_div(TOP).unwrap_or(0);
    i32::try_from(BASS_LEAST_OCTAVES.saturating_add(span)).unwrap_or(0)
}

/// Bits of fraction of a line's read length.
pub const DELAY_BITS: u32 = 16;

/// The modulation's depth in samples with [`DELAY_BITS`] of fraction:
/// `32 × v ÷ 127`.
#[must_use]
pub fn depth(value: u8) -> i32 {
    let most = i64::from(super::design::DEPTH_MOST) << DELAY_BITS;
    let depth = most.saturating_mul(i64::from(value.min(DATA_MAX))).checked_div(TOP).unwrap_or(0);
    i32::try_from(depth).unwrap_or(0)
}

/// The pre-delay in samples: `500 ms × (v ÷ 127)²`, rounded to the
/// nearest, 0 to 24,000.
#[must_use]
pub fn pre_delay(value: u8) -> u32 {
    let value = u64::from(value.min(DATA_MAX));
    let squared_top = (TOP as u64).saturating_mul(TOP as u64);
    let scaled = u64::from(PRE_DELAY_MOST).saturating_mul(value.saturating_mul(value));
    let rounded = scaled.saturating_add(squared_top / 2).checked_div(squared_top).unwrap_or(0);
    u32::try_from(rounded).unwrap_or(PRE_DELAY_MOST).min(PRE_DELAY_MOST)
}

/// Thousandths of a hertz in a hertz.
const MILLIHERTZ: u32 = 1_000;
/// The lowest high cut, in thousandths of a hertz.
///
/// Source: design.md section 6, controller 109 ("1 kHz × 20^(v ÷ 127)").
const HIGH_CUT_LOWEST: u32 = 1_000 * MILLIHERTZ;
/// The lowest low cut, in thousandths of a hertz.
///
/// Source: design.md section 6, controller 110 ("20 Hz × 20^(v ÷ 127)").
const LOW_CUT_LOWEST: u32 = 20 * MILLIHERTZ;

/// The frequency step of a cut at `value` above `lowest` thousandths of a
/// hertz: `lowest × 20^(v ÷ 127)`.
fn cut_step(lowest: u32, value: u8) -> u32 {
    let octaves =
        i64::from(value.min(DATA_MAX)).saturating_mul(i64::from(LOG2_CUT_RANGE)).checked_div(TOP).unwrap_or(0);
    let millihertz = raise(lowest, i32::try_from(octaves).unwrap_or(0));
    crate::analog::frequency(millihertz, SAMPLE_RATE)
}

/// The input's high cut at `value`, as a frequency step.
#[must_use]
pub fn high_cut(value: u8) -> u32 {
    cut_step(HIGH_CUT_LOWEST, value)
}

/// The input's low cut at `value`, as a frequency step.
#[must_use]
pub fn low_cut(value: u8) -> u32 {
    cut_step(LOW_CUT_LOWEST, value)
}

/// The octaves line `line`'s gain falls in one pass of its loop for a
/// decay time whose `log2` in samples is `log2_time`, with
/// [`OCTAVE_BITS`] of fraction: `log2(1000) × m_i ÷ T` (Schroeder 1962
/// eq. 15). Held to a word.
#[must_use]
pub fn fall(line: usize, log2_time: i32) -> u32 {
    let log2_fall = LOG2_LOOP_FALLS.get(line).copied().unwrap_or(0).saturating_sub(log2_time);
    raise(OCTAVE.cast_unsigned(), log2_fall)
}

/// The gain, Q28, that falls by `octaves` ([`OCTAVE_BITS`] of fraction):
/// `2^(−octaves)`, none once it is past a word's octaves.
#[must_use]
pub fn gain_after(octaves: u32) -> i32 {
    match i32::try_from(octaves) {
        Ok(octaves) => i32::try_from(raise(ONE_Q28.cast_unsigned(), octaves.saturating_neg())).unwrap_or(ONE_Q28),
        Err(_) => 0,
    }
}

/// The samples of a decay time whose `log2` is `log2_time`, held to a
/// word.
#[must_use]
pub fn samples_of(log2_time: i32) -> u32 {
    raise(1, log2_time)
}

/// The decay times a magnitude of `bits` bits takes to fall below one
/// unit, in samples, for a decay time whose `log2` in samples is
/// `log2_time`: `T × bits ÷ log2(1000)`, rounded up and held to a word.
#[must_use]
pub fn fall_time(log2_time: i32, bits: u32) -> u32 {
    let time = u64::from(samples_of(log2_time)).saturating_add(1);
    let scaled = time.saturating_mul(u64::from(bits)) << OCTAVE_BITS;
    let samples = scaled.div_ceil(u64::from(LOG2_DECAY_FALL.cast_unsigned()).max(1));
    u32::try_from(samples).unwrap_or(u32::MAX)
}

/// Bits a diffuser's word may hold beyond a unit: [`LIMIT`]'s.
const DIFFUSER_BITS: u32 = LIMIT.trailing_zeros();

/// The samples within which the input diffusers reach rest from any state
/// once their input is silent: each all-pass's word falls by its gain each
/// pass of its ring, so from 29 bits ([`LIMIT`]) it is below a unit
/// after `29 ÷ log2(1 ÷ g)` passes (70 at 0.75, 43 at 0.625), and each
/// diffuser may go on hearing the one before until that one rests: the sum
/// over the four, 73,806 (1.54 s).
#[allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "evaluated by the compiler alone: a constant item"
)]
pub const DIFFUSER_TAIL: u32 = {
    let mut total = 0;
    let mut index = 0;
    while index < DIFFUSERS {
        let fall = log2(ONE_Q28 as u64, DIFFUSER_GAINS[index].cast_unsigned() as u64).cast_unsigned();
        total += (DIFFUSER_BITS * OCTAVE as u32).div_ceil(fall) * DIFFUSER_LENGTHS[index];
        index += 1;
    }
    total
};
const _: () = assert!(DIFFUSER_TAIL == 73_806);

// The logarithm checked against figures computed elsewhere: log2(10) =
// 3.3219281 and log2(1000) = 9.9657843 octaves, within a unit of Q24.
const _: () = {
    assert!(log2(1, 1) == 0 && log2(8, 1) == 3 * OCTAVE && log2(1, 4) == -2 * OCTAVE);
    assert!(LOG2_TEN.abs_diff(55_732_705) <= 1);
    assert!(LOG2_DECAY_FALL.abs_diff(167_198_116) <= 1);
};
