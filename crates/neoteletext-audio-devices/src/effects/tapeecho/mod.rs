//! `tapeecho`, this project's tape-style echo (DEC-7770): an
//! original design, not the emulation of any machine. Its specification
//! is `~/devel/synthesizer-reference/echo/design.md`, named "design" with
//! its section below; it runs on the effect path
//! (`neoteletext-common/docs/audio/effects.md`, DEC-7769).
//!
//! A tape loop with one record head and four playback heads, at one, two,
//! three and four quarters of the tape path from the record head. The
//! tape's speed sets the time; the speed glides when the time is changed,
//! so the pitch of what is already on the tape bends and comes back to
//! pitch exactly, as a tape machine's does (the tape equation of
//! Zavalishin and Parker, DAFx-18). The record path saturates like tape
//! driven hard, and a tone filter and a low cut in the loop make each
//! repeat a little darker and thinner than the one before.
//! The speed wavers slowly (wow) and quickly (flutter).
//! Above 100 % feedback the loop runs into its saturator and holds a
//! self-sustained, darkening sound below full scale instead of clipping.
//!
//! # Controls
//!
//! The effect path's common controllers are the path's
//! ([`super::common`]). The echo's own, each a total function of its value
//! (design section 6), with its value at start:
//!
//! | Controller | Control | Law | At start |
//! |---|---|---|---|
//! | 27, 59 | Time, head 4's at the set speed | the 14-bit value in milliseconds, held to 20 ms and the tape length | 500 ms |
//! | 102 | Feedback | the value in per cent; 121 to 127 hold at 120 | 40 |
//! | 103 to 106 | Heads 1 to 4's levels | MIDI-82's square law | 0, 0, 0, 127 |
//! | 107 | Wow depth | 2.0 % × (v ÷ 127)² | 28: 0.097 % |
//! | 108 | Wow rate | 0.1 Hz × 50^(v ÷ 127) | 71: 0.89 Hz |
//! | 109 | Flutter depth | 0.5 % × (v ÷ 127)² | 31: 0.030 % |
//! | 110 | Flutter rate | 2 Hz × 15^(v ÷ 127) | 80: 11.0 Hz |
//! | 111 | Tone, the loop's high cut | 1.5 kHz × (32 ÷ 3)^(v ÷ 127) | 74: 6.0 kHz |
//! | 112 | Low cut, the loop's | 20 Hz × 25^(v ÷ 127) | 55: 81 Hz |
//! | 113 | Saturation, the drive d | 16^(v ÷ 127) | 32: 2.0 |
//! | 114 | Hiss | off at 0; else -90 + 50 (v - 1) ÷ 126 dBFS | 0 |
//! | 115 | Inertia | 4 s × (v ÷ 127)² shortening, 1.77 times it lengthening | 66: 1.08 s |
//! | 116 | The spring's level (the feature `spring`) | MIDI-82's square law; 0 leaves the spring idle | 0 |
//! | 117 | The spring's decay, its loop gain's size | 0.4 + 0.5 v ÷ 127, applied negative | 76: 0.70 |
//! | 118 | The spring's length, the period of its repeats | 30 + 50 v ÷ 127 ms | 65: 55.6 ms |
//! | 119 | Tape length, in the setup only | 0.5 s × (v + 1), v held to 32 | 7: 4.0 s |
//!
//! A change is smoothed so that it does not click (design section 6):
//! levels and feedback by MIDI-82's slew, filter frequencies and every
//! other law by a one-pole of 5 ms at the control rate, the time by the
//! inertia. Settings given before the first sample (the setup's) stand
//! at once.
//!
//! # The spring
//!
//! Behind the feature `spring`, the echo has its optional spring (design
//! section 8): one dispersive all-pass loop, fed by the input and the
//! heads at the spring level, its output added to the heads' (`spring`).
//! Without the feature, controllers 116 to 118 are taken and kept and
//! change nothing, and a caller that sets them hears the echo alone.
//!
//! # Memory and work
//!
//! The caller's storage is the tape: [`Setup::cells`] cells and one
//! coordinate word for each 64 of them ([`Kernel::storage`]), fixed by the
//! tape length in the setup (design section 9). The rest is inline.
//! The work per sample is constant at a steady speed: for each head that
//! is heard, its step along the tape and its cubic read (a head not heard
//! is not followed, and finds its place by search when it is next heard);
//! the saturator at twice the rate between two half-band filters; the
//! hiss, tone and low cut; and the speed once every 64 samples. While the
//! inputs are silent and the tape is all zeros the kernel is idle and
//! costs nothing (design section 10).

mod motion;
mod record;
#[cfg(feature = "spring")]
mod spring;
mod tables;
mod tape;

