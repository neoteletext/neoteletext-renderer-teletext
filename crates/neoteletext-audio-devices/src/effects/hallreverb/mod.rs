//! `hallreverb`, this project's hall reverb (DEC-7771):
//! an original design, a 16-line delay network built for a hall, with
//! Dattorro's input diffusers in front, a short all-pass inside every
//! line, every line's length slowly modulated, a three-band decay set by
//! formula, and early reflections from the pre-delay line. Its
//! specification is `~/devel/synthesizer-reference/reverb/design.md`
//! ("design.md" below); it runs on the effect path
//! (`neoteletext-common/docs/audio/effects.md`, DEC-7769).
//!
//! # The structure (design.md section 2)
//!
//! 1. **Input:** the sum of the lower channels' taps at their input levels
//!    ([`Inputs::sum`]).
//! 2. **Pre-delay:** a line of 16-bit samples, 0 to 500 ms (Schroeder 1962
//!    p. 222, Fig. 5). A change of pre-delay crossfades from the old read
//!    to the new over 5 ms.
//! 3. **Early reflections:** eight taps of the pre-delay line after the
//!    pre-delay, alternating in sign, summed at the early level to the
//!    output only (after Blesser and Bader, US 4,181,820). None comes
//!    sooner than 16 ms after the input ([`design::EARLIEST_TAP_MS`]).
//! 4. **Input tone:** a one-pole low-pass, the high cut, and a one-pole
//!    high-pass, the low cut (Dattorro 1997 Part 1 section 1.3.5).
//! 5. **Input diffusers:** four Schroeder all-passes in series
//!    ([`design::DIFFUSER_LENGTHS`], [`design::DIFFUSER_GAINS`]).
//! 6. **Tank input:** the diffused input added to each line's write at
//!    ±1/4, with the signs of Hadamard row 1.
//! 7. **Lines:** 16 delay lines of mutually prime lengths
//!    ([`design::LINE_LENGTHS`]), each read through the cubic of
//!    `analog::chorus` at a length a sine moves, each line at its own rate
//!    and phase ([`design::RATES_MILLIHERTZ`], [`design::PHASES`]).
//! 8. **Line all-passes:** one Schroeder all-pass of gain 1/2 after each
//!    read ([`design::ALL_PASS_LENGTHS`]).
//! 9. **Absorption:** each line's middle gain and two first-order shelves,
//!    cut only, at 250 Hz and 4 kHz (design.md section 4).
//! 10. **Matrix:** the 16-by-16 Hadamard matrix divided by 4, as a fast
//!     transform: 64 additions and two halvings.
//! 11. **Output:** mono, the lines' reads after their all-passes with the
//!     signs of Hadamard row 2, divided by 4, plus the early reflections.
//!
//! # Decay (design.md section 4)
//!
//! For line `i` of loop length `m_i` (its line and its all-pass), a band of
//! decay time `T` needs a gain per pass of `10^(−3 m_i ÷ (48,000 T))`
//! (Schroeder 1962 eq. 15). Below 250 Hz the time is `T × bass`, above
//! 4 kHz `T × damping`. Each line's filter is `(g_mid + (g_low − g_mid)
//! LP₂₅₀) × (s + (1 − s) LP₄ₖ)` with `s = g_high ÷ g_mid`, each factor a
//! shelf whose response lies on a circle with its two gains at the ends of
//! a diameter, so the filter's gain is at most `max(g_low, g_mid) < 1` at
//! every frequency. The gains are worked out where a control changes, by
//! the engine's base-2 exponential, and moved over 5 ms in straight lines,
//! each band's gain its own line, so that every gain on the way is a set
//! that keeps the bound. Decay 127 freezes: every gain one, both shelves
//! flat, the tank's input and the early reflections muted.
//!
//! # The two live patents it keeps clear of (DEC-7771 version 3)
//!
//! - **Size fixed at 0.80** ([`design::SIZE`]): claim 10 of US 10,559,295
//!   reads on line lengths adjusted from nominal by a room size control.
//!   Every length is built once at 0.80; controller 104 is accepted and
//!   changes nothing.
//! - **Every early reflection at least 16 ms after the input**
//!   ([`design::EARLIEST_TAP_MS`]): claims 18 and 46 of US 8,041,045 read
//!   on taps of a line of input samples within 15 ms of the input. When the
//!   pre-delay is shorter than 495 samples, all eight taps start at 495
//!   together, keeping their pattern.
//! - **Mono only:** a stereo pair from Hadamard rows would come close to
//!   US 8,345,887's claims until about 31 August 2030; no row but row 2 is
//!   computed.
//! - **The network stays outside US 8,204,240** (Neunaber): every line is
//!   fed from the input, the lines are mixed by the Hadamard matrix, and
//!   the output is taken from all of them (`reverb/patents/
//!   search-2026-12-04.md`: "the build must not add a line excluded from
//!   the input whose output alone forms the reverberation, nor replace the
//!   Hadamard matrix by a Householder-style common sum").
//!
//! # Arithmetic, silence and bounds (design.md section 8)
//!
//! Signals are the path's (8 bits of fraction, full scale 2²³); gains are
//! Q28; every product rounds toward zero, so with no input the reverb
//! reaches exact zero. The kernel counts the samples since anything but
//! zero was written to any of its memory; past the longest ring, every word
//! is zero and it is idle. The lines hold at most [`parts::LINE_LIMIT`],
//! every other stage [`crate::analog::LIMIT`]; all arithmetic saturates.
//!
//! # Whose work this is
//!
//! Written for this engine from the design and the documents it names
//! (Schroeder 1962; Schroeder and Logan 1961; Dattorro 1997 Part 1; Smith
//! and Lee 2007; Smith's pages on feedback delay networks and Schroeder
//! all-pass sections), under DEC-7017. No reverberator's code was read.

