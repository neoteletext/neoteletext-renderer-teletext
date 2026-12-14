//! The one trait every family is played through.

use super::{MOST_BANKS, Message};

/// What an instrument did with one message, which its player may count
/// (MIDI-123).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    /// Acted on, or taken whole by the common layer.
    Applied,
    /// Passed over and counted: a message the family document does not
    /// list, on a channel that addresses no part, or whose bytes break the
    /// family's rules (MIDI-10, MIDI-34, MIDI-67). Nothing changed.
    PassedOver,
    /// A patch, in a bank or sent inline, broke the family's rules: the
    /// family's default patch was set in its place, and the player counts
    /// it among patches refused (MIDI-63).
    PatchRefused,
}

/// Where an amplitude envelope stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum MeterStage {
    /// No voice sounds.
    #[default]
    Idle,
    /// Rising from the key.
    Attack,
    /// Falling to the level it holds.
    Decay,
    /// Holding while the key is down.
    Sustain,
    /// Dying away after the key.
    Release,
}

/// The largest level a [`Meter`] gives: the envelope at its full scale
/// (the envelope scaled linearly to 0 to 255).
pub const METER_FULL: u8 = u8::MAX;

/// An envelope's value of 0 to `full` scaled linearly to 0 to
/// [`METER_FULL`]; a value outside is held to the nearer end.
#[must_use]
pub fn meter_level(value: i32, full: i32) -> u8 {
    let scaled = i64::from(value.clamp(0, full.max(0)))
        .saturating_mul(i64::from(METER_FULL))
        .checked_div(i64::from(full))
        .unwrap_or(0);
    u8::try_from(scaled).unwrap_or(METER_FULL)
}

/// The envelope position of a part and the instrument's voice count, as a
/// meter shows them.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Meter {
    /// The stage of the amplitude envelope of the part's most recently
    /// started voice that is not idle; [`MeterStage::Idle`] where none is.
    pub stage: MeterStage,
    /// That envelope's present value, scaled linearly to 0 to
    /// [`METER_FULL`] of its full scale; 0 where the stage is idle.
    pub level: u8,
    /// How many of the instrument's voices are not idle, on every part.
    pub voices: u8,
}

impl Meter {
    /// No voice sounds.
    pub const IDLE: Self = Self { stage: MeterStage::Idle, level: 0, voices: 0 };

    /// The position of a voice whose envelope stands at `position` and
    /// whose key is down or not. An instrument moves its envelopes at its
    /// next sample, so between a key and that sample the envelope has not
    /// heard of it: a voice given a key whose envelope is still at rest is
    /// at the foot of its attack, and one let go whose envelope has not
    /// yet turned is at the head of its release.
    #[must_use]
    pub fn keyed(position: (MeterStage, u8), key_down: bool) -> (MeterStage, u8) {
        match position {
            (MeterStage::Idle, _) if key_down => (MeterStage::Attack, 0),
            (MeterStage::Attack | MeterStage::Decay | MeterStage::Sustain, level) if !key_down => {
                (MeterStage::Release, level)
            }
            position => position,
        }
    }

    /// The meter of an instrument `voices` of whose voices are not idle,
    /// the envelope asked for standing at `position`, or at none.
    #[must_use]
    pub fn of(position: Option<(MeterStage, u8)>, voices: usize) -> Self {
        let voices = u8::try_from(voices).unwrap_or(u8::MAX);
        match position {
            Some((stage, level)) if stage != MeterStage::Idle => Self { stage, level, voices },
            _ => Self { stage: MeterStage::Idle, level: 0, voices },
        }
    }
}

/// The bank images an instrument's program changes choose from, index 0
/// first (MIDI-57). Each is complete (MIDI-52) and at most
/// [`super::MOST_BANK_BYTES`] bytes (MIDI-55); its form is the family
/// document's (MIDI-56). A family reads its patches from here on every
/// program change, so its work is bounded by the image's bytes (MIDI-66),
/// and keeps no reference to them between calls.
#[derive(Clone, Copy, Debug, Default)]
pub struct Banks<'a> {
    images: [&'a [u8]; MOST_BANKS],
    count: usize,
}

impl<'a> Banks<'a> {
    /// No bank: the synth6581 family's, or a sound whose banks have not
    /// arrived.
    #[must_use]
    pub const fn none() -> Self {
        Self { images: [&[]; MOST_BANKS], count: 0 }
    }