use motion::{SLOWEST, Speed, TIME_BITS, Waver};
use record::{RECORD_DELAY, Record, cell_of};
use tables::{
    DRIVE, FLUTTER_DEPTH, FLUTTER_RATE, HISS, INERTIA_LENGTHENING, INERTIA_SHORTENING, INVERSE_DRIVE, LOW_CUT,
    SMOOTHING, TONE_GAIN, TONE_SOLUTION, WOW_DEPTH, WOW_NOISE_GAIN, WOW_RATE,
};
use tape::{BLOCK_CELLS, BLOCK_SHIFT, DISTANCES, HEADS, Head, Tape};

use super::{Idle, Inputs, Kernel, PULLED_BLOCK_SAMPLES, Storage, scale};
use crate::SAMPLE_RATE;
use crate::analog::filter::ONE_Q28;
use crate::analog::fixed::{mul_high_unsigned, scale as scale_q31};
use crate::analog::volume::{VolumeGain, wanted};
use crate::midi::{DATA_MAX, Outcome};

/// The time's coarse controller, and its fine one 32 higher (MIDI-75: a
/// coarse value sets the seven high bits and clears the low).
///
/// Source: design section 6 ("the coarse and fine pair 27 and 59");
/// MIDI-78 rule 5.
pub const TIME_COARSE: u8 = 27;
/// The time's fine controller.
///
/// Source: design section 6.
pub const TIME_FINE: u8 = 59;
const _: () = assert!(TIME_FINE == TIME_COARSE + 32);
/// Feedback.
///
/// Source: design section 6.
pub const FEEDBACK: u8 = 102;
// The family's own controllers start where the path leaves them.
const _: () = assert!(FEEDBACK == super::common::FAMILY_FIRST);
/// Head 1's level; head `k`'s is this plus `k - 1`.
///
/// Source: design section 6.
pub const HEAD_LEVEL_FIRST: u8 = 103;
/// Head 4's level.
///
/// Source: design section 6.
pub const HEAD_LEVEL_LAST: u8 = 106;
const _: () = assert!((HEAD_LEVEL_LAST - HEAD_LEVEL_FIRST) as usize + 1 == HEADS);
/// Wow depth.
///
/// Source: design section 6.
pub const WOW_DEPTH_CONTROLLER: u8 = 107;
/// Wow rate.
///
/// Source: design section 6.
pub const WOW_RATE_CONTROLLER: u8 = 108;
/// Flutter depth.
///
/// Source: design section 6.
pub const FLUTTER_DEPTH_CONTROLLER: u8 = 109;
/// Flutter rate.
///
/// Source: design section 6.
pub const FLUTTER_RATE_CONTROLLER: u8 = 110;
/// Tone, the loop's high cut.
///
/// Source: design section 6.
pub const TONE_CONTROLLER: u8 = 111;
/// Low cut.
///
/// Source: design section 6.
pub const LOW_CUT_CONTROLLER: u8 = 112;
/// Saturation, the drive.
///
/// Source: design section 6.
pub const SATURATION: u8 = 113;
/// Hiss.
///
/// Source: design section 6.
pub const HISS_CONTROLLER: u8 = 114;
/// Inertia.
///
/// Source: design section 6.
pub const INERTIA: u8 = 115;
/// The spring's level: with no effect without the feature `spring`.
///
/// Source: design section 6.
pub const SPRING_LEVEL: u8 = 116;
/// The spring's decay: with no effect without the feature `spring`.
///
/// Source: design section 6.
pub const SPRING_DECAY: u8 = 117;
/// The spring's length: with no effect without the feature `spring`.
///
/// Source: design section 6.
pub const SPRING_LENGTH: u8 = 118;
/// The tape length, read from the setup only.
///
/// Source: design section 6.
pub const TAPE_LENGTH: u8 = 119;

/// The values at start (design section 6's defaults).
///
/// Source: design section 6, table, column "Default".
pub mod default {
    /// The time in milliseconds.
    pub const TIME_MS: u16 = 500;
    /// Feedback, per cent.
    pub const FEEDBACK: u8 = 40;
    /// Heads 1 to 4's levels: head 4 alone.
    pub const HEAD_LEVELS: [u8; super::HEADS] = [0, 0, 0, 127];
    /// Wow depth: 0.097 %.
    pub const WOW_DEPTH: u8 = 28;
    /// Wow rate: 0.89 Hz.
    pub const WOW_RATE: u8 = 71;
    /// Flutter depth: 0.030 %.
    pub const FLUTTER_DEPTH: u8 = 31;
    /// Flutter rate: 11.0 Hz.
    pub const FLUTTER_RATE: u8 = 80;
    /// Tone: 6.0 kHz.
    pub const TONE: u8 = 74;
    /// Low cut: 81 Hz.
    pub const LOW_CUT: u8 = 55;
    /// Saturation: a drive of 2.0.
    pub const SATURATION: u8 = 32;
    /// Hiss: off.
    pub const HISS: u8 = 0;
    /// Inertia: 1.08 s shortening.
    pub const INERTIA: u8 = 66;
    /// The spring's level, decay and length.
    pub const SPRING: [u8; 3] = [0, 76, 65];
    /// The tape length: 4.0 s.
    pub const TAPE_LENGTH: u8 = 7;
}