pub mod design;
pub mod laws;
pub mod parts;

use self::design::{
    ALL_PASS_LENGTHS, DIFFUSER_GAINS, DIFFUSER_LENGTHS, DIFFUSERS, INPUT_SIGNS, LINE_LENGTHS, LINE_RINGS, LINES,
    LONGEST_RING, ONE_Q28, OUTPUT_SIGNS, PHASES, PRE_DELAY_CELLS, RATES_MILLIHERTZ, TAP_GAINS, TAP_SAMPLES,
    TAP_START_LEAST, WORDS,
};
use self::laws::{CONTROLS, DECAY, DEFAULTS, DELAY_BITS};
use self::parts::{Coefficient, LINE_LIMIT, Pole, Ramp, half_all_pass, halve, hold, times};
use super::common::FADE_SAMPLES;
use super::{FRACTION_BITS, Idle, Inputs, Kernel, Storage};
use crate::SAMPLE_RATE;
use crate::analog::LIMIT;
use crate::analog::lfo::{Lfo, Shape};
use crate::analog::volume::{VolumeGain, wanted};
use crate::midi::{DATA_MAX, Outcome};

/// Samples between two settings of the modulation and of the input
/// filters' cutoffs, which move too slowly for more: the lines' read
/// lengths move in a straight line between them.
///
/// Source: own choice: at the fastest rate and deepest modulation a read
/// length moves by a tenth of a sample in this time (2π × 1.48 Hz × 32 ×
/// 16 ÷ 48,000), so the straight line follows the sine to a thousandth of
/// a sample.
const CONTROL_INTERVAL: u32 = 16;
/// `log2` of [`CONTROL_INTERVAL`].
const CONTROL_SHIFT: u32 = CONTROL_INTERVAL.trailing_zeros();
const _: () = assert!(1 << CONTROL_SHIFT == CONTROL_INTERVAL);

/// Samples over which every setting moves: the path's 5 ms (design.md
/// section 4, "moved over 5 ms", and section 6, MIDI-83).
const MOVE_SAMPLES: u32 = FADE_SAMPLES;
/// The same in control intervals: 15.
const MOVE_TICKS: u32 = MOVE_SAMPLES / CONTROL_INTERVAL;
const _: () = assert!(MOVE_TICKS * CONTROL_INTERVAL == MOVE_SAMPLES);

/// The rate the modulation's oscillators are ticked at: once a control
/// interval, 3,000 Hz.
const CONTROL_RATE: u32 = SAMPLE_RATE / CONTROL_INTERVAL;

/// Bits from a read length's fraction ([`DELAY_BITS`]) to a Q28 fraction.
const DELAY_TO_Q28: u32 = 28 - DELAY_BITS;
/// The fraction bits of a read length.
const DELAY_FRACTION: i32 = (1 << DELAY_BITS) - 1;
/// Bits from the oscillator's Q30 to Q28.
const LFO_TO_Q28: u32 = 2;

/// The tank runs at twice the path's scale: its rounding toward zero, a
/// loss of up to a unit for each product, then weighs half as much against
/// a decaying tail, which lengthens the longest decays toward their
/// settings.
///
/// Source: own choice, measured on the impulse response at a decay of
/// 31 s: the middle bands fell 7.5 to 8.1 % short at the path's own scale.
/// The cost is 6 dB of the lines' headroom ([`LINE_LIMIT`]).
pub const TANK_SHIFT: u32 = 1;
/// The divisor of the tank's input: the design's 1/4 for each line
/// (design.md section 2 item 6), at the tank's scale.
const TANK_INPUT_DIVISOR: i32 = 4 >> TANK_SHIFT;
/// The divisor of the output: the design's 1/4 (section 2 item 11), back
/// from the tank's scale.
const TANK_OUTPUT_DIVISOR: i32 = 4 << TANK_SHIFT;

/// The most samples run at once: a control interval.
const RUN: usize = CONTROL_INTERVAL as usize;

/// One of a line's gains through a run: where it stands, and how it moves
/// on, as [`Ramp::advance`] moves it.
struct BandGain {
    now: i32,
    step: i32,
    target: i32,
    left: usize,
}

impl BandGain {
    /// Gain `index` of `gains` as it stands.
    fn of(gains: &Ramp<GAINS>, index: usize) -> Self {
        let pick = |values: &[i32; GAINS]| values.get(index).copied().unwrap_or(0);
        Self {
            now: pick(gains.now()),
            step: pick(gains.steps()),
            target: pick(gains.target()),
            left: gains.left() as usize,
        }
    }

