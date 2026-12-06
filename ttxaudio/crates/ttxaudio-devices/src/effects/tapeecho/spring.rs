//! The echo's optional spring (design section 8, the feature `spring`):
//! one dispersive all-pass loop, after the low-frequency structure of
//! Gamper, Parker and Välimäki (DAFx-11, section 2, Fig. 1, equations 4
//! to 6, Table 1).
//!
//! What it feeds round its loop passes a 40 Hz DC block, then a cascade of
//! [`SECTIONS`] stretched first-order all-pass sections, `A(z^K) = (a +
//! z^-K) ÷ (1 + a z^-K)` with `a` = 0.62 and `K` = 6, then a delay, then a
//! negative gain, and comes back. The cascade delays low frequencies least
//! and frequencies near 4 kHz most, so each pass round the loop comes out
//! as a falling-to-rising sweep, a chirp, and the passes repeat at the
//! loop's length. The output is taken after the cascade and low-passed at
//! 4 kHz, the cascade's transition frequency.
//!
//! It is one loop with one cascade, and nothing more: no second loop or
//! path, no high-frequency path, no coupling between loops and no second
//! train of chirps (DEC-7770, the condition on which it is built until 5
//! November 2031). It is a dispersive all-pass loop, not a model of the
//! vibrations of a spring.
//!
//! Every product inside the loop rounds toward zero, what goes into the
//! delay line is rounded toward zero to a 16-bit sample as the tape's
//! cells are, and the loop's gain is at most 0.9 (design section 10), so
//! a silent input ends in exact silence.

use super::super::{FRACTION_BITS, PULLED_BLOCK_SAMPLES, scale};
use super::record::BUTTERWORTH_DAMPING;
use super::tables::SPRING_DC_POLE;
use crate::SAMPLE_RATE;
use crate::analog::chorus::catmull_rom;
use crate::analog::filter::{OnePole, StateVariable};
use crate::analog::fixed::limit;
use crate::analog::frequency;
use crate::analog::lfo::{Lfo, Shape};

/// The stretched all-pass sections of the cascade.
///
/// Source: design section 8 ("100 stretched first-order all-pass
/// sections"); Gamper, Parker and Välimäki, Table 1 (`M_low` 100).
pub const SECTIONS: usize = 100;
/// Each section's stretch K: its delay elements.
///
/// Source: design section 8 (`K = 6`, a transition at 48,000 ÷ (2 × 6) =
/// 4 kHz); Gamper, Parker and Välimäki, equations 4 to 6 (with an integer
/// K in place of their fractional-delay all-pass).
pub const STRETCH: usize = 6;
/// Words of the cascade's history: each section's last [`STRETCH`]
/// inputs, oldest first, and the last section's last outputs. A section's
/// output is the next one's input, so one history serves both.
pub const HISTORY_WORDS: usize = (SECTIONS + 1) * STRETCH;

/// The longest loop delay, 80 ms in samples.
///
/// Source: design section 6, controller 118 (30 to 80 ms) and section 9
/// ("its loop of at most 80 ms plus 8 cells").
const LONGEST_MS: u32 = 80;
/// Milliseconds in a second.
const MS_PER_SECOND: u32 = 1_000;
/// The delay's modulation, either way, in samples.
///
/// Source: design section 8 ("modulated by low-passed noise of 4 samples'
/// depth").
const WANDER_SAMPLES: u32 = 4;
/// The longest spring length in samples.
pub const LONGEST_MS_SAMPLES: u32 = SAMPLE_RATE * LONGEST_MS / MS_PER_SECOND;
/// Words of the loop's delay line: the longest delay and its modulation
/// either way, which leave the cubic its reach.
pub const LINE_WORDS: usize = (LONGEST_MS_SAMPLES + WANDER_REACH) as usize;
/// The samples the wander may lengthen the delay by, and shorten it.
pub const WANDER_REACH: u32 = 2 * WANDER_SAMPLES;
const _: () = assert!(LINE_WORDS == 3_848);
/// Every word the spring takes from the echo's storage.
pub const WORDS: usize = HISTORY_WORDS + LINE_WORDS;
// The design's 20,192 bytes (section 9) hold an input and an output
// history for each section; one serves both here, so 17,816 bytes.
const _: () = assert!((2 * SECTIONS * STRETCH + LINE_WORDS) * 4 == 20_192 && WORDS * 4 == 17_816);