/// The highest feedback, per cent; values above hold at it.
///
/// Source: design section 6, controller 102 ("0 to 120; 121 to 127 hold
/// at 120").
const FEEDBACK_MOST: u8 = 120;
/// Per cent in a whole.
const PERCENT: u64 = 100;

/// The shortest time in milliseconds.
///
/// Source: design section 6 ("held to at least 20 ms").
const TIME_SHORTEST_MS: u32 = 20;
/// Milliseconds in a second.
const MS_PER_SECOND: u32 = 1_000;
/// Samples in a millisecond.
const SAMPLES_PER_MS: u32 = SAMPLE_RATE / MS_PER_SECOND;
const _: () = assert!(SAMPLES_PER_MS * MS_PER_SECOND == SAMPLE_RATE);
/// Bits of a controller's value: the fine controller's share of the
/// time's 14 bits.
const FINE_BITS: u32 = 7;
/// The fine part's mask.
const FINE_MASK: u16 = (1 << FINE_BITS) - 1;

/// The tape length's unit, milliseconds: the length is `v + 1` of them.
///
/// Source: design section 6, controller 119 ("0.5 s × (v + 1)").
const TAPE_UNIT_MS: u32 = 500;
/// The highest tape length's value: 16.5 s.
///
/// Source: design section 6, controller 119 ("v at most 32 (16.5 s);
/// higher values hold at 32").
pub const TAPE_LENGTH_MOST: u8 = 32;
/// Cells for each unit of tape length: its samples times 1.025, the most
/// wow and flutter slow the tape (design section 3).
const CELLS_PER_UNIT: usize = (SAMPLE_RATE * TAPE_UNIT_MS / MS_PER_SECOND * SLOWEST.0 / SLOWEST.1) as usize;
const _: () = assert!(CELLS_PER_UNIT == 24_600);
const _: () = assert!((SAMPLE_RATE * TAPE_UNIT_MS / MS_PER_SECOND * SLOWEST.0).is_multiple_of(SLOWEST.1));

/// Samples between two settings of the speed: a block of the tape.
const CONTROL_SAMPLES: usize = BLOCK_CELLS;
const _: () = assert!(SAMPLE_RATE as usize / CONTROL_SAMPLES == tables::CONTROL_RATE as usize);

/// The left shift of a count of samples below a block that makes the
/// upper word of its product with a block's advance the advance times it
/// over the block's samples.
const BLOCK_PRODUCT_SHIFT: u32 = u32::BITS - BLOCK_SHIFT;
const _: () = assert!((RECORD_DELAY as usize) < BLOCK_CELLS);

/// The settings the tape echo's memory follows: its tape length.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Setup {
    /// Controller 119's value, 0 to [`TAPE_LENGTH_MOST`].
    pub tape: u8,
}

impl Default for Setup {
    fn default() -> Self {
        Self { tape: default::TAPE_LENGTH }
    }
}

impl Setup {
    /// The tape length in milliseconds, the longest time.
    #[must_use]
    pub const fn tape_ms(self) -> u32 {
        TAPE_UNIT_MS.saturating_mul((self.tape_value() as u32).saturating_add(1))
    }

    /// Controller 119's value, held to [`TAPE_LENGTH_MOST`].
    const fn tape_value(self) -> u8 {
        if self.tape > TAPE_LENGTH_MOST { TAPE_LENGTH_MOST } else { self.tape }
    }

    /// The tape's cells: the tape length's samples times 1.025 (design
    /// section 9), rounded up to whole blocks of 64, and one block more.
    /// The block being written holds, beyond the record head, the oldest
    /// cells of the pass before, whose coordinates it has just replaced;
    /// the block more keeps the longest time with its slowest wow outside
    /// them.
    #[must_use]
    pub const fn cells(self) -> usize {
        let tape = CELLS_PER_UNIT.saturating_mul((self.tape_value() as usize).saturating_add(1));
        tape.next_multiple_of(BLOCK_CELLS).saturating_add(BLOCK_CELLS)
    }

    /// The tape's blocks, each with its stored coordinate.
    #[must_use]
    pub const fn blocks(self) -> usize {
        self.cells() >> BLOCK_SHIFT
    }

    /// The words of storage: a coordinate for each block, and the
    /// spring's history and delay line where the feature `spring` builds
    /// it (design section 9).
    #[must_use]
    pub const fn words(self) -> usize {
        #[cfg(feature = "spring")]
        let spring = spring::WORDS;
        #[cfg(not(feature = "spring"))]
        let spring = 0;
        self.blocks().saturating_add(spring)
    }
}
// The memory at the default tape length: 196,800 cells of the tape and
// one block more (design section 9: 405,900 bytes, and 132 more here).
const _: () = {
    let setup = Setup { tape: default::TAPE_LENGTH };
    assert!(setup.cells() == 196_800 + BLOCK_CELLS && setup.blocks() == 3_076);
};