    /// The banks `images` hold, the first [`MOST_BANKS`] of them.
    #[must_use]
    pub fn new(images: &[&'a [u8]]) -> Self {
        let mut banks = Self::none();
        for image in images.iter().take(MOST_BANKS) {
            banks.push(image);
        }
        banks
    }

    /// Adds the next bank index; past [`MOST_BANKS`] it does nothing.
    pub fn push(&mut self, image: &'a [u8]) {
        if let Some(place) = self.images.get_mut(self.count) {
            *place = image;
            self.count = self.count.saturating_add(1);
        }
    }

    /// The image of bank index `index`, or `None` past the banks.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<&'a [u8]> {
        if index < self.count { self.images.get(index).copied() } else { None }
    }

    /// The patch at `program` of bank index `bank` whose image is fixed
    /// patches of `size` bytes back to back (MIDI-56 form 2: patch k at
    /// byte `k × size`), or `None` where the image holds no whole patch
    /// there.
    #[must_use]
    pub fn fixed_patch(&self, bank: usize, program: usize, size: usize) -> Option<&'a [u8]> {
        let start = program.checked_mul(size)?;
        self.get(bank)?.get(start..start.checked_add(size)?)
    }

    /// How many banks the sound names.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.count
    }

    /// Whether the sound names none.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.count == 0
    }
}

/// A synthesizer as its player plays it: one family's instrument, made
/// new, given each message at its sample (MIDI-5) and rendered between.
///
/// The player drives it so: it calls [`Instrument::start`] once, before
/// any message; then, for each message in time order, renders the samples
/// up to the message's sample and calls [`Instrument::midi`]; then renders
/// whatever remains. Where its input was lost (a MIDI cable pulled, a
/// stream cut short) it calls [`Instrument::lost`]. Each call to
/// [`Instrument::render`] may be of any length, including 0, and the same
/// messages give the same samples however the calls are cut.
///
/// A family builds its implementation on [`super::common::Common`], which
/// settles the behaviours common to every family (MIDI-84 to MIDI-92), and
/// takes what remains as its family document says (MIDI-10).
pub trait Instrument {
    /// Readies every part at the start: program 0 of bank index 0,
    /// or where that program is missing or faulty the family's default
    /// patch (MIDI-61). Answers [`Outcome::PatchRefused`] when a faulty
    /// patch was replaced.
    fn start(&mut self, banks: &Banks<'_>) -> Outcome;

    /// Takes one message, with the banks for a program change. Never panics, whatever the message holds; a message the
    /// family does not take changes nothing (MIDI-34).
    fn midi(&mut self, message: &Message<'_>, banks: &Banks<'_>) -> Outcome;

    /// Input was lost (MIDI-102). A family that plays notes releases every note, lifts the
    /// sustain pedal on every part and clears every channel's parameter
    /// selection ([`super::common::Common::lost`]); the synth6581 family
    /// does nothing (S6581-48).
    fn lost(&mut self);

    /// Renders the next `out.len()` samples, 48,000 a second, mono.
    fn render(&mut self, out: &mut [i16]);

    /// The envelope position of part `part`, its MIDI channel less one, 0
    /// to 15, and the count of the instrument's voices that are not idle
    /// of the part's most recently started voice that is not
    /// idle, the stage and the present value of its amplitude envelope.
    /// An instrument that is one part, whatever the channel (synth106,
    /// synth60, synthd, the synth53 family and synth80), answers the same
    /// for every part; synth8 answers its upper patch's voices for part 0
    /// and its lower patch's for part 1; the synth6581 family takes the
    /// voice, 0 to 2, as the part. A part the instrument does not have is
    /// idle. It reads and changes nothing, and the provided answer is idle
    /// with no voice.
    fn meter(&self, part: u8) -> Meter {
        let _ = part;
        Meter::IDLE
    }

    /// The most voices the instrument sounds at once, its full polyphony,
    /// which [`Instrument::set_most_voices`] may lower: synth7 16, synth8
    /// and synth80 8, synth106 and synth60 6, the synth53 family 5. The
    /// provided answer, 1, is for a family that plays one note at a time
    /// (synthd, synth303) or whose voices are not a host's to limit:
    /// synth6581's three are the chip's, each addressed by its registers,
    /// and synth808's are its drums' circuits, one for each sound.
    fn polyphony(&self) -> u8 {
        1
    }

    /// Limits the voices sounding at once to `most`, held to 1 to
    /// [`Instrument::polyphony`]: a host's control for DEC-7888's step
    /// (a), "the most voices of its costliest polyphonic sound is halved,
    /// and the instrument steals voices as the hardware does", never a
    /// setting of the patch. New notes past it take voices by the
    /// family's own stealing rule; lowering it while notes sound releases
    /// the notes past it, chosen as that rule would choose them, and they
    /// die away by their own release. At the full polyphony nothing is
    /// changed. The provided one does nothing.
    fn set_most_voices(&mut self, most: u8) {
        let _ = most;
    }
}
