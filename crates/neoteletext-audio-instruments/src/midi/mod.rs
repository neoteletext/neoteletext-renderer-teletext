//! MIDI 1.0, the one layer every synthesizer is played and programmed
//! through (`neoteletext-common/docs/audio/midi-architecture.md`, cited
//! here as "MIDI-n"; DEC-6453, DEC-6462, DEC-6464, DEC-6465).
//!
//! The devices' own MIDI layer is the devices' core's
//! (`neoteletext_audio_devices::midi`), re-exported here whole: messages,
//! the common behaviours ([`common::Common`]), [`Instrument`], [`Banks`],
//! [`Meter`], the settings' descriptions ([`PatchField`]) and the messages
//! that set one setting ([`SettingMessages`]). What is NeoTeletext's own is
//! here beside it:
//!
//! - [`block`]: a block's event list, read ([`block::Events`],
//!   [`block::check`]) and written ([`block::BlockWriter`]): a Standard
//!   MIDI File track-event list of 200 ticks of 0.1 ms (MIDI-23 to
//!   MIDI-38), and [`play_block`], which plays one into an instrument.
//! - [`restate`]: each part's state as the sender keeps it, and its
//!   restatement (MIDI-93 to MIDI-99), for the server.
//! - [`state`]: the audio profile's codec codes ([`family`]), the classes
//!   a page's rules read ([`class`]), the rules' channel messages
//!   ([`rule_message`]) and the performance they read ([`Performance`]).
//!
//! Everything here is `no_std`, integer-only and allocation-free, and reads
//! untrusted bytes: every bound is a named constant below.

pub mod block;
pub mod restate;
pub mod state;

pub use neoteletext_audio_devices::midi::*;
pub use state::{Performance, class, family, rule_message};

/// Ticks in a block: a block is 20 ms and a tick 0.1 ms (MIDI-25,
/// decision A3).
pub const TICKS_PER_BLOCK: u16 = 200;
/// The latest time an event may have within its block, in ticks
/// (MIDI-25).
pub const LAST_TICK: u8 = 199;
/// The most events a block holds (MIDI-31). A family may set fewer.
pub const MOST_EVENTS: usize = 256;
/// The most cues a block holds (page-rules.md RULE-109; REQ-6614 item 2):
/// a limit of the audio block and not of the rule table. A fifth is passed
/// over and counted.
pub const MAX_CUES_PER_BLOCK: usize = 4;
/// The most bytes of a block (MIDI-30). Its derivation from the record's
/// bounds is asserted in `neoteletext-audio`'s `codec.rs`, where the
/// record's figures live.
pub const MOST_BLOCK_BYTES: usize = 1_005;
/// The most bytes a variable-length quantity of a block takes (MIDI-24).
pub const MOST_QUANTITY_BYTES: usize = 2;
/// Microseconds in a tick (MIDI-17).
pub const MICROSECONDS_PER_TICK: u64 = 100;
/// Samples a tick, as a fraction: 4.8 samples at 48,000 Hz (MIDI-5).
const SAMPLES_PER_TICK_NUMERATOR: usize = 24;
/// See [`SAMPLES_PER_TICK_NUMERATOR`].
const SAMPLES_PER_TICK_DENOMINATOR: usize = 5;
// A block's 200 ticks are its 960 samples.
const _: () = assert!(
    TICKS_PER_BLOCK as usize * SAMPLES_PER_TICK_NUMERATOR / SAMPLES_PER_TICK_DENOMINATOR == crate::BLOCK_SAMPLES
);
const _: () = assert!(LAST_TICK as u16 + 1 == TICKS_PER_BLOCK);
// A block's system exclusive event holds what the devices' core reads as
// one message (MIDI-27, MIDI-28).
const _: () = assert!(MOST_SYSTEM_EXCLUSIVE_BYTES == 256);

/// The absolute tick of a time in microseconds from a sound's start: the
/// nearest tick, a half rounded up, `floor((time + 50) ÷ 100)` (MIDI-17).
/// Each event's tick is computed from its own time, so no rounding passes
/// from one event to the next.
#[must_use]
pub const fn tick_of_microseconds(microseconds: u64) -> u64 {
    microseconds.saturating_add(MICROSECONDS_PER_TICK / 2) / MICROSECONDS_PER_TICK
}

/// The sample of its block, 0 to 955, before which an event at `time`
/// takes effect: `floor(time × 24 ÷ 5)` (MIDI-5).
#[must_use]
pub const fn sample_of_tick(time: u8) -> usize {
    (time as usize).saturating_mul(SAMPLES_PER_TICK_NUMERATOR) / SAMPLES_PER_TICK_DENOMINATOR
}

/// Meta event types (Standard MIDI Files 1.0, "Meta-Events").
pub mod meta {
    /// Cue Point, `FF 07 len text`: with one byte of data, the cue's
    /// number, the one meta event a block carries (page-rules.md RULE-109).
    pub const CUE_POINT: u8 = 0x07;
}

/// The bytes of data a cue's Cue Point meta event has: its number
/// (RULE-109: the four bytes `FF 07 01 nn`).
pub const CUE_DATA_BYTES: usize = 1;
/// The bytes of a cue after its delta time, `FF 07 01 nn`: the status,
/// the type and the length, a byte each, and the data.
pub const CUE_EVENT_BYTES: usize = [status::META, meta::CUE_POINT, CUE_DATA_BYTES as u8].len() + CUE_DATA_BYTES;