/// A gain moved by MIDI-82's slew: a head's level or the feedback.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Level {
    /// The gain asked for, Q28.
    wanted: i32,
    gain: VolumeGain,
}

impl Level {
    const fn at(wanted: i32) -> Self {
        Self { wanted, gain: VolumeGain::at(wanted) }
    }

    /// Asks for `wanted`, at once before the first sample.
    const fn set(&mut self, wanted: i32, at_once: bool) {
        self.wanted = wanted;
        if at_once {
            self.gain = VolumeGain::at(wanted);
        }
    }

    /// The gain of the next sample.
    #[inline]
    fn next(&mut self) -> i32 {
        if self.gain.now() == self.wanted { self.wanted } else { self.gain.towards(self.wanted) }
    }

    /// Whether the gain is nothing and is asked to stay so.
    const fn is_silent(self) -> bool {
        self.wanted == 0 && self.gain.now() == 0
    }

    /// The larger of the gain asked for and the gain as it stands.
    fn most(self) -> i32 {
        self.wanted.max(self.gain.now())
    }
}

/// The feedback's gain, Q28, of its controller's value.
fn feedback_gain(value: u8) -> i32 {
    let per_cent = u64::from(value.min(FEEDBACK_MOST));
    i32::try_from((per_cent << ONE_Q28.trailing_zeros()).checked_div(PERCENT).unwrap_or(0)).unwrap_or(0)
}

/// Bits of fraction of a smoothed control's place on its law.
///
/// Source: own choice: a 5 ms one-pole at the control rate moves by at
/// least a 2¹⁶th of a controller step before it arrives.
const POSITION_BITS: u32 = 16;
/// The mask of that fraction.
const POSITION_MASK: u32 = (1 << POSITION_BITS) - 1;
/// The left shift that brings that fraction to the top of a word.
const POSITION_FRACTION_SHIFT: u32 = u32::BITS - POSITION_BITS;

/// A control read through its law's table (`tables`), whose place on the
/// table moves toward its value by a one-pole of 5 ms at the control rate,
/// the table read by a straight line between entries.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Smoothed {
    /// The place on the table as it stands, and as asked, with
    /// [`POSITION_BITS`] of fraction.
    now: u32,
    wanted: u32,
}

impl Smoothed {
    const fn at(value: u8) -> Self {
        let place = (value as u32) << POSITION_BITS;
        Self { now: place, wanted: place }
    }

    /// Asks for `value`, at once before the first sample.
    fn set(&mut self, value: u8, at_once: bool) {
        self.wanted = u32::from(value.min(DATA_MAX)) << POSITION_BITS;
        if at_once {
            self.now = self.wanted;
        }
    }

    /// One step of the one-pole. A step that would be nothing arrives.
    fn tick(&mut self) {
        let difference = self.wanted.cast_signed().wrapping_sub(self.now.cast_signed());
        let step = scale_q31(difference, SMOOTHING.cast_signed());
        self.now = if step == 0 { self.wanted } else { self.now.wrapping_add_signed(step) };
    }

    /// `table` at the place as it stands.
    fn of(self, table: &[u32; 128]) -> u32 {
        let index = (self.now >> POSITION_BITS) as usize;
        let here = table.get(index).copied().unwrap_or(0);
        let next = table.get(index.wrapping_add(1)).copied().unwrap_or(here);
        let between = (self.now & POSITION_MASK) << POSITION_FRACTION_SHIFT;
        if next >= here {
            here.wrapping_add(mul_high_unsigned(next.wrapping_sub(here), between))
        } else {
            here.wrapping_sub(mul_high_unsigned(here.wrapping_sub(next), between))
        }
    }

    /// The control at the larger of its place and the place asked for,
    /// standing there: for laws that rise with their value.
    #[cfg(feature = "spring")]
    const fn most(self) -> Self {
        let place = if self.now > self.wanted { self.now } else { self.wanted };
        Self { now: place, wanted: place }
    }

    /// Whether the control stands at nothing and is asked for nothing.
    const fn is_off(self) -> bool {
        self.now == 0 && self.wanted == 0
    }
}

/// The share of a pass by which a tail is lengthened against what its
/// estimate leaves out (the half-band filters' ripple, the change of a
/// sound's energy when the tape plays it at a wavering speed), as a
/// fraction: 103 / 100.
///
/// Source: own choice: three per cent, above the half-band filter's
/// passband ripple and the 2.5 % the speed may waver by.
const TAIL_MARGIN: (u64, u64) = (103, 100);
/// The quietest level a tail's estimate starts from, as a power of two:
/// a tape of full-scale cells holds, at its longest, the energy of a
/// sample 2²⁵ units of a cell above one, and a repeat is silent once it
/// is below one unit, which its write rounds to zero.
///
/// Source: own derivation: the tape's longest ring, 812,064 cells, is
/// within 2²⁰, and the energy of 2²⁰ cells of 2¹⁵ is that of one of
/// 2^(15 + 10).
const TAIL_BITS: u32 = 25;
const _: () = assert!(Setup { tape: TAPE_LENGTH_MOST }.cells() <= 1 << (2 * (TAIL_BITS - 15)));

