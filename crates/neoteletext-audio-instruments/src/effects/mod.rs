//! The effect path (`neoteletext-common/docs/audio/effects.md`, DEC-7769):
//! what every effect shares, on which the echo, the reverb and the vocoder
//! are built (DEC-7770, DEC-7771, DEC-7772).
//!
//! An effect is a local sound of an effect codec (effects.md section 4). It
//! plays on one of a view's audio channels, as any local sound does, and
//! makes its samples from the samples of the channels numbered below its
//! own: the mixer's taps, which reach it one pulled block late (section 2).
//! Its output is the voice of its channel, so the channel's gain, fades and
//! ducking, the master volume, the mute, the limiter and the device follow
//! as for any sound.
//!
//! - [`Kernel`]: what an effect family implements, its processing alone.
//!   A kernel owns no memory: it is generic over the storage its caller
//!   hands it, and its constructor refuses storage of the wrong size.
//! - [`common`]: the controllers every family shares (section 3) with
//!   their laws and slews: 7 the return level, 20 to 23 the input levels,
//!   24 the take mask, 25 the mix, and 120, 121 and 123.
//! - [`Effect`]: a kernel behind the common controllers: the input stage
//!   (taps times levels), the kernel, the mix law, the return level and
//!   the fade of controller 120, rendered from taps to samples.
//! - [`family`]: the families by code and by name, and [`AnyEffect`], an
//!   effect of any family, which [`crate::local::Local`] holds.
//! - [`interface`]: each family's settings as a page's rules read them,
//!   which builds under the feature `interface` alone too.
//! - `hallreverb` (feature `hallreverb`): the hall reverb (DEC-7771),
//!   code 23.
//! - `bandvocoder` (feature `bandvocoder`): the channel vocoder, code 24
//!   (DEC-7772).
//! - [`passthrough`]: a kernel that hands its input on, behind a delay a
//!   setup controller sizes: never a codec, for testing the path before
//!   any device exists.
//! - `tapeecho` (the feature `tapeecho`): the tape echo, codec 22
//!   (DEC-7770).
//!
//! # Signals
//!
//! A tap's 16-bit sample is widened to an `i32` with [`FRACTION_BITS`]
//! bits of fraction, so full scale is [`FULL_SCALE`], 2²³, inside the
//! analogue blocks' [`crate::analog::LEVEL`] and [`crate::analog::LIMIT`]
//! (effects.md section 8). Gains are Q28. Every product on a path inside
//! a loop rounds toward zero ([`fixed::amplify_toward_zero`]), so that
//! every decay ends at exact zero and an idle effect is known exactly.
//!
//! # Mono
//!
//! Effects are mono, as everything the profile plays is (DEC-6410 item 2,
//! DEC-7773 item 1).
//!
//! # Work
//!
//! [`Effect::render`] processes at most [`PULLED_BLOCK_SAMPLES`] at a
//! time, the pulled block of RULE-62, whose time (2,667 µs at 48,000 Hz)
//! is the budget the designs' ceilings are set against (effects.md
//! section 9). An effect whose inputs are silent and whose kernel is idle
//! costs its input stage and a check, and its kernel nothing.

#[cfg(feature = "bandvocoder")]
pub mod bandvocoder;
pub mod common;
mod effect;
pub mod family;
#[cfg(feature = "hallreverb")]
pub mod hallreverb;
#[cfg(any(feature = "interface", feature = "effects"))]
pub mod interface;
pub mod passthrough;
#[cfg(feature = "tapeecho")]
pub mod tapeecho;

pub use common::Common;
pub use effect::Effect;
pub use family::{AnyEffect, Family};

use crate::analog::fixed;
use crate::midi::{ChannelMessage, Meter, Outcome};

/// The audio channels of a view, each one voice of its mixer: an effect
/// may hear those numbered below its own.
///
/// Source: the audio profile's four channels (effects.md section 1,
/// `neoteletext_audio::CHANNELS`, asserted equal in that crate's
/// `codec.rs`); REQ-7743 item 4, the format.
pub const CHANNELS: usize = 4;

/// Every channel's bit of a channel mask: bit `n` is channel `n`, in the
/// take mask (controller 24) and in the channels an effect reads.
pub const CHANNEL_MASK: u8 = (1 << CHANNELS) - 1;
// A mask holds a bit for each channel.
const _: () = assert!(CHANNELS <= u8::BITS as usize);