/// A cue of a block (page-rules.md RULE-109; REQ-6614): a numbered point
/// of the sound, carried as the Standard MIDI Files Cue Point meta event
/// with one byte of data (Standard MIDI Files 1.0, "Meta-Events":
/// `FF 07 len text`). It is no message of the synthesizer's: the reader
/// gives it to its caller, who reports it when the sound is heard there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cue {
    /// The tick within the block, 0 to [`LAST_TICK`].
    pub time: u8,
    /// The cue's number, 0 to [`DATA_MAX`]: RULE-109's `MAX_CUE`, the
    /// largest value of the one data byte that carries it.
    pub number: u8,
}

/// One event of a block: a time and one message (MIDI-5).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MidiEvent<'a> {
    /// The tick within the block, 0 to [`LAST_TICK`].
    pub time: u8,
    /// The message.
    pub message: Message<'a>,
}

/// The number of an envelope's stage in a rule's value (RULE-28 class 5,
/// RULE-31): 0 idle, 1 attack, 2 decay, 3 sustain, 4 release.
pub trait StageCode {
    /// The stage's number.
    fn code(self) -> u8;
}

impl StageCode for MeterStage {
    fn code(self) -> u8 {
        match self {
            Self::Idle => 0,
            Self::Attack => 1,
            Self::Decay => 2,
            Self::Sustain => 3,
            Self::Release => 4,
        }
    }
}

/// A cue the reader passed while a block was played (page-rules.md
/// RULE-109; REQ-6614 item 3).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PlayedCue {
    /// The cue's number, 0 to [`DATA_MAX`].
    pub number: u8,
    /// The sample of the block, 0 to 955, at which the cue stands: where
    /// an event of its tick takes effect ([`sample_of_tick`]).
    pub sample: u16,
}

/// The cues of one block, in the order they stand: at most
/// [`MAX_CUES_PER_BLOCK`], held in place.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PlayedCues {
    cues: [PlayedCue; MAX_CUES_PER_BLOCK],
    count: usize,
}

impl PlayedCues {
    /// The cues, in the order they stand in the block.
    #[must_use]
    pub fn as_slice(&self) -> &[PlayedCue] {
        self.cues.get(..self.count).unwrap_or(&[])
    }

    /// Adds a cue; past [`MAX_CUES_PER_BLOCK`], which the reader never
    /// gives, it does nothing.
    fn push(&mut self, cue: PlayedCue) {
        if let Some(place) = self.cues.get_mut(self.count) {
            *place = cue;
            self.count = self.count.saturating_add(1);
        }
    }
}

/// What playing one block found, for the receiver's counters (MIDI-123).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Played {
    /// The cues the block holds, each with its sample (RULE-109): the
    /// caller, which renders ahead of what is heard, marks each at its
    /// place in the stream. A cue changes nothing in the instrument.
    pub cues: PlayedCues,
    /// Events given to the instrument.
    pub events: u32,
    /// Events passed over: by the reader (MIDI-29, MIDI-31, MIDI-34) or by
    /// the instrument ([`Outcome::PassedOver`]).
    pub passed_over: u32,
    /// Patches the instrument replaced by its default (MIDI-63).
    pub patches_refused: u32,
    /// The block had a framing error, and the rest of it was passed over
    /// (MIDI-33).
    pub malformed: bool,
}

impl Played {
    /// Counts what the instrument did with one message given to it.
    pub const fn count(&mut self, outcome: Outcome) {
        self.events = self.events.saturating_add(1);
        match outcome {
            Outcome::Applied => {}
            Outcome::PassedOver => self.passed_over = self.passed_over.saturating_add(1),
            Outcome::PatchRefused => self.patches_refused = self.patches_refused.saturating_add(1),
        }
    }
}

/// Plays one block's event list into `instrument` and renders `out`, the
/// block's samples: each event's message given at its sample (MIDI-5), in
/// the order the events stand (MIDI-35); after a framing error, what was
/// applied stays and the rest of the samples are rendered from it
/// (MIDI-33). Its work is bounded by the block's bytes and `out`'s length.
pub fn play_block<I: Instrument + ?Sized>(
    instrument: &mut I,
    block: &[u8],
    banks: &Banks<'_>,
    out: &mut [i16],
) -> Played {
    let mut played = Played::default();
    let mut rest = out;
    let mut rendered: usize = 0;
    for read in block::Events::new(block) {
        match read {
            block::Read::Event(event) => {
                let at = sample_of_tick(event.time);
                let (now, later) = rest.split_at_mut(at.saturating_sub(rendered).min(rest.len()));
                instrument.render(now);
                rendered = rendered.saturating_add(now.len());
                rest = later;
                played.count(instrument.midi(&event.message, banks));
            }
            block::Read::Cue(cue) => {
                let sample = u16::try_from(sample_of_tick(cue.time)).unwrap_or(u16::MAX);
                played.cues.push(PlayedCue { number: cue.number, sample });
            }
            block::Read::PassedOver => played.passed_over = played.passed_over.saturating_add(1),
            block::Read::Malformed => played.malformed = true,
        }
    }
    instrument.render(rest);
    played
}