/// The divisor of a time times a head's number and [`SLOWEST`]'s
/// numerator that gives the head's pass at the slowest speed.
const SLOWEST_PASS_DIVISOR: u64 = HEADS as u64 * SLOWEST.1 as u64;

/// The tape echo over its storage: [`Setup::cells`] cells and
/// [`Setup::blocks`] words.
#[derive(Clone, Debug)]
#[allow(non_camel_case_types, reason = "DEC-8236: a device's name is always lower case")]
pub struct tapeecho<C, W> {
    setup: Setup,
    cells: C,
    words: W,
    tape: Tape,
    heads: [Head; HEADS],
    /// Whether each head has its place on the tape: a head not heard is
    /// not followed.
    placed: [bool; HEADS],
    levels: [Level; HEADS],
    feedback: Level,
    /// The time's controllers, the 14-bit value in milliseconds.
    time: u16,
    speed: Speed,
    inertia: u8,
    wow_depth: Smoothed,
    wow_rate: Smoothed,
    flutter_depth: Smoothed,
    flutter_rate: Smoothed,
    tone: Smoothed,
    low_cut: Smoothed,
    saturation: Smoothed,
    hiss: Smoothed,
    /// The spring's controllers 116 to 118, as last set.
    spring_values: [u8; 3],
    /// The spring, its level, its decay and its length.
    #[cfg(feature = "spring")]
    spring: spring::Spring,
    #[cfg(feature = "spring")]
    spring_level: Level,
    #[cfg(feature = "spring")]
    spring_decay: Smoothed,
    #[cfg(feature = "spring")]
    spring_length: Smoothed,
    /// Whether the spring is run this block: it is heard, or still holds
    /// sound; and whether it held none at the end of the last block.
    #[cfg(feature = "spring")]
    spring_running: bool,
    #[cfg(feature = "spring")]
    spring_resting: bool,
    record: Record,
    waver: Waver,
    /// The block's drive (Q26), its reciprocal (Q30) and hiss gain (Q31).
    drive: u32,
    inverse: u32,
    hiss_gain: u32,
    /// How much nearer the record head the heads read, in coordinate
    /// units: the record path's delay at the block's speed.
    compensation: u32,
    idle: Idle,
    /// Whether a sample has been rendered: before it, a setting stands at
    /// once.
    started: bool,
}

impl<C, W> tapeecho<C, W> {
    /// The time in milliseconds the controllers set, held to its range.
    fn time_ms(&self) -> u32 {
        u32::from(self.time).clamp(TIME_SHORTEST_MS, self.setup.tape_ms())
    }

    /// Sets the speed's time from the controllers.
    fn set_time(&mut self) {
        let samples = self.time_ms().saturating_mul(SAMPLES_PER_MS) << TIME_BITS;
        self.speed.set(samples.cast_signed());
        if !self.started {
            self.speed.settle();
        }
    }

    /// The time in milliseconds the controllers set, held to its range
    /// (20 ms to the tape length).
    #[must_use]
    pub fn time(&self) -> u32 {
        self.time_ms()
    }

    /// The setup the echo was made for.
    #[must_use]
    pub const fn setup(&self) -> Setup {
        self.setup
    }

    /// The spring's controllers 116 to 118, as last set (with no effect
    /// without the feature `spring`).
    #[must_use]
    pub const fn spring(&self) -> [u8; 3] {
        self.spring_values
    }
}

impl<C: AsMut<[i16]>, W: AsMut<[i32]>> tapeecho<C, W> {
    /// Lays the tape out at the set time, standing still there, and
    /// starts the heads from its oldest cell: at the first sample, and
    /// whenever the tape is silent after being idle, when whatever time
    /// the controllers have set since would have been reached.
    fn restart(&mut self) {
        self.speed.settle();
        let advance = self.speed.advance(0);
        let words = self.words.as_mut();
        let blocks = self.setup.blocks().min(words.len());
        self.tape.restart(words.get_mut(..blocks).unwrap_or_default(), advance);
        self.placed = [false; HEADS];
        // Counted as sounding from here, so that a restart is not made
        // again at once by hiss too quiet to leave a nonzero cell.
        self.idle.count(0, true);
    }