/// The most samples an effect processes at once: the pulled block of
/// RULE-62, `LOCAL_BLOCK_SAMPLES` of `neoteletext-audio-mix`, which is also
/// how many tap samples of each channel the mixer keeps (`TAP_SAMPLES`).
/// A longer render is cut into blocks of this.
///
/// Source: RULE-62 and REQ-6535 (128 samples, 2.67 ms). This crate links
/// no other, so the equality with the mixer's constants is asserted where
/// both are linked: the browser's instrument link.
pub const PULLED_BLOCK_SAMPLES: usize = 128;

/// Bits of fraction an effect's signal carries below a 16-bit sample.
///
/// Source: effects.md section 8 ("a tap sample is widened to `i32` with
/// 8 fraction bits"): room for the products of quiet tails, inside the
/// analogue blocks' level.
pub const FRACTION_BITS: u32 = 8;

/// Bits of a 16-bit sample's magnitude.
const SAMPLE_MAGNITUDE_BITS: u32 = i16::BITS - 1;

/// An effect signal's full scale: a 16-bit sample's, widened.
pub const FULL_SCALE: i32 = 1 << (SAMPLE_MAGNITUDE_BITS + FRACTION_BITS);
// Inside an oscillator's level, so the analogue blocks' headroom holds.
const _: () = assert!(FULL_SCALE < crate::analog::LEVEL);

/// The signal of a 16-bit sample.
#[inline]
#[must_use]
pub const fn signal_of(sample: i16) -> i32 {
    (sample as i32) << FRACTION_BITS
}

/// The 16-bit sample of a signal, rounded to the nearest, a half up, and
/// held to a sample's range. The channel's gain and the mixer's limiter
/// come after it (effects.md section 2 item 1).
#[inline]
#[must_use]
pub const fn sample_of(signal: i32) -> i16 {
    /// Half a sample's unit, for rounding.
    const HALF: i32 = 1 << (FRACTION_BITS - 1);
    let rounded = signal.saturating_add(HALF) >> FRACTION_BITS;
    if rounded > i16::MAX as i32 {
        i16::MAX
    } else if rounded < i16::MIN as i32 {
        i16::MIN
    } else {
        rounded as i16
    }
}

/// Bytes in a mebibyte.
const MEBIBYTE: usize = 1 << 20;

/// oldvga's memory in mebibytes: the low-end reference machine of
/// REQ-7743, an Intel Core i3-4130 of 2013.
///
/// Source: measured on oldvga (DEC-7769 item 10: "oldvga's 3,290 MiB").
const REFERENCE_MEMORY_MEBIBYTES: usize = 3_290;

/// The share of the reference machine's memory the effects of the whole
/// instrument process may hold, in per cent.
///
/// Source: own choice (DEC-7769 item 10, effects.md section 10): one per
/// cent leaves the machine's memory to everything else, and is still more
/// than a view's heaviest effects need (an echo of the longest tape,
/// 1,674,340 bytes, its spring, 20,192, and a reverb, 265,080, are
/// under 2 MiB) by a factor of sixteen.
const EFFECT_MEMORY_PERCENT: usize = 1;

/// Per cent in a whole.
const PERCENT: usize = 100;

/// The most bytes of memory the effects of one instrument process may
/// hold together, their storage counted as [`Storage::bytes`] at their
/// start: a start that would pass it is refused, and its sources play dry
/// (effects.md section 10).
///
/// REQ-7743 item 2, memory: one per cent of oldvga's 3,290
/// MiB, 32.9 MiB, rounded down to a power of two, 32 MiB. It is the one
/// bound on effect memory: no count of effects and no per-family cap
/// (DEC-7022's `MOST_EFFECTS`, `MOST_EFFECT_VIEWS`, `MOST_ECHO_SAMPLES`
/// and `MOST_REVERB_BYTES` were removed for want of a reason).
pub const MOST_EFFECT_BYTES: usize = 32 * MEBIBYTE;
// The derivation: the largest power of two within the share.
const _: () = {
    let share = REFERENCE_MEMORY_MEBIBYTES * MEBIBYTE * EFFECT_MEMORY_PERCENT / PERCENT;
    assert!(MOST_EFFECT_BYTES.is_power_of_two());
    assert!(MOST_EFFECT_BYTES <= share && MOST_EFFECT_BYTES * 2 > share);
};