/// The transition frequency, at which the output is low-passed, in
/// thousandths of a hertz: the cascade's, 48,000 ÷ (2 [`STRETCH`]).
///
/// Source: design section 8 ("The output is taken after the sections
/// and low-passed (two-pole) at the transition frequency").
const TRANSITION_MILLIHERTZ: u32 = SAMPLE_RATE * MS_PER_SECOND / (2 * STRETCH as u32);
const _: () = assert!(TRANSITION_MILLIHERTZ == 4_000_000);

/// Bits of fraction of the delay in samples (`tables::SPRING_DELAY`, Q16).
pub const DELAY_BITS: u32 = 16;
/// The mask of the delay's fraction.
const DELAY_MASK: u32 = (1 << DELAY_BITS) - 1;
/// The left shift from the delay's fraction to Q31.
const DELAY_FRACTION_SHIFT: u32 = 31 - DELAY_BITS;
/// The right shift from the oscillator's Q30 into the one-pole's bound,
/// Q28.
const WANDER_INTO_FILTER: u32 = 2;
/// The right shift from the wander in Q28 to Q16, the delay's fraction.
const WANDER_TO_DELAY: u32 = 28 - DELAY_BITS;
/// The wander's random levels a second, and the one-pole that smooths
/// them, in thousandths of a hertz.
///
/// Source: own choice: the design asks only for "low-passed noise"; at
/// 4 Hz, smoothed at 4 Hz, the delay drifts by its 4 samples over a
/// quarter of a second, a blur and not a vibrato.
const WANDER_MILLIHERTZ: u32 = 4_000;
/// The control rate the wander is set at, in hertz.
const CONTROL_RATE: u32 = super::tables::CONTROL_RATE;
/// The all-pass coefficient a, 0.62, in Q28.
///
/// Source: design section 8 (`a = 0.62`); Gamper, Parker and Välimäki,
/// Table 1 (`a1` 0.63 to 0.69 in their calibration).
const ALLPASS: i32 = (crate::analog::filter::ONE_Q28 as i64 * ALLPASS_PER_CENT / PER_CENT) as i32;
/// a in hundredths, and a hundred.
const ALLPASS_PER_CENT: i64 = 62;
const PER_CENT: i64 = 100;
/// The cascade's longest group delay, near the transition frequency, in
/// samples, rounded up: [`SECTIONS`] [`STRETCH`] (1 + a) ÷ (1 - a), 2,558
/// (design section 8).
pub const LONGEST_GROUP_DELAY: u32 = (((SECTIONS * STRETCH) as u64 * (PER_CENT + ALLPASS_PER_CENT) as u64)
    .div_ceil((PER_CENT - ALLPASS_PER_CENT) as u64)) as u32;
const _: () = assert!(LONGEST_GROUP_DELAY == 2_558);
/// The seed of the wander's random levels.
///
/// Source: own choice: any word but zero.
const WANDER_SEED: u32 = 0x51A7_E2C9;

/// `value` rounded toward zero to a whole 16-bit sample, still as a
/// signal.
fn whole_sample(value: i32) -> i32 {
    let magnitude = (value.unsigned_abs() >> FRACTION_BITS << FRACTION_BITS).cast_signed();
    if value < 0 { magnitude.wrapping_neg() } else { magnitude }
}

/// The spring's inline state; its history and delay line are the echo's
/// storage ([`WORDS`] words).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Spring {
    /// Where in the delay line the next sample goes.
    next: usize,
    /// The DC block's last input and output.
    dc_input: i32,
    dc_output: i32,
    /// The output's low-pass at the transition frequency.
    output: StateVariable,
    /// Random levels at a few hertz, smoothed: the delay's wander.
    wander: Lfo,
    wander_filter: OnePole,
    /// The loop's delay in samples, Q16, with its wander, set each block.
    delay: u32,
    /// The loop's gain, negative, Q28.
    gain: i32,
    /// Samples since the last sound written into the delay line.
    quiet: u32,
}