    /// The settings of the next block, at its start (design section 5).
    fn control_tick(&mut self) {
        for smoothed in [
            &mut self.wow_depth,
            &mut self.wow_rate,
            &mut self.flutter_depth,
            &mut self.flutter_rate,
            &mut self.tone,
            &mut self.low_cut,
            &mut self.saturation,
            &mut self.hiss,
        ] {
            smoothed.tick();
        }
        self.record.set_filters(self.tone.of(&TONE_GAIN), self.tone.of(&TONE_SOLUTION), self.low_cut.of(&LOW_CUT));
        self.drive = self.saturation.of(&DRIVE);
        self.inverse = self.saturation.of(&INVERSE_DRIVE);
        self.hiss_gain = self.hiss.of(&HISS);
        let modulation = self.waver.tick(
            self.wow_rate.of(&WOW_RATE),
            self.wow_rate.of(&WOW_NOISE_GAIN),
            self.wow_depth.of(&WOW_DEPTH),
            self.flutter_rate.of(&FLUTTER_RATE),
            self.flutter_depth.of(&FLUTTER_DEPTH),
        );
        let inertia = usize::from(self.inertia);
        let shortening = INERTIA_SHORTENING.get(inertia).copied().unwrap_or(0);
        let lengthening = INERTIA_LENGTHENING.get(inertia).copied().unwrap_or(0);
        let advance = self.speed.tick(shortening, lengthening, modulation);
        let words = self.words.as_mut();
        let blocks = self.setup.blocks().min(words.len());
        let (tape_words, spring_words) = words.split_at_mut(blocks);
        self.tape.begin_block(tape_words, advance);
        #[cfg(feature = "spring")]
        {
            self.spring_decay.tick();
            self.spring_length.tick();
            self.spring.tick(self.spring_length.of(&tables::SPRING_DELAY), self.spring_decay.of(&tables::SPRING_DECAY));
            self.spring_running = !self.spring_level.is_silent() || !self.spring.is_idle(spring_words);
        }
        #[cfg(not(feature = "spring"))]
        let _ = spring_words;
        for (head, &placed) in self.heads.iter_mut().zip(&self.placed) {
            if placed {
                self.tape.guard(head);
            }
        }
        self.compensation = mul_high_unsigned(advance, RECORD_DELAY << BLOCK_PRODUCT_SHIFT);
    }
}

impl<C: AsMut<[i16]>, W: AsMut<[i32]>> Kernel for tapeecho<C, W> {
    type Cells = C;
    type Words = W;
    type Setup = Setup;

    fn setup(setup: &mut Setup, controller: u8, value: u8) {
        if controller == TAPE_LENGTH && value <= DATA_MAX {
            setup.tape = value.min(TAPE_LENGTH_MOST);
        }
    }

    fn storage(setup: &Setup) -> Storage {
        Storage { cells: setup.cells(), words: setup.words() }
    }

    fn new(setup: &Setup, mut cells: C, mut words: W) -> Option<Self> {
        if cells.as_mut().len() != setup.cells() || words.as_mut().len() != setup.words() {
            return None;
        }
        cells.as_mut().fill(0);
        words.as_mut().fill(0);
        let longest = u32::try_from(setup.cells()).unwrap_or(u32::MAX);
        let mut echo = Self {
            setup: *setup,
            cells,
            words,
            tape: Tape::new(setup.cells()),
            heads: [Head::default(); HEADS],
            placed: [false; HEADS],
            levels: default::HEAD_LEVELS.map(|value| Level::at(wanted(value))),
            feedback: Level::at(feedback_gain(default::FEEDBACK)),
            time: default::TIME_MS,
            speed: Speed::new(0),
            inertia: default::INERTIA,
            wow_depth: Smoothed::at(default::WOW_DEPTH),
            wow_rate: Smoothed::at(default::WOW_RATE),
            flutter_depth: Smoothed::at(default::FLUTTER_DEPTH),
            flutter_rate: Smoothed::at(default::FLUTTER_RATE),
            tone: Smoothed::at(default::TONE),
            low_cut: Smoothed::at(default::LOW_CUT),
            saturation: Smoothed::at(default::SATURATION),
            hiss: Smoothed::at(default::HISS),
            spring_values: default::SPRING,
            #[cfg(feature = "spring")]
            spring: spring::Spring::new(),
            #[cfg(feature = "spring")]
            spring_level: Level::at(wanted(default::SPRING[0])),
            #[cfg(feature = "spring")]
            spring_decay: Smoothed::at(default::SPRING[1]),
            #[cfg(feature = "spring")]
            spring_length: Smoothed::at(default::SPRING[2]),
            #[cfg(feature = "spring")]
            spring_running: false,
            #[cfg(feature = "spring")]
            spring_resting: true,
            record: Record::new(),
            waver: Waver::new(),
            drive: 0,
            inverse: 0,
            hiss_gain: 0,
            compensation: 0,
            idle: Idle::new(longest),
            started: false,
        };
        echo.set_time();
        Some(echo)
    }