/// The memory a kernel needs, fixed at its start by its family and setup
/// (effects.md section 10): cells of 16 bits and words of 32 bits, which
/// its caller allocates and hands to it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Storage {
    /// Cells of `i16`.
    pub cells: usize,
    /// Words of `i32`.
    pub words: usize,
}

impl Storage {
    /// No memory: a kernel whose state is all inline.
    pub const NONE: Self = Self { cells: 0, words: 0 };

    /// The bytes the storage takes, or `None` past a `usize`.
    #[must_use]
    pub const fn bytes(self) -> Option<usize> {
        let Some(cells) = self.cells.checked_mul(size_of::<i16>()) else { return None };
        let Some(words) = self.words.checked_mul(size_of::<i32>()) else { return None };
        cells.checked_add(words)
    }
}

/// The inputs of one block: each channel's tap samples, oldest first, each
/// already scaled by the channel's input level (controllers 20 to 23) into
/// the effect's signal ([`FULL_SCALE`]). A channel the effect does not
/// hear is silence.
#[derive(Clone, Copy, Debug)]
pub struct Inputs<'a> {
    channels: &'a [[i32; PULLED_BLOCK_SAMPLES]; CHANNELS],
    length: usize,
}

impl<'a> Inputs<'a> {
    /// The first `length` samples of each of `channels`, at most
    /// [`PULLED_BLOCK_SAMPLES`].
    #[must_use]
    pub const fn new(channels: &'a [[i32; PULLED_BLOCK_SAMPLES]; CHANNELS], length: usize) -> Self {
        let length = if length < PULLED_BLOCK_SAMPLES { length } else { PULLED_BLOCK_SAMPLES };
        Self { channels, length }
    }

    /// Samples in each channel's input.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.length
    }

    /// Whether the block has no sample.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.length == 0
    }

    /// Channel `channel`'s input; empty past the channels.
    #[must_use]
    pub fn channel(&self, channel: usize) -> &'a [i32] {
        self.channels.get(channel).and_then(|samples| samples.get(..self.length)).unwrap_or(&[])
    }

    /// Every channel's input at `sample`, summed: what an effect with one
    /// input (the echo, the reverb) hears. Each input is within
    /// [`FULL_SCALE`], so the sum of the four is within
    /// [`crate::analog::LIMIT`].
    #[must_use]
    pub fn sum(&self, sample: usize) -> i32 {
        (0..CHANNELS)
            .fold(0_i32, |sum, channel| sum.saturating_add(self.channel(channel).get(sample).copied().unwrap_or(0)))
    }
}

/// The idle test's counter (effects.md section 8 item 2; each device
/// design's "Bound and silence"): the samples since a kernel last heard a
/// sound or wrote one into its memory. Once they pass the longest time a
/// sound stays in that memory, every cell is zero, and the kernel does
/// nothing until it hears something again.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Idle {
    /// Samples since the last sound, held at its largest.
    quiet: u32,
    /// The longest a sound stays in the kernel's memory, in samples.
    longest: u32,
}

impl Idle {
    /// A counter for a memory that holds a sound at most `longest`
    /// samples, starting idle: a new kernel's memory is empty.
    #[must_use]
    pub const fn new(longest: u32) -> Self {
        Self { quiet: u32::MAX, longest }
    }

    /// Counts `samples` more, in which the kernel heard or wrote a sound
    /// when `sounded`: the count starts again from the block's end, which
    /// counts no sample too few.
    pub fn count(&mut self, samples: usize, sounded: bool) {
        self.quiet = if sounded { 0 } else { self.quiet.saturating_add(u32::try_from(samples).unwrap_or(u32::MAX)) };
    }

    /// Whether the memory is wholly zero: no sound for longer than it
    /// holds one.
    #[must_use]
    pub const fn is_idle(&self) -> bool {
        self.quiet > self.longest
    }

    /// The memory was emptied (controller 120): idle at once.
    pub fn emptied(&mut self) {
        self.quiet = u32::MAX;
    }

    /// The longest a sound stays in the memory, in samples.
    #[must_use]
    pub const fn longest(&self) -> u32 {
        self.longest
    }
}