impl Spring {
    /// A spring at rest, empty.
    pub fn new() -> Self {
        let mut wander = Lfo::new(WANDER_SEED);
        wander.set_shape(Shape::SampleAndHold);
        wander.set_step(frequency(WANDER_MILLIHERTZ, CONTROL_RATE));
        let mut wander_filter = OnePole::new();
        wander_filter.set_cutoff(frequency(WANDER_MILLIHERTZ, CONTROL_RATE));
        let mut output = StateVariable::new();
        output.set(frequency(TRANSITION_MILLIHERTZ, SAMPLE_RATE), BUTTERWORTH_DAMPING);
        Self { next: 0, dc_input: 0, dc_output: 0, output, wander, wander_filter, delay: 0, gain: 0, quiet: u32::MAX }
    }

    /// Sets the next block's loop delay, `length` (Q16 samples,
    /// `tables::SPRING_DELAY`), and gain magnitude, `loss` (Q28,
    /// `tables::SPRING_DECAY`), and moves the
    /// wander on: once a block, at the control rate.
    pub fn tick(&mut self, length: u32, loss: u32) {
        let smoothed = self.wander_filter.low_pass(self.wander.tick() >> WANDER_INTO_FILTER);
        let drift = (smoothed >> WANDER_TO_DELAY).wrapping_mul(WANDER_SAMPLES.cast_signed());
        self.delay = length.saturating_add_signed(drift);
        self.gain = loss.cast_signed().wrapping_neg();
    }

    /// Empties the loop's state; the caller empties its words.
    pub fn clear(&mut self) {
        self.dc_input = 0;
        self.dc_output = 0;
        self.output.reset();
        self.quiet = u32::MAX;
    }

    /// Whether the spring has nothing in it: nothing written into its line
    /// for longer than the line, and every word of its cascade zero.
    pub fn is_idle(&self, words: &[i32]) -> bool {
        u64::from(self.quiet) > LINE_WORDS as u64
            && words.get(..HISTORY_WORDS).is_some_and(|history| history.iter().all(|&word| word == 0))
    }