    fn control(&mut self, controller: u8, value: u8) -> Outcome {
        if value > DATA_MAX {
            return Outcome::PassedOver;
        }
        let at_once = !self.started;
        match controller {
            TIME_COARSE => {
                self.time = u16::from(value) << FINE_BITS;
                self.set_time();
            }
            TIME_FINE => {
                self.time = (self.time & !FINE_MASK) | u16::from(value);
                self.set_time();
            }
            FEEDBACK => self.feedback.set(feedback_gain(value), at_once),
            HEAD_LEVEL_FIRST..=HEAD_LEVEL_LAST => {
                if let Some(level) = self.levels.get_mut(usize::from(controller.wrapping_sub(HEAD_LEVEL_FIRST))) {
                    level.set(wanted(value), at_once);
                }
            }
            WOW_DEPTH_CONTROLLER => self.wow_depth.set(value, at_once),
            WOW_RATE_CONTROLLER => self.wow_rate.set(value, at_once),
            FLUTTER_DEPTH_CONTROLLER => self.flutter_depth.set(value, at_once),
            FLUTTER_RATE_CONTROLLER => self.flutter_rate.set(value, at_once),
            TONE_CONTROLLER => self.tone.set(value, at_once),
            LOW_CUT_CONTROLLER => self.low_cut.set(value, at_once),
            SATURATION => self.saturation.set(value, at_once),
            HISS_CONTROLLER => self.hiss.set(value, at_once),
            INERTIA => self.inertia = value,
            SPRING_LEVEL..=SPRING_LENGTH => {
                if let Some(kept) = self.spring_values.get_mut(usize::from(controller.wrapping_sub(SPRING_LEVEL))) {
                    *kept = value;
                }
                #[cfg(feature = "spring")]
                match controller {
                    SPRING_LEVEL => self.spring_level.set(wanted(value), at_once),
                    SPRING_DECAY => self.spring_decay.set(value, at_once),
                    _ => self.spring_length.set(value, at_once),
                }
            }
            // The tape is fixed at the start; the setup's own value is
            // taken again without change, any other passed over.
            TAPE_LENGTH if value.min(TAPE_LENGTH_MOST) == self.setup.tape_value() => {}
            _ => return Outcome::PassedOver,
        }
        Outcome::Applied
    }

    fn process(&mut self, inputs: &Inputs<'_>, out: &mut [i32]) {
        // From silence the tape starts again at the set time: nothing on
        // it is lost, and the heads find their places at once.
        if self.idle.is_idle() {
            self.restart();
        }
        self.started = true;
        let mut sounded = false;
        #[cfg(feature = "spring")]
        let mut spring_inputs = [0i32; PULLED_BLOCK_SAMPLES];
        for (sample, place) in out.iter_mut().enumerate().take(inputs.len()) {
            if self.tape.at_block_start() {
                self.control_tick();
            }
            let cells = self.cells.as_mut();
            let words = self.words.as_mut();
            let blocks = self.setup.blocks().min(words.len());
            let words = words.get(..blocks).unwrap_or_default();
            let input = inputs.sum(sample);
            let now = self.tape.now().wrapping_add(self.compensation);
            let mut heads = 0i32;
            for (((head, placed), level), distance) in
                self.heads.iter_mut().zip(&mut self.placed).zip(&mut self.levels).zip(DISTANCES)
            {
                // A head that is not heard is not followed: it finds its
                // place again, by search, when it is next heard.
                if level.is_silent() {
                    *placed = false;
                    continue;
                }
                if !*placed {
                    *head = self.tape.unplaced();
                    *placed = true;
                }
                let target = now.wrapping_sub(distance);
                self.tape.follow(words, head, target);
                let gain = level.next();
                if gain != 0 {
                    let read = self.tape.read(cells, head, target);
                    // At full level the product is the read itself.
                    heads = heads.saturating_add(if gain == ONE_Q28 { read } else { scale(read, gain) });
                }
            }
            // The spring hears the input and the heads at its level, and runs
            // over the block once it is gathered.
            #[cfg(feature = "spring")]
            if let Some(fed) = spring_inputs.get_mut(sample) {
                *fed = scale(input.saturating_add(heads), self.spring_level.next());
            }
            *place = heads;
            let sum = input.saturating_add(scale(heads, self.feedback.next()));
            let cell = cell_of(self.record.process(sum, self.drive, self.inverse, self.hiss_gain));
            sounded |= input != 0 || cell != 0;
            self.tape.write(cells, cell);
        }
        self.idle.count(out.len(), sounded);
        #[cfg(feature = "spring")]
        {
            let words = self.words.as_mut();
            let spring_words = words.get_mut(self.setup.blocks().min(words.len())..).unwrap_or_default();
            if self.spring_running {
                self.spring.process(spring_words, spring_inputs.get(..out.len()).unwrap_or_default(), out);
            }
            self.spring_resting = self.spring.is_idle(spring_words);
        }
    }

    /// Idle once a whole tape's length has passed with no sound heard and
    /// none written: every cell is then zero (design section 10). Never
    /// while hiss is on, which the tape takes from silence.
    fn is_idle(&self) -> bool {
        #[cfg(feature = "spring")]
        let spring_resting = self.spring_resting;
        #[cfg(not(feature = "spring"))]
        let spring_resting = true;
        self.idle.is_idle() && self.hiss.is_off() && spring_resting
    }