    /// The gain of the sample after sample `offset` of the run: a step on,
    /// or at the target once the move's last step is taken.
    #[inline]
    fn advance(&mut self, offset: usize) {
        if offset.wrapping_add(1) < self.left {
            self.now = self.now.saturating_add(self.step);
        } else {
            self.now = self.target;
        }
    }
}

/// The gains of every line's two shelves (design.md section 4), each
/// written out as a product of its input and one of its state
/// ([`parts::Pole::shelf`]), in that order: the low shelf's, `g_mid + (g_low
/// − g_mid) G` and `(g_low − g_mid)(1 − G)`, then the high shelf's, `s + (1
/// − s) G` and `(1 − s)(1 − G)` with `s = g_high ÷ g_mid`. Each is a
/// linear function of the band gains, so a straight-line move of these is
/// a straight-line move of those, and every set on the way keeps the
/// bound.
const GAINS: usize = 4 * LINES;

/// `a × b` for two Q28 numbers, rounded toward zero: where a control
/// changes.
fn q28_product(a: i32, b: i32) -> i32 {
    times(a, b)
}

/// What the reverb's setup fixes: nothing. Its memory is the same for
/// every setup, since the size is fixed ([`design::SIZE`]).
pub type Setup = ();

/// Bits a word of the lines may hold beyond a unit, for the tail's bound:
/// the lines' limit (28 bits), widened by 7.7 bits for the sum of all
/// their 40,858 words (the most a decaying energy can gather in one word),
/// 1.6 for the all-passes' state against their output (their gain at most
/// `(1 + g) ÷ (1 − g)` = 3), and then by a quarter for the slowest
/// frequency of the slowest line (a line read 32 samples long, its
/// all-pass at its group delay's peak `3 M`: at most 1.23 times its loop
/// length), with a margin: 50.
///
/// Source: own choice, derived above: a bound, not a measure.
const TANK_BITS: u32 = 50;

/// The samples within which the input filters reach rest from any state:
/// the low cut's time constant, below `48,000 ÷ (6 × 20 Hz)` = 400
/// samples (2π is more than 6), for 22 time constants (a magnitude of 2²⁹
/// falls below a unit in 29 ln 2 < 21 of them, and the last unit is
/// carried away within one more), and the high cut's, below a fiftieth of
/// that, for as many.
///
/// Source: own choice, derived above.
const INPUT_FILTER_TAIL: u32 = {
    /// Below 2π.
    const TWO_PI_BELOW: u32 = 6;
    /// The lowest low cut, and the lowest high cut, in hertz (design.md
    /// section 6).
    const LOWEST_CUTS: [u32; 2] = [20, 1_000];
    /// Time constants to rest.
    const TIME_CONSTANTS: u32 = 22;
    let low = SAMPLE_RATE / (TWO_PI_BELOW * LOWEST_CUTS[0]);
    let high = SAMPLE_RATE / (TWO_PI_BELOW * LOWEST_CUTS[1]);
    (low + high) * TIME_CONSTANTS
};

/// The 16-bit cell of a signal, rounded toward zero and held to a
/// sample's range: the pre-delay line holds one channel's full scale.
#[inline]
fn cell_of(signal: i32) -> i16 {
    let sample = signal.wrapping_div(1 << FRACTION_BITS);
    i16::try_from(sample).unwrap_or(if sample < 0 { i16::MIN } else { i16::MAX })
}

/// The signal of a 16-bit cell.
#[inline]
fn signal_of_cell(cell: i16) -> i32 {
    i32::from(cell) << FRACTION_BITS
}

/// The place `age` samples before `head` in a ring of `length` (`age` 0
/// is `head` itself), for an age below the length.
#[inline]
const fn back(head: usize, age: usize, length: usize) -> usize {
    if head >= age { head.wrapping_sub(age) } else { head.wrapping_add(length).wrapping_sub(age) }
}

/// The next place after `place` in a ring of `length`.
#[inline]
const fn next(place: usize, length: usize) -> usize {
    let after = place.wrapping_add(1);
    if after >= length { 0 } else { after }
}

/// The 16-by-16 Hadamard matrix times `values`, divided by four, in
/// place: Sylvester's order, as a fast transform of four stages of
/// sums and differences, halved after the first and the third (rounding
/// toward zero). Each value is within [`LINE_LIMIT`], 2²⁸: the first stage
/// makes at most 2²⁹, halved 2²⁸, the next two 2³⁰, halved 2²⁹, and the
/// last 2³⁰: no sum leaves a word.
fn hadamard(values: &mut [i32; LINES]) {
    /// The stages' spans, in order; after the marked ones, a halving.
    const STAGES: [(usize, bool); 4] = [(1, true), (2, false), (4, true), (8, false)];
    for (span, halved) in STAGES {
        for block in values.chunks_exact_mut(span.wrapping_mul(2)) {
            let (first, second) = block.split_at_mut(span);
            for (left, right) in first.iter_mut().zip(second) {
                let (sum, difference) = (left.wrapping_add(*right), left.wrapping_sub(*right));
                *left = sum;
                *right = difference;
            }
        }
        if halved {
            for value in values.iter_mut() {
                *value = halve(*value);
            }
        }
    }
}