    /// One block: `inputs` fed in, the spring's output added to `out`.
    /// The block is at most [`PULLED_BLOCK_SAMPLES`], shorter than the
    /// shortest loop, so what returns round the loop in it was written
    /// before it, and the cascade runs section by section over the whole
    /// block: a section's output depends on its own only [`STRETCH`]
    /// samples back, so six run side by side where one sample at a time
    /// would wait on each product in turn.
    pub fn process(&mut self, words: &mut [i32], inputs: &[i32], out: &mut [i32]) {
        let (history, line) = words.split_at_mut(HISTORY_WORDS.min(words.len()));
        let length = inputs.len().min(out.len()).min(PULLED_BLOCK_SAMPLES);
        // Each section's input and output over the block, after their last
        // STRETCH samples before it.
        let mut buffers = [[0i32; STRETCH + PULLED_BLOCK_SAMPLES]; 2];

        // The loop's return, the line `delay` samples back, read by the
        // cubic at the negative gain; with the input, the DC block,
        // H(z) = (1 - z^-1) ÷ (1 - r z^-1), its product rounded toward zero.
        let whole = (self.delay >> DELAY_BITS) as usize;
        let fraction = ((self.delay & DELAY_MASK) << DELAY_FRACTION_SHIFT).cast_signed();
        let line_length = line.len();
        let mut sounded = false;
        let [first, _] = &mut buffers;
        for ((sample, &input), slot) in inputs.iter().take(length).enumerate().zip(first.iter_mut().skip(STRETCH)) {
            // The sample written last before this one is one back.
            let newest = self.next.wrapping_add(sample).wrapping_add(line_length.saturating_sub(1));
            let at = |back: usize| {
                let back = back.min(line_length.saturating_sub(1));
                let index = newest.wrapping_sub(back);
                let index = if index >= line_length { index.wrapping_sub(line_length) } else { index };
                let index = if index >= line_length { index.wrapping_sub(line_length) } else { index };
                line.get(index).copied().unwrap_or(0)
            };
            // A delay of d reads d samples after the sample written.
            let newer = whole.saturating_sub(1);
            let read = catmull_rom(
                at(newer.saturating_sub(1)),
                at(newer),
                at(newer.wrapping_add(1)),
                at(newer.wrapping_add(2)),
                fraction,
            );
            let fed = limit(input.saturating_add(scale(read, self.gain)));
            sounded |= fed != 0;
            let blocked = limit(fed.wrapping_sub(self.dc_input).saturating_add(scale(self.dc_output, SPRING_DC_POLE)));
            self.dc_input = fed;
            self.dc_output = blocked;
            *slot = blocked;
        }

        // The cascade, a section at a time: y[n] = a (x[n] - y[n - K]) +
        // x[n - K]. Section s's history is its last K inputs, oldest first;
        // its outputs' history is section s + 1's.
        let mut current = 0usize;
        for section in 0..SECTIONS {
            let [first, second] = &mut buffers;
            let (input, output) = if current == 0 { (first, second) } else { (second, first) };
            let row = section.wrapping_mul(STRETCH);
            let next_row = row.wrapping_add(STRETCH);
            for (slot, &kept) in input.iter_mut().zip(history.get(row..next_row).unwrap_or_default()) {
                *slot = kept;
            }
            for (slot, &kept) in
                output.iter_mut().zip(history.get(next_row..next_row.wrapping_add(STRETCH)).unwrap_or_default())
            {
                *slot = kept;
            }
            for sample in 0..length {
                let now = input.get(sample.wrapping_add(STRETCH)).copied().unwrap_or(0);
                let older_input = input.get(sample).copied().unwrap_or(0);
                let older_output = output.get(sample).copied().unwrap_or(0);
                let value = limit(scale(now.wrapping_sub(older_output), ALLPASS).saturating_add(older_input));
                if let Some(slot) = output.get_mut(sample.wrapping_add(STRETCH)) {
                    *slot = value;
                }
            }
            // The section's last K inputs are its history for the next block.
            for (kept, &value) in
                history.get_mut(row..next_row).unwrap_or_default().iter_mut().zip(input.iter().skip(length))
            {
                *kept = value;
            }
            current ^= 1;
        }
        let [first, second] = &buffers;
        let last = if current == 0 { first } else { second };
        let row = SECTIONS.wrapping_mul(STRETCH);
        for (kept, &value) in
            history.get_mut(row..row.wrapping_add(STRETCH)).unwrap_or_default().iter_mut().zip(last.iter().skip(length))
        {
            *kept = value;
        }

        // Written to the line rounded toward zero to a 16-bit sample, as
        // the tape's cells are: below a sample the cascade's hundred
        // rounded products could keep a faint sound going round for ever,
        // and here it ends. The output is low-passed at the transition.
        for (place, &value) in out.iter_mut().take(length).zip(last.iter().skip(STRETCH)) {
            let stored = whole_sample(value);
            if let Some(slot) = line.get_mut(self.next) {
                *slot = stored;
            }
            self.next = if self.next.wrapping_add(1) >= line_length { 0 } else { self.next.wrapping_add(1) };
            sounded |= stored != 0;
            *place = limit(place.saturating_add(self.output.tick(value).low));
        }
        self.quiet = if sounded { 0 } else { self.quiet.saturating_add(u32::try_from(length).unwrap_or(u32::MAX)) };
        // The output's low-pass is outside the loop and is the analogue
        // blocks' two-pole, whose products round down: fed zeros once the
        // loop has emptied, it keeps a remainder of a few units below a
        // 16-bit step for ever, so the spring's output would never reach
        // the exact zero every effect's decay ends at (effect-path.md section
        // 8 item 2). Once the spring rests it is emptied: a step of at
        // most a 64th of a 16-bit sample, which no 16-bit output holds.
        if self.is_idle(history) {
            self.output.reset();
        }
    }
}