    /// An upper estimate of the samples a silent input takes to give exact
    /// silence: `None` while hiss is on (the tape always holds it) or while
    /// the loop's gain, the feedback times the heads' levels together, is
    /// at least one (a sound sustained, the author's choice). Each pass of
    /// the loop then leaves at most that gain of a sound's energy (no
    /// filter, read or saturation in it passes more than all of a signal at
    /// any frequency), and a repeat is silent once its energy is below that
    /// of one unit of a cell: so it is the passes that takes from a full
    /// tape, each as long as the longest heard head at the slowest speed,
    /// and one pass more for the last to be read.
    fn tail(&self) -> Option<u32> {
        if !self.hiss.is_off() {
            return None;
        }
        let levels: u64 = self.levels.iter().map(|&level| u64::try_from(level.most()).unwrap_or(0)).sum();
        let feedback = u64::try_from(self.feedback.most()).unwrap_or(0);
        let one = u64::from(ONE_Q28.cast_unsigned());
        let gain = (feedback.saturating_mul(levels) >> ONE_Q28.trailing_zeros())
            .saturating_mul(TAIL_MARGIN.0)
            .checked_div(TAIL_MARGIN.1)
            .unwrap_or(u64::MAX);
        if gain >= one {
            return None;
        }
        let passes = passes_to_silence(gain).saturating_add(1);
        let longest_head =
            self.levels.iter().rposition(|&level| level.most() > 0).map_or(0, |head| head.saturating_add(1));
        let time = u64::from(self.speed.longest());
        let pass = time
            .saturating_mul(longest_head as u64)
            .saturating_mul(u64::from(SLOWEST.0))
            .checked_div(SLOWEST_PASS_DIVISOR)
            .unwrap_or(u64::MAX)
            .saturating_add(u64::from(RECORD_DELAY))
            .saturating_add(BLOCK_CELLS as u64);
        let tail = pass.saturating_mul(passes).saturating_add(PULLED_BLOCK_SAMPLES as u64);
        // The spring rings on after the last of the echo reaches it: its
        // loop's gain is at most 0.9 (design section 10), and a pass round
        // it is its delay and the cascade's longest group delay.
        #[cfg(feature = "spring")]
        let tail = if self.spring_level.most() > 0 || !self.spring_resting {
            let decay = u64::from(self.spring_decay.most().of(&tables::SPRING_DECAY))
                .saturating_mul(TAIL_MARGIN.0)
                .checked_div(TAIL_MARGIN.1)
                .unwrap_or(u64::MAX);
            let pass = u64::from(self.spring_length.most().of(&tables::SPRING_DELAY) >> spring::DELAY_BITS)
                .saturating_add(u64::from(spring::LONGEST_GROUP_DELAY))
                .saturating_add(u64::from(spring::WANDER_REACH));
            tail.saturating_add(pass.saturating_mul(passes_to_silence(decay).saturating_add(1)))
        } else {
            tail
        };
        Some(u32::try_from(tail).unwrap_or(u32::MAX))
    }

    fn clear(&mut self) {
        self.cells.as_mut().fill(0);
        // The tape's coordinates are laid again at the next sound; the
        // spring's history and line are emptied.
        self.words.as_mut().fill(0);
        #[cfg(feature = "spring")]
        {
            self.spring.clear();
            self.spring_resting = true;
            self.spring_running = false;
        }
        self.record.clear();
        self.idle.emptied();
    }
}

/// The passes of a loop of gain `gain` (Q28, below one) after which a
/// sound has fallen by 2^[`TAIL_BITS`]: the least `n` for which `gain^n` is
/// below 2^-[`TAIL_BITS`], found by squaring and then by halves.
fn passes_to_silence(gain: u64) -> u64 {
    /// Q32 of the products, and its one.
    const BITS: u32 = 32;
    const ONE: u64 = 1 << BITS;
    const QUIET: u64 = ONE >> TAIL_BITS;
    /// From Q28 to Q32.
    const WIDEN: u32 = BITS - ONE_Q28.trailing_zeros();
    let gain = gain << WIDEN;
    // gain^(2^k) for k from 0, until one is quiet.
    let mut powers = [0u64; u64::BITS as usize];
    let mut last = 0;
    let mut power = gain;
    for (index, slot) in powers.iter_mut().enumerate() {
        *slot = power;
        last = index;
        if power < QUIET {
            break;
        }
        power = power.saturating_mul(power) >> BITS;
    }
    // The longest run of passes that leaves the sound not yet quiet.
    let mut left = ONE;
    let mut passes = 0u64;
    for index in (0..=last).rev() {
        let next = left.saturating_mul(powers.get(index).copied().unwrap_or(0)) >> BITS;
        if next >= QUIET {
            left = next;
            passes = passes.saturating_add(1 << index);
        }
    }
    passes.saturating_add(1)
}