/// The kernel's storage cut into its rings, for one call to process.
struct Rings<'a> {
    lines: [&'a mut [i32]; LINES],
    all_passes: [&'a mut [i32]; LINES],
    diffusers: [&'a mut [i32]; DIFFUSERS],
}

impl<'a> Rings<'a> {
    /// The rings of `words`, which is [`WORDS`] long: the lines, their
    /// all-passes and the diffusers, in that order. `None` for any other
    /// length.
    fn of(words: &'a mut [i32]) -> Option<Self> {
        if words.len() != WORDS as usize {
            return None;
        }
        let mut rest = words;
        let mut lines: [&mut [i32]; LINES] = Default::default();
        for (ring, &length) in lines.iter_mut().zip(&LINE_RINGS) {
            let (taken, left) = rest.split_at_mut_checked(length as usize)?;
            *ring = taken;
            rest = left;
        }
        let mut all_passes: [&mut [i32]; LINES] = Default::default();
        for (ring, &length) in all_passes.iter_mut().zip(&ALL_PASS_LENGTHS) {
            let (taken, left) = rest.split_at_mut_checked(length as usize)?;
            *ring = taken;
            rest = left;
        }
        let mut diffusers: [&mut [i32]; DIFFUSERS] = Default::default();
        for (ring, &length) in diffusers.iter_mut().zip(&DIFFUSER_LENGTHS) {
            let (taken, left) = rest.split_at_mut_checked(length as usize)?;
            *ring = taken;
            rest = left;
        }
        Some(Self { lines, all_passes, diffusers })
    }
}

/// Where the pre-delay stands: the read it fades from and the one it fades
/// to, the fade's weight of the second, and a change asked for during a
/// fade, which waits for its end.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct PreDelay {
    from: u32,
    to: u32,
    weight: Ramp<1>,
    waiting: Option<u32>,
}

impl PreDelay {
    /// Standing at `samples`.
    const fn at(samples: u32) -> Self {
        Self { from: samples, to: samples, weight: Ramp::at([ONE_Q28]), waiting: None }
    }

    /// Moves to `samples`: a crossfade over 5 ms once the reverb sounds,
    /// after any crossfade under way.
    fn set(&mut self, samples: u32, sounding: bool) {
        if !sounding {
            *self = Self::at(samples);
        } else if self.weight.moving() {
            self.waiting = Some(samples);
        } else if samples != self.to {
            self.from = self.to;
            self.to = samples;
            self.weight = Ramp::at([0]);
            self.weight.go([ONE_Q28], MOVE_SAMPLES);
        }
    }

    /// One sample on; a change that waited starts at the fade's end.
    fn advance(&mut self) {
        if !self.weight.moving() {
            return;
        }
        self.weight.advance();
        if !self.weight.moving()
            && let Some(samples) = self.waiting.take()
        {
            self.set(samples, true);
        }
    }
}

/// The reverb's state apart from its storage: everything inline.
#[derive(Clone, Debug)]
struct Tank {
    /// Each controller's value, from [`DECAY`].
    values: [u8; CONTROLS],
    /// Whether a sample has been processed: before, a setting stands at
    /// once.
    sounding: bool,
    /// The pre-delay line's next place to write.
    pre_head: usize,
    pre_delay: PreDelay,
    /// The input's high cut and low cut, their cutoffs as frequency steps
    /// moving at control rate, and the coefficients they stand at.
    high_cut: Pole,
    low_cut: Pole,
    cuts: Ramp<2>,
    cut_coefficients: [Coefficient; 2],
    diffuser_heads: [usize; DIFFUSERS],
    line_heads: [usize; LINES],
    all_pass_heads: [usize; LINES],
    /// Each line's read length in samples with [`DELAY_BITS`] of
    /// fraction, and its move each sample.
    delays: [i32; LINES],
    delay_steps: [i32; LINES],
    oscillators: [Lfo; LINES],
    /// The modulation's depth, moving at control rate.
    depth: Ramp<1>,
    /// Each line's two shelves' low-passes: 250 Hz and 4 kHz.
    shelves: [[Pole; 2]; LINES],
    shelf_coefficients: [Coefficient; 2],
    gains: Ramp<GAINS>,
    /// The tank's input and the early reflections' gain: one, or none
    /// while frozen.
    feed: Ramp<1>,
    early_wanted: i32,
    early_gain: VolumeGain,
    /// Samples until the next control-rate setting.
    control_left: u32,
    idle: Idle,
}

/// The shelves' crossovers, in thousandths of a hertz.
///
/// Source: design.md section 4 ("below 250 Hz", "above 4 kHz").
const CROSSOVERS_MILLIHERTZ: [u32; 2] = [250_000, 4_000_000];

impl Tank {
    /// A silent tank at the default settings.
    fn new() -> Self {
        let mut oscillators: [Lfo; LINES] = core::array::from_fn(|line| {
            let mut oscillator = Lfo::new(1);
            oscillator.set_shape(Shape::Sine);
            // A tick of the start phase's size puts the cycle there: the
            // oscillator has no other way to begin elsewhere than zero.
            oscillator.set_step(PHASES.get(line).copied().unwrap_or(0));
            let _ = oscillator.tick();
            let rate = RATES_MILLIHERTZ.get(line).copied().unwrap_or(0);
            oscillator.set_step(crate::analog::frequency(rate, CONTROL_RATE));
            oscillator
        });
        let depth = laws::depth(DEFAULTS.get(usize::from(laws::DEPTH.wrapping_sub(DECAY))).copied().unwrap_or(0));
        let mut delays = [0; LINES];
        for ((delay, oscillator), &length) in delays.iter_mut().zip(&mut oscillators).zip(&LINE_LENGTHS) {
            *delay = read_length(length, depth, oscillator.tick());
        }
        let mut tank = Self {
            values: DEFAULTS,
            sounding: false,
            pre_head: 0,
            pre_delay: PreDelay::at(0),
            high_cut: Pole::default(),
            low_cut: Pole::default(),
            cuts: Ramp::at([0; 2]),
            cut_coefficients: [Coefficient::default(); 2],
            diffuser_heads: [0; DIFFUSERS],
            line_heads: [0; LINES],
            all_pass_heads: [0; LINES],
            delays,
            delay_steps: [0; LINES],
            oscillators,
            depth: Ramp::at([depth]),
            shelves: [[Pole::default(); 2]; LINES],
            shelf_coefficients: CROSSOVERS_MILLIHERTZ
                .map(|millihertz| Coefficient::of(crate::analog::frequency(millihertz, SAMPLE_RATE))),
            gains: Ramp::at([0; GAINS]),
            feed: Ramp::at([ONE_Q28]),
            early_wanted: 0,
            early_gain: VolumeGain::at(0),
            control_left: 0,
            idle: Idle::new(LONGEST_RING),
        };
        for (controller, &value) in (DECAY..).zip(&DEFAULTS) {
            let _ = tank.set(controller, value);
        }
        tank
    }

    /// The value of `controller`, one of the reverb's own.
    fn value(&self, controller: u8) -> u8 {
        self.values.get(usize::from(controller.wrapping_sub(DECAY))).copied().unwrap_or(0)
    }

    /// Takes a control change of one of the reverb's own controllers.
    fn set(&mut self, controller: u8, value: u8) -> Outcome {
        let Some(slot) = self.values.get_mut(usize::from(controller.wrapping_sub(DECAY))) else {
            return Outcome::PassedOver;
        };
        if value > DATA_MAX {
            return Outcome::PassedOver;
        }
        *slot = value;
        let samples = if self.sounding { MOVE_SAMPLES } else { 0 };
        let ticks = if self.sounding { MOVE_TICKS } else { 0 };
        match controller {
            DECAY | laws::DAMPING | laws::BASS => {
                self.gains.go(self.band_gains(), samples);
                let feed = if laws::decay_log2(self.value(DECAY)).is_some() { ONE_Q28 } else { 0 };
                if feed != self.feed.target()[0] {
                    self.feed.go([feed], samples);
                }
            }
            laws::PRE_DELAY => self.pre_delay.set(laws::pre_delay(value), self.sounding),
            laws::DEPTH => self.depth.go([laws::depth(value)], ticks),
            laws::EARLY_LEVEL => {
                self.early_wanted = wanted(value);
                if !self.sounding {
                    self.early_gain = VolumeGain::at(self.early_wanted);
                }
            }
            laws::HIGH_CUT | laws::LOW_CUT => {
                let steps = [laws::high_cut(self.value(laws::HIGH_CUT)), laws::low_cut(self.value(laws::LOW_CUT))];
                self.cuts.go(steps.map(|step| i32::try_from(step).unwrap_or(i32::MAX)), ticks);
                self.cut_coefficients = cut_coefficients(*self.cuts.now());
            }
            // The size is fixed (DEC-7771 version 3): its value is kept,
            // and changes nothing.
            _ => {}
        }
        Outcome::Applied
    }

    /// Every line's gains for the settings as they stand ([`GAINS`]).
    fn band_gains(&self) -> [i32; GAINS] {
        let mut gains = [0; GAINS];
        let (low_direct, rest) = gains.split_at_mut(LINES);
        let (low_state, rest) = rest.split_at_mut(LINES);
        let (high_direct, high_state) = rest.split_at_mut(LINES);
        let Some(time) = laws::decay_log2(self.value(DECAY)) else {
            // Frozen: every gain one, both shelves flat.
            low_direct.fill(ONE_Q28);
            high_direct.fill(ONE_Q28);
            return gains;
        };
        let low_time = time.saturating_add(laws::bass_octaves(self.value(laws::BASS)));
        let high_time = time.saturating_add(laws::damping_octaves(self.value(laws::DAMPING)));
        let [low_g, high_g] = self.shelf_coefficients.map(Coefficient::q28);
        let rest_of = |g: i32| ONE_Q28.saturating_sub(g);
        for (line, (((low_direct, low_state), high_direct), high_state)) in low_direct
            .iter_mut()
            .zip(low_state.iter_mut())
            .zip(high_direct.iter_mut())
            .zip(high_state.iter_mut())
            .enumerate()
        {
            let middle_fall = laws::fall(line, time);
            let middle = laws::gain_after(middle_fall);
            let low_less_middle = laws::gain_after(laws::fall(line, low_time)).saturating_sub(middle);
            let share = laws::gain_after(laws::fall(line, high_time).saturating_sub(middle_fall));
            *low_direct = middle.saturating_add(q28_product(low_less_middle, low_g));
            *low_state = q28_product(low_less_middle, rest_of(low_g));
            *high_direct = share.saturating_add(q28_product(rest_of(share), high_g));
            *high_state = q28_product(rest_of(share), rest_of(high_g));
        }
        gains
    }

    /// The `log2` in samples of the slowest band's decay time as the
    /// settings stand; nothing while frozen.
    fn slowest_log2(&self) -> Option<i32> {
        let time = laws::decay_log2(self.value(DECAY))?;
        // Damping only shortens the high band; bass may lengthen the low.
        Some(time.saturating_add(laws::bass_octaves(self.value(laws::BASS)).max(0)))
    }

    /// The settings that move at control rate, once a control interval:
    /// the lines' read lengths, the depth and the input filters.
    fn control(&mut self) {
        self.depth.advance();
        let depth = self.depth.now()[0];
        for (((delay, step), oscillator), &length) in
            self.delays.iter_mut().zip(&mut self.delay_steps).zip(&mut self.oscillators).zip(&LINE_LENGTHS)
        {
            let target = read_length(length, depth, oscillator.tick());
            *step = target.wrapping_sub(*delay) >> CONTROL_SHIFT;
        }
        if self.cuts.moving() {
            self.cuts.advance();
            self.cut_coefficients = cut_coefficients(*self.cuts.now());
        }
    }

    /// Processes `out.len()` samples of `inputs` from sample `first`: at
    /// most a control interval, within which no control-rate setting moves.
    /// `written` gathers, by bitwise or, everything written to memory, for
    /// the idle test.
    ///
    /// The lines are run one at a time over the whole run, and the matrix
    /// after them, sample by sample: no line's read reaches back less than
    /// its length less the deepest modulation and the cubic's newer sample,
    /// 1,118 samples, so every
    /// sample a run reads was written before it, and the samples are those
    /// of the network run sample by sample, exactly, with each line's state
    /// held in registers through its run.
    fn run(
        &mut self,
        cells: &mut [i16],
        rings: &mut Rings<'_>,
        inputs: &Inputs<'_>,
        first: usize,
        out: &mut [i32],
        written: &mut i32,
    ) {
        let length = out.len().min(RUN);
        let mut feeds = [0_i32; RUN];
        let mut earlies = [0_i32; RUN];
        for (offset, (feed, early)) in feeds.iter_mut().zip(&mut earlies).enumerate().take(length) {
            (*feed, *early) = self.input(cells, rings, inputs.sum(first.wrapping_add(offset)), written);
        }

        // The lines: read, all-pass, the output's sum, absorption.
        let mut absorbed = [[0_i32; LINES]; RUN];
        let mut sums = [0_i32; RUN];
        let gains = &self.gains;
        let [low_coefficient, high_coefficient] = self.shelf_coefficients;
        for (line, ((((((ring, all_pass), delay), &step), poles), &head), all_pass_head)) in rings
            .lines
            .iter_mut()
            .zip(rings.all_passes.iter_mut())
            .zip(&mut self.delays)
            .zip(&self.delay_steps)
            .zip(&mut self.shelves)
            .zip(&self.line_heads)
            .zip(&mut self.all_pass_heads)
            .enumerate()
        {
            let positive = OUTPUT_SIGNS.get(line).is_some_and(|&sign| sign > 0);
            let [low_pole, high_pole] = poles;
            let mut low_direct = BandGain::of(gains, line);
            let mut low_state = BandGain::of(gains, line.wrapping_add(LINES));
            let mut high_direct = BandGain::of(gains, line.wrapping_add(2 * LINES));
            let mut high_state = BandGain::of(gains, line.wrapping_add(3 * LINES));
            let mut head = head;
            for (offset, (sum, place)) in sums.iter_mut().zip(&mut absorbed).enumerate().take(length) {
                let read = read(ring, head, *delay);
                *delay = delay.wrapping_add(step);
                head = next(head, ring.len());
                let (passed, stored) = half_all_pass(all_pass, *all_pass_head, read, LINE_LIMIT);
                *all_pass_head = next(*all_pass_head, all_pass.len());
                *sum = if positive { sum.saturating_add(passed) } else { sum.saturating_sub(passed) };
                let shelved = hold(low_pole.shelf(passed, low_coefficient, low_direct.now, low_state.now), LINE_LIMIT);
                let filtered =
                    hold(high_pole.shelf(shelved, high_coefficient, high_direct.now, high_state.now), LINE_LIMIT);
                *written |= stored | low_pole.state() | high_pole.state();
                if let Some(place) = place.get_mut(line) {
                    *place = filtered;
                }
                low_direct.advance(offset);
                low_state.advance(offset);
                high_direct.advance(offset);
                high_state.advance(offset);
            }
        }
        self.gains.advance_by(length);

        // The matrix, the input, and the lines written back.
        for (((out, absorbed), &feed), (&sum, &early)) in
            out.iter_mut().zip(&mut absorbed).zip(&feeds).zip(sums.iter().zip(&earlies)).take(length)
        {
            hadamard(absorbed);
            for (((ring, head), &mixed), &sign) in
                rings.lines.iter_mut().zip(&mut self.line_heads).zip(absorbed.iter()).zip(&INPUT_SIGNS)
            {
                let value =
                    hold(if sign > 0 { mixed.saturating_add(feed) } else { mixed.saturating_sub(feed) }, LINE_LIMIT);
                if let Some(place) = ring.get_mut(*head) {
                    *place = value;
                }
                *written |= value;
                *head = next(*head, ring.len());
            }
            *out = hold(sum.wrapping_div(TANK_OUTPUT_DIVISOR).saturating_add(early), LIMIT);
        }
    }

    /// One sample of `input` through the pre-delay, the input filters and
    /// the diffusers: the tank's input at its scale, and the early
    /// reflections at their level, for the output.
    #[inline]
    fn input(&mut self, cells: &mut [i16], rings: &mut Rings<'_>, input: i32, written: &mut i32) -> (i32, i32) {
        // The pre-delay line: written first, so that a pre-delay of
        // nothing reads the input itself.
        let cell = cell_of(input);
        if let Some(place) = cells.get_mut(self.pre_head) {
            *place = cell;
        }
        *written |= i32::from(cell);
        let (tank_input, early) = self.pre_delay_reads(cells);
        self.pre_head = next(self.pre_head, cells.len());

        // The input's tone, then its diffusers.
        let cut = self.high_cut.low_pass(tank_input, self.cut_coefficients[0]);
        let mut diffused = cut.saturating_sub(self.low_cut.low_pass(cut, self.cut_coefficients[1]));
        *written |= self.high_cut.state() | self.low_cut.state();
        for (((ring, head), &gain), &length) in
            rings.diffusers.iter_mut().zip(&mut self.diffuser_heads).zip(&DIFFUSER_GAINS).zip(&DIFFUSER_LENGTHS)
        {
            let (output, stored) = parts::all_pass(ring, *head, diffused, gain, LIMIT);
            diffused = output;
            *written |= stored;
            *head = next(*head, length as usize);
        }
        let feed_gain = self.feed.now()[0];
        let feed = times(diffused, feed_gain).wrapping_div(TANK_INPUT_DIVISOR);
        let early = times(times(early, self.early_gain.towards(self.early_wanted)), feed_gain);
        self.feed.advance();
        self.pre_delay.advance();
        (feed, early)
    }

    /// The pre-delay's read for the tank and the early reflections' sum,
    /// crossfaded while the pre-delay moves.
    fn pre_delay_reads(&self, cells: &[i16]) -> (i32, i32) {
        let PreDelay { from, to, weight, .. } = self.pre_delay;
        let early_wanted = self.early_wanted != 0 || self.early_gain.now() != 0;
        let reads = |samples: u32| {
            let at = |age: u32| {
                let place = back(self.pre_head, age as usize, cells.len());
                signal_of_cell(cells.get(place).copied().unwrap_or(0))
            };
            let tank = at(samples);
            if !early_wanted {
                return (tank, 0);
            }
            // Never sooner than 16 ms after the input (DEC-7771 version 3):
            // the taps' start is held, and all eight move with it.
            let start = samples.max(TAP_START_LEAST);
            let early = TAP_SAMPLES
                .iter()
                .zip(&TAP_GAINS)
                .fold(0_i32, |sum, (&tap, &gain)| sum.saturating_add(times(at(start.saturating_add(tap)), gain)));
            (tank, early)
        };
        let (new_tank, new_early) = reads(to);
        if !weight.moving() {
            return (new_tank, new_early);
        }
        let (old_tank, old_early) = reads(from);
        let share = weight.now()[0];
        let between = |old: i32, new: i32| old.saturating_add(times(new.saturating_sub(old), share));
        (between(old_tank, new_tank), between(old_early, new_early))
    }
}

/// The coefficients of the input filters' cutoffs, given as frequency
/// steps: the high cut's and the low cut's.
fn cut_coefficients(steps: [i32; 2]) -> [Coefficient; 2] {
    steps.map(|step| Coefficient::of(step.cast_unsigned()))
}

/// A line's read length for its length, the depth (both in samples with
/// [`DELAY_BITS`] of fraction for the depth) and the oscillator's value
/// (Q30): `length + depth × sine`, held within the line's reach.
fn read_length(length: u32, depth: i32, sine: i32) -> i32 {
    let middle = i32::try_from(length).unwrap_or(0) << DELAY_BITS;
    let reach = i32::try_from(design::DEPTH_MOST).unwrap_or(0) << DELAY_BITS;
    let swing = times(depth, sine >> LFO_TO_Q28);
    middle.saturating_add(hold(swing, reach))
}

/// The value `delay` samples (with [`DELAY_BITS`] of fraction) before the
/// newest written in `ring`, whose next place to write is `head`: the
/// cubic between the two samples about it.
#[inline]
fn read(ring: &[i32], head: usize, delay: i32) -> i32 {
    let length = ring.len();
    let whole = usize::try_from(delay >> DELAY_BITS).unwrap_or(0);
    let fraction = (delay & DELAY_FRACTION) << DELAY_TO_Q28;
    // The newest sample is one before the head: an age of `whole` is
    // `whole` places back from the head, the one after it one fewer.
    let after = back(head, whole.saturating_sub(1), length);
    let at = |place: usize| ring.get(place).copied().unwrap_or(0);
    let (after, newer, older, before) = if after >= 3 {
        // The common case: the four in order without a wrap.
        match ring.get(after.wrapping_sub(3)..=after) {
            Some(&[before, older, newer, after]) => (after, newer, older, before),
            _ => (0, 0, 0, 0),
        }
    } else {
        let newer = back(after, 1, length);
        let older = back(newer, 1, length);
        (at(after), at(newer), at(older), at(back(older, 1, length)))
    };
    parts::cubic(after, newer, older, before, fraction, LINE_LIMIT)
}

/// The hall reverb: its state, and the storage its caller hands it, cells
/// of 16 bits for the pre-delay line and words of 32 bits for the lines,
/// their all-passes and the diffusers.
#[derive(Clone, Debug)]
#[allow(non_camel_case_types, reason = "DEC-8236: a device's name is always lower case")]
pub struct hallreverb<C, W> {
    cells: C,
    words: W,
    tank: Tank,
}

impl<C: AsMut<[i16]>, W: AsMut<[i32]>> Kernel for hallreverb<C, W> {
    type Cells = C;
    type Words = W;
    type Setup = Setup;

    fn setup(_setup: &mut Setup, _controller: u8, _value: u8) {}

    fn storage(_setup: &Setup) -> Storage {
        Storage { cells: PRE_DELAY_CELLS as usize, words: WORDS as usize }
    }

    fn new(_setup: &Setup, mut cells: C, mut words: W) -> Option<Self> {
        if cells.as_mut().len() != PRE_DELAY_CELLS as usize || words.as_mut().len() != WORDS as usize {
            return None;
        }
        cells.as_mut().fill(0);
        words.as_mut().fill(0);
        Some(Self { cells, words, tank: Tank::new() })
    }

    fn control(&mut self, controller: u8, value: u8) -> Outcome {
        self.tank.set(controller, value)
    }

    fn process(&mut self, inputs: &Inputs<'_>, out: &mut [i32]) {
        let cells = self.cells.as_mut();
        let Some(mut rings) = Rings::of(self.words.as_mut()) else {
            out.fill(0);
            return;
        };
        let mut written = 0_i32;
        let length = out.len().min(inputs.len());
        let mut done = 0;
        while done < length {
            let tank = &mut self.tank;
            if tank.control_left == 0 {
                tank.control();
                tank.control_left = CONTROL_INTERVAL;
            }
            let run = length.saturating_sub(done).min(tank.control_left as usize);
            let Some(part) = out.get_mut(done..done.saturating_add(run)) else { break };
            tank.run(cells, &mut rings, inputs, done, part, &mut written);
            tank.control_left = tank.control_left.saturating_sub(u32::try_from(run).unwrap_or(CONTROL_INTERVAL));
            done = done.saturating_add(run);
        }
        self.tank.sounding = true;
        self.tank.idle.count(out.len(), written != 0);
    }

    fn is_idle(&self) -> bool {
        self.tank.idle.is_idle()
    }

    fn tail(&self) -> Option<u32> {
        let slowest = self.tank.slowest_log2()?;
        let decay = laws::fall_time(slowest, TANK_BITS);
        Some(
            PRE_DELAY_CELLS
                .saturating_add(INPUT_FILTER_TAIL)
                .saturating_add(laws::DIFFUSER_TAIL)
                .saturating_add(self.tank.gains.left())
                .saturating_add(decay),
        )
    }

    fn clear(&mut self) {
        self.cells.as_mut().fill(0);
        self.words.as_mut().fill(0);
        let tank = &mut self.tank;
        tank.high_cut.clear();
        tank.low_cut.clear();
        for pole in tank.shelves.iter_mut().flatten() {
            pole.clear();
        }
        tank.idle.emptied();
    }
}

impl<C, W> hallreverb<C, W> {
    /// The value controller `controller` (102 to 110) was last set to; 0
    /// for any other.
    #[must_use]
    pub fn setting(&self, controller: u8) -> u8 {
        if (DECAY..=laws::LOW_CUT).contains(&controller) { self.tank.value(controller) } else { 0 }
    }

    /// The pre-delay the tank's input is read at, in samples, once any
    /// crossfade has ended.
    #[must_use]
    pub const fn pre_delay(&self) -> u32 {
        self.tank.pre_delay.to
    }

    /// The early reflections' times after the input, in samples, at the
    /// pre-delay [`hallreverb::pre_delay`]: each at least
    /// [`design::EARLIEST_TAP`].
    #[must_use]
    pub fn early_times(&self) -> [u32; design::TAPS] {
        let start = self.tank.pre_delay.to.max(TAP_START_LEAST);
        TAP_SAMPLES.map(|tap| start.saturating_add(tap))
    }
}