/// An effect family's processing, behind the common controllers that
/// [`Effect`] keeps (effects.md section 3): a kernel sees its inputs
/// already at their levels and gives its processed output, the wet sound;
/// the dry path, the mix, the return level and the fade are the path's.
///
/// A kernel owns no memory: it is generic over the storage its caller
/// hands it, cells of 16 bits and words of 32 bits, whose sizes
/// [`Kernel::storage`] gives from the family's setup, and
/// [`Kernel::new`] refuses storage of any other size. Every function is
/// total: no value of any argument panics, and every controller value
/// means something or is passed over.
pub trait Kernel: Sized {
    /// The kernel's cells.
    type Cells: AsMut<[i16]>;
    /// The kernel's words.
    type Words: AsMut<[i32]>;
    /// What fixes the kernel's memory, read from the control changes of
    /// the setup block before the kernel is made: the echo's tape length
    /// (DEC-7770, controller 119), or nothing.
    type Setup: Copy + Default;

    /// Takes one control change of the setup block into `setup`; a
    /// controller that sizes no memory changes nothing. The whole setup is
    /// given to [`Kernel::control`] as well, once the kernel is made.
    fn setup(setup: &mut Self::Setup, controller: u8, value: u8);

    /// The storage the kernel needs for `setup`.
    fn storage(setup: &Self::Setup) -> Storage;

    /// The kernel for `setup` over `cells` and `words`, every one of
    /// which it clears; `None` when either is not the size
    /// [`Kernel::storage`] gives.
    fn new(setup: &Self::Setup, cells: Self::Cells, words: Self::Words) -> Option<Self>;

    /// Takes a control change of a controller the path does not keep
    /// (every one but 7, 20 to 25 and 120 to 127): the family's own,
    /// from 102 (effects.md section 3), and the vocoder's sustain pedal.
    /// A value is 0 to 127.
    fn control(&mut self, controller: u8, value: u8) -> Outcome;

    /// Takes a note off, note on or pitch bend: the vocoder's own carrier
    /// (DEC-7772). The provided answer passes it over.
    fn note(&mut self, message: ChannelMessage) -> Outcome {
        let _ = message;
        Outcome::PassedOver
    }

    /// Processes one block: `out` (as long as `inputs`, at most
    /// [`PULLED_BLOCK_SAMPLES`]) is given the wet sound, each sample within
    /// [`crate::analog::LIMIT`].
    fn process(&mut self, inputs: &Inputs<'_>, out: &mut [i32]);

    /// The channels the kernel reads, as a channel mask: the vocoder's
    /// modulator and carrier; the provided answer, every one. The path
    /// asks the mixer for the taps of those of them that have an input
    /// level, and gives silence for the others.
    fn reads(&self) -> u8 {
        CHANNEL_MASK
    }

    /// Whether the kernel would make silence from silence: its memory is
    /// wholly zero and no note of its own sounds. While it is, and its
    /// inputs are silent, the path does not call [`Kernel::process`].
    fn is_idle(&self) -> bool;

    /// The most samples after which silent inputs give exact silence from
    /// the kernel's present settings; `None` where the settings sustain a
    /// sound by themselves (a frozen reverb, an echo fed back at 100 % or
    /// more, a held note), which is the author's choice (effects.md
    /// section 10).
    fn tail(&self) -> Option<u32>;

    /// Empties the kernel's memory (controller 120): the path calls it
    /// behind a fade of its output, so that it does not click.
    fn clear(&mut self);

    /// Reset all controllers (controller 121): an effect's settings are
    /// not reset (MIDI-9, RP-015); the vocoder's sustain pedal and pitch
    /// bend are. The provided answer does nothing.
    fn reset_controllers(&mut self) {}

    /// All notes off (controller 123, and 124 to 127 as it, MIDI-71): the
    /// vocoder's carrier releases its notes. The provided answer does
    /// nothing.
    fn notes_off(&mut self) {}

    /// The kernel's meter (RULE-31): the vocoder's carrier's voices. The
    /// provided answer is idle.
    fn meter(&self) -> Meter {
        Meter::IDLE
    }
}

/// Whether channel mask `mask` names channel `channel`.
#[must_use]
pub fn in_mask(mask: u8, channel: usize) -> bool {
    u32::try_from(channel).ok().and_then(|channel| mask.checked_shr(channel)).is_some_and(|bits| bits & 1 == 1)
}

/// `value` at `gain`, Q28, rounded toward zero and held to
/// [`crate::analog::LIMIT`]: the one product of the path.
#[inline]
#[must_use]
pub const fn scale(value: i32, gain: i32) -> i32 {
    fixed::amplify_toward_zero(value, gain)
}
