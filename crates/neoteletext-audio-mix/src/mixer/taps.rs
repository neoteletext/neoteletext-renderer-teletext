//! The taps (DEC-7022 item 1): what each voice gave the mix over the last
//! pulled block, kept so that a pulled voice can make its samples from the
//! other voices. It is how an effect (an echo, a reverb, a vocoder) hears
//! its inputs: the voices meet only in the mixer, so only the mixer can
//! hand one voice's samples to another.
//!
//! The mixer keeps, for each voice, a ring of the voice's sample after its
//! gain and ducking and before the take ([`Pull::take_mask`]), the master
//! volume and the mute, held to 16 bits, for the last [`TAP_SAMPLES`]
//! output samples. [`Pull::pull`] is given the rings as a [`Taps`] beside
//! the block to fill. The rings hold what was mixed before the output
//! sample the block is pulled for, so a pulled voice hears its inputs one
//! pulled block late: at most [`LOCAL_BLOCK_SAMPLES`] samples.
//!
//! A pulled voice may read only the voices numbered below its own, and the
//! [`Taps`] it is given yields silence for its own and every higher one, so
//! that no loop of effects can form (DEC-7022 item 1: "an effect hears only
//! audio channels numbered below its own"). The rule is held here and not
//! left to each source, so a source cannot read a voice it may not.
//!
//! The taps are at the mixer's output rate. A port that runs effects
//! renders its mixers at [`PULLED_RATE_HZ`](super::PULLED_RATE_HZ), where a
//! tap sample and a pulled sample last the same time (DEC-7022 item 5).
//!
//! [`Pull::pull`]: super::Pull::pull
//! [`Pull::take_mask`]: super::Pull::take_mask

use super::{LOCAL_BLOCK_SAMPLES, VOICES};

/// The output samples of each voice the taps hold: one whole pulled block,
/// the most a pulled voice is asked for at once, so that the voice finds an
/// input sample for every sample it fills (DEC-7022 item 1: "for the last
/// 128 frames").
pub const TAP_SAMPLES: usize = LOCAL_BLOCK_SAMPLES;
/// Every voice's bit of a take mask: bit `n` is voice `n`.
pub const TAKE_MASK_ALL: u8 = (1 << VOICES) - 1;
// A take mask holds a bit for each voice.
const _: () = assert!(VOICES <= u8::BITS as usize);

/// Each voice's ring of tap samples, all written at the same place.
pub(super) type Rings = [[i16; TAP_SAMPLES]; VOICES];

/// Rings that hold silence, for [`Taps::silent`].
static SILENT_RINGS: Rings = [[0; TAP_SAMPLES]; VOICES];

/// The bits of a take mask a pulled voice on voice `reader` may set, and
/// the voices it may read: those numbered below its own.
pub(super) fn below(reader: usize) -> u8 {
    let bits = u32::try_from(reader.min(VOICES)).unwrap_or(0);
    1_u8.checked_shl(bits).map_or(TAKE_MASK_ALL, |bit| bit.saturating_sub(1)) & TAKE_MASK_ALL
}

/// Whether take mask `mask` names voice `voice`.
pub(super) fn takes(mask: u8, voice: usize) -> bool {
    u32::try_from(voice).ok().and_then(|voice| mask.checked_shr(voice)).is_some_and(|bits| bits & 1 == 1)
}

/// The mixer's rings and where the next sample of each is written.
#[derive(Clone, Copy, Debug)]
pub(super) struct TapRings {
    rings: Rings,
    /// The place in each ring the next output sample is written to.
    next: usize,
}

impl TapRings {
    /// Rings holding silence.
    pub(super) const fn new() -> Self {
        Self { rings: [[0; TAP_SAMPLES]; VOICES], next: 0 }
    }

    /// Keeps one output sample of every voice, each held to 16 bits.
    pub(super) fn write(&mut self, values: &[i32; VOICES]) {
        for (ring, &value) in self.rings.iter_mut().zip(values) {
            if let Some(place) = ring.get_mut(self.next) {
                *place = i16::try_from(value.clamp(i32::from(i16::MIN), i32::from(i16::MAX))).unwrap_or(0);
            }
        }
        self.next = self.next.saturating_add(1).checked_rem(TAP_SAMPLES).unwrap_or(0);
    }

    /// The taps as the pulled voice on voice `reader` may read them.
    pub(super) fn for_voice(&self, reader: usize) -> Taps<'_> {
        Taps { rings: &self.rings, next: self.next, reader }
    }
}

/// The other voices' last [`TAP_SAMPLES`] output samples, as one pulled
/// voice may read them (DEC-7022 item 1): the voices numbered below its
/// own, and silence for every other.
#[derive(Clone, Copy, Debug)]
pub struct Taps<'a> {
    rings: &'a Rings,
    /// The place in each ring of its oldest sample.
    next: usize,
    /// The voice that reads: it may read the voices below this one.
    reader: usize,
}

impl Taps<'static> {
    /// Taps that hold silence and let no voice be read: what a source is
    /// given where there is no mixer, as in a test of the source alone.
    #[must_use]
    pub fn silent() -> Self {
        Self { rings: &SILENT_RINGS, next: 0, reader: 0 }
    }
}

impl Taps<'_> {
    /// The voice these taps were made for: it may read the voices numbered
    /// below this one.
    #[must_use]
    pub fn reader(&self) -> usize {
        self.reader
    }

    /// Whether voice `voice` may be read: it is numbered below the reader's
    /// own (DEC-7022 item 1). Reading any other yields silence.
    #[must_use]
    pub fn may_read(&self, voice: usize) -> bool {
        voice < self.reader && voice < VOICES
    }

    /// Voice `voice`'s output sample of `age` samples ago: 0 is the newest,
    /// the sample mixed just before the block being pulled, and
    /// [`TAP_SAMPLES`]` - 1` the oldest. Silence for a voice that may not
    /// be read ([`Taps::may_read`]) and for an age the taps do not hold.
    #[must_use]
    pub fn sample(&self, voice: usize, age: usize) -> i16 {
        if !self.may_read(voice) || age >= TAP_SAMPLES {
            return 0;
        }
        // The newest sample is the one before `next`, around the ring.
        let back = age.saturating_add(1);
        let place = self.next.saturating_add(TAP_SAMPLES).saturating_sub(back).checked_rem(TAP_SAMPLES).unwrap_or(0);
        self.rings.get(voice).and_then(|ring| ring.get(place)).copied().unwrap_or(0)
    }

    /// Fills `into` with voice `voice`'s newest samples, the oldest first,
    /// so that its last sample is the newest: the input of a block of the
    /// same length. Where `into` is longer than [`TAP_SAMPLES`] its start
    /// is silence, and all of it is silence for a voice that may not be
    /// read ([`Taps::may_read`]).
    pub fn read(&self, voice: usize, into: &mut [i16]) {
        let length = into.len();
        for (offset, place) in into.iter_mut().enumerate() {
            let age = length.saturating_sub(offset).saturating_sub(1);
            *place = self.sample(voice, age);
        }
    }
}
