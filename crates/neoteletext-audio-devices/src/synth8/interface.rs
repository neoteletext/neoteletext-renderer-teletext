//! synth8's interface: its tables and checks without its synthesis, for
//! the instrument and for a program that writes its messages and patches,
//! which builds them with the feature `interface` alone.
//!
//! - [`accepts`]: which messages synth8 acts on, and on which channels
//!   (`neoteletext-common/docs/audio/synth8.md`, S8-1, S8-2).
//! - [`pack_patch`] and [`check_patch`]: the 42-value patch (S8-23) from
//!   its value type [`Patch`] and back.
//! - [`build_bank`] and [`check_bank`]: the bank image, 1 to 64 patches of
//!   42 bytes back to back (S8-29 (a); MIDI-56 form 2).
//! - [`vco_bend_cents`] and [`bend_entry`]: the VCO bend depth set by
//!   controller 41 and by registered parameter number 0 (S8-14, S8-31),
//!   the one reading the instrument uses.
//! - [`program_of_patch_number`] and [`patch_number_of_program`]: the
//!   instrument's patch numbers 11 to 88 against programs 0 to 63 (S8-28).

use crate::midi::common::{CENTS_PER_SEMITONE, DataEntry};
use crate::midi::{DATA_MAX, Message, controller, status};

pub use super::patch::{PATCH_BYTES, Param, Patch, PatchError, VCO2_RANGE_LOW_FREQUENCY, canonical, position};

/// The channel, counted from 0, of the upper half's panel controls and
/// program changes: MIDI channel 1 (S8-2 item 4).
pub const UPPER_CHANNEL: u8 = 0;
/// The channel of the lower half's: MIDI channel 2.
pub const LOWER_CHANNEL: u8 = 1;
/// The channels that address a half: channels 1 and 2 (S8-2 item 3).
pub const HALF_CHANNELS: u8 = 2;
/// The most patches a bank holds: the instrument's 64 memories, 11 to 88
/// (S8-28, S8-29 (a); owner's manual, printed page 3).
pub const MOST_PATCHES: usize = 64;

/// A synth8 sound's key mode, as a number names it (S8-18): eight voices
/// of the upper patch.
pub const KEY_MODE_WHOLE: u8 = 0;
/// Every key plays both patches, four voices each.
pub const KEY_MODE_DUAL: u8 = 1;
/// Keys below the split point play the lower patch, the others the upper,
/// four voices each.
pub const KEY_MODE_SPLIT: u8 = 2;
/// The most bytes of a bank image: 64 patches of 42 bytes (S8-29 (a)).
pub const MOST_BANK_BYTES: usize = MOST_PATCHES * PATCH_BYTES;
const _: () = assert!(MOST_BANK_BYTES <= crate::midi::MOST_BANK_BYTES);
const _: () = assert!(MOST_PATCHES <= crate::midi::MOST_BANK_PATCHES);
/// The bank index every program change chooses from: synth8 has no bank
/// select (S8-12, MIDI-64).
pub const BANK_INDEX: usize = 0;

/// The key modes, in the order of their codes (S8-18): whole, dual,
/// split.
pub const KEY_MODES: u8 = 3;
const _: () = assert!(KEY_MODE_SPLIT + 1 == KEY_MODES);

/// The KEY MODE buttons (owner's manual, printed page 11: "DUAL SPLIT
/// WHOLE"): a selector of three on the bands of S8-21 item 4, in the order
/// of S8-18's codes, whole 0 to 42, dual 43 to 85, split 86 to 127.
///
/// The chart has no controller for the key mode (S8-18); 111 is the first
/// controller after 107 and 108 (S8-16) that MIDI 1.0 leaves undefined
/// and the chart does not use (MIDI 1.0 4.2, Table III, PDF 102: 102 to
/// 119 "Undefined"). This project's own, as 107 and 108 are (section 13
/// item 7).
pub const KEY_MODE: u8 = 111;
/// The split point, a MIDI key of 0 to 127 (S8-18): in split, the keys
/// from it up play the upper patch. The next undefined controller after
/// [`KEY_MODE`], this project's own.
pub const SPLIT_POINT: u8 = 112;
/// The arpeggio's ON switch, off below 64 and on from it (S8-21 item 5),
/// DEC-7904 item 11. The instrument synth8 models has no button of that name: its
/// arpeggio is on while any MODE button is lit (owner's manual, printed
/// page 12), and this switch stands for that. The controllers 113 to 117
/// are the next five after [`SPLIT_POINT`] that MIDI 1.0 leaves undefined
/// and the chart does not use (MIDI 1.0 4.2, Table III, PDF 102), this
/// project's own.
pub const ARPEGGIO: u8 = 113;
/// The arpeggio's MODE buttons (owner's manual, printed page 12: "UP,
/// DOWN, U&D, RANDOM"): a selector of four on the bands of S8-21 item 4,
/// in the panel's order ([`ARPEGGIO_MODES`]).
pub const ARPEGGIO_MODE: u8 = 114;
/// The arpeggio's RANGE buttons, 1 to 4 octaves (printed page 12): a
/// selector of four.
pub const ARPEGGIO_RANGE: u8 = 115;
/// The arpeggio's RATE knob: a knob's travel (S8-21 item 1), 1 Hz to 20
/// Hz by the instrument's law.
pub const ARPEGGIO_RATE: u8 = 116;
/// What steps the arpeggio (printed page 13): a selector of four, the
/// internal clock (the RATE knob), or MIDI's timing clock at an eighth
/// note, an eighth note triplet or a sixteenth note a step, the three
/// positions of the instrument's switch for its DIN clock input
/// ([`ARPEGGIO_CLOCKS`]).
pub const ARPEGGIO_CLOCK: u8 = 117;
/// The arpeggio's modes, in the order of the panel's MODE buttons.
pub const ARPEGGIO_MODES: [crate::arpeggio::Mode; 4] = [
    crate::arpeggio::Mode::Up,
    crate::arpeggio::Mode::Down,
    crate::arpeggio::Mode::UpAndDown,
    crate::arpeggio::Mode::Random,
];
/// The arpeggio's ranges: 1 to 4 octaves.
pub const ARPEGGIO_OCTAVES: u8 = crate::arpeggio::MOST_OCTAVES;
/// What steps the arpeggio, in the order of [`ARPEGGIO_CLOCK`]'s bands.
pub const ARPEGGIO_CLOCKS: [crate::arpeggio::Clock; 4] = [
    crate::arpeggio::Clock::Internal,
    crate::arpeggio::Clock::Eighths,
    crate::arpeggio::Clock::EighthTriplets,
    crate::arpeggio::Clock::Sixteenths,
];
/// The most keys the arpeggio plays: "any sequence up to eight notes in
/// length" (owner's manual, printed page 13).
pub const ARPEGGIO_KEYS: usize = 8;
/// Positions of [`ARPEGGIO_MODE`] and [`ARPEGGIO_CLOCK`], as bytes.
const ARPEGGIO_MODE_COUNT: u8 = 4;
const ARPEGGIO_CLOCK_COUNT: u8 = 4;
const _: () = assert!(ARPEGGIO_MODES.len() == ARPEGGIO_MODE_COUNT as usize);
const _: () = assert!(ARPEGGIO_CLOCKS.len() == ARPEGGIO_CLOCK_COUNT as usize);
/// The arpeggio's controls before any message: off, UP, 4 octaves, the
/// RATE knob at its middle, the internal clock.
///
/// Source: owner's manual, printed page 12: "When first selected, any
/// Arpeggio Mode will automatically assign an Arpeggio Range of 4
/// Octaves", and when the instrument "is switched 'Off', it will
/// automatically return it's choice to Range 4"; so 4 octaves before any
/// message. The rest are own choices, of which the manual says nothing.
const ARPEGGIO_DEFAULTS: [u8; 5] = [
    0,
    canonical(0, ARPEGGIO_MODE_COUNT),
    canonical(ARPEGGIO_OCTAVES - 1, ARPEGGIO_OCTAVES),
    64,
    canonical(0, ARPEGGIO_CLOCK_COUNT),
];
/// Portamento time (S8-15; MIDI 1.0 4.2, Table III, PDF 102).
pub const PORTAMENTO_TIME: u8 = 5;
/// Balance of the two halves (S8-10; MIDI 1.0 4.2, Table III).
pub const BALANCE: u8 = 8;
/// The chart's "BEND PITCH": the VCO bend depth (S8-14).
pub const BEND_PITCH: u8 = 41;
/// The chart's "PORTAMENTO SW" (S8-15).
pub const PORTAMENTO_SWITCH: u8 = 118;
/// The VCO bend depth before any message, in cents: two semitones
/// (S8-14; MIDI-90).
pub const BEND_DEFAULT_CENTS: u16 = 200;
/// The most VCO bend depth, in cents: an octave (S8-14; `mod.rs`'s
/// `BEND_MAX`, from the service notes' adjustment 25-1; MIDI-90).
pub const BEND_MOST_CENTS: u16 = 1_200;
/// The largest cents of data entry's fine part that registered parameter
/// number 0 takes; a larger value is taken as this (S8-31 item 2).
pub const BEND_FINE_MOST: u8 = 99;
/// The balance before controller 8 arrives (S8-10).
pub const BALANCE_CENTRE: u8 = 64;

/// The controllers of the settings no patch holds, in the order of the
/// settings that follow the patch's 42 in the table ([`PARAMETERS`]): each
/// such setting is its controller's value, as a patch's are (S8-21).
pub const LIVE_CONTROLLERS: [u8; LIVE_SETTINGS] =
    [KEY_MODE, SPLIT_POINT, ARPEGGIO, ARPEGGIO_MODE, ARPEGGIO_RANGE, ARPEGGIO_RATE, ARPEGGIO_CLOCK];
/// How many settings no patch holds.
pub const LIVE_SETTINGS: usize = 7;

/// The settings of the instrument that no patch holds, each as its
/// controller's value 0 to 127 ([`LIVE_CONTROLLERS`]): the key mode, the
/// split point and the arpeggio. A program change leaves them; their
/// controllers set them on any channel (S8-2 item 2).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Live {
    /// The values, in the order of [`LIVE_CONTROLLERS`].
    pub values: [u8; LIVE_SETTINGS],
}

impl Live {
    /// Before any message: whole, the split point at key 60 (S8-18), the
    /// arpeggio at its defaults (`ARPEGGIO_DEFAULTS`: the owner's manual,
    /// printed page 12, and own choices).
    pub const DEFAULT: Self = Self {
        values: [
            canonical(KEY_MODE_WHOLE, KEY_MODES),
            SPLIT_DEFAULT,
            ARPEGGIO_DEFAULTS[0],
            ARPEGGIO_DEFAULTS[1],
            ARPEGGIO_DEFAULTS[2],
            ARPEGGIO_DEFAULTS[3],
            ARPEGGIO_DEFAULTS[4],
        ],
    };

    /// The value of controller `number`, if it is one of these settings'.
    #[must_use]
    pub fn get(&self, number: u8) -> Option<u8> {
        let place = LIVE_CONTROLLERS.iter().position(|&each| each == number)?;
        self.values.get(place).copied()
    }

    /// Sets the value of controller `number`, a value above 127 taken as
    /// 127; answers whether it is one of these settings'.
    pub fn set(&mut self, number: u8, value: u8) -> bool {
        let place = LIVE_CONTROLLERS.iter().position(|&each| each == number);
        match place.and_then(|place| self.values.get_mut(place)) {
            Some(kept) => {
                *kept = value.min(DATA_MAX);
                true
            }
            None => false,
        }
    }

    /// The key mode's code (S8-18): the position of the key mode
    /// controller's value among [`KEY_MODES`] (S8-21 item 4).
    #[must_use]
    pub fn key_mode_code(&self) -> u8 {
        position(self.get(KEY_MODE).unwrap_or(0), KEY_MODES)
    }

    /// The split point.
    #[must_use]
    pub fn split_point(&self) -> u8 {
        self.get(SPLIT_POINT).unwrap_or(SPLIT_DEFAULT)
    }

    /// The arpeggio's controls for the arpeggiator, each read by S8-21:
    /// the switch on from 64, the selectors by their bands; the internal
    /// clock's rate is `millihertz`, which the instrument's law gives from
    /// the RATE knob ([`ARPEGGIO_RATE`]'s value).
    #[must_use]
    pub fn arpeggio(&self, millihertz: u32) -> crate::arpeggio::Settings {
        let value = |number| self.get(number).unwrap_or(0);
        let band = |number, positions: usize| position(value(number), u8::try_from(positions).unwrap_or(u8::MAX));
        crate::arpeggio::Settings {
            on: value(ARPEGGIO) >= super::patch::SWITCH_ON,
            mode: ARPEGGIO_MODES
                .get(usize::from(band(ARPEGGIO_MODE, ARPEGGIO_MODES.len())))
                .copied()
                .unwrap_or(crate::arpeggio::Mode::Up),
            octaves: band(ARPEGGIO_RANGE, usize::from(ARPEGGIO_OCTAVES)).saturating_add(1),
            millihertz,
            clock: ARPEGGIO_CLOCKS
                .get(usize::from(band(ARPEGGIO_CLOCK, ARPEGGIO_CLOCKS.len())))
                .copied()
                .unwrap_or(crate::arpeggio::Clock::Internal),
        }
    }
}

impl Default for Live {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// The key the keyboard splits at before any message: keys from it up
/// play the upper patch (S8-18).
///
/// Source: owner's manual, printed page 11: "The keyboard is split into
/// two octaves for the Lower section and three octaves for the Upper,
/// marked by an arrow", two octaves above the lowest C, key 36 (S8-5,
/// S8-18).
pub const SPLIT_DEFAULT: u8 = 60;

/// The controllers that act on the whole instrument on any channel (S8-2
/// item 2): the performance controls, the registered parameter
/// controllers and the common layer's 120, 121 and 123 to 127.
#[must_use]
pub const fn is_performance_controller(number: u8) -> bool {
    matches!(
        number,
        controller::MODULATION
            | PORTAMENTO_TIME
            | controller::VOLUME
            | BALANCE
            | controller::EXPRESSION
            | BEND_PITCH
            | controller::SUSTAIN
            | PORTAMENTO_SWITCH
            | KEY_MODE
            | SPLIT_POINT
            | ARPEGGIO
            | ARPEGGIO_MODE
            | ARPEGGIO_RANGE
            | ARPEGGIO_RATE
            | ARPEGGIO_CLOCK
            | controller::DATA_ENTRY
            | controller::DATA_ENTRY_FINE
            | controller::DATA_INCREMENT
            | controller::DATA_DECREMENT
            | controller::NRPN_FINE
            | controller::NRPN_COARSE
            | controller::RPN_FINE
            | controller::RPN_COARSE
            | controller::ALL_SOUND_OFF
            | controller::RESET_ALL_CONTROLLERS
            | controller::ALL_NOTES_OFF
            | controller::OMNI_OFF
            | controller::OMNI_ON
            | controller::MONO_ON
            | controller::POLY_ON
    )
}

/// Why synth8 does not take a message: the requirement of
/// `neoteletext-common/docs/audio/synth8.md` (or the architecture) that says
/// so, for the strict check's refusal.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NotTaken {
    /// The requirement, such as `"S8-2"`.
    pub requirement: &'static str,
}

const fn not_taken(requirement: &'static str) -> Result<(), NotTaken> {
    Err(NotTaken { requirement })
}

/// Whether synth8 acts on `message` (S8-1): notes and pitch bend on every
/// channel; the performance controllers on every channel (S8-2 item 2);
/// the 42 panel controllers and controller 63, and program changes 0 to
/// 63, on channels 1 and 2 alone (S8-2 items 4 and 5, S8-29 (b)). Key and
/// channel pressure (S8-6), every other controller, system exclusive and a
/// data byte above 127 are not taken. A data entry is taken whatever the
/// selection, which only the message's place in the stream decides
/// (S8-31). The timing clock, start, continue and stop are taken for the
/// arpeggio (DEC-7904 item 11); no other system real-time message is.
///
/// # Errors
///
/// [`NotTaken`], naming the requirement, for a message synth8 does not act
/// on.
pub fn accepts(message: &Message<'_>) -> Result<(), NotTaken> {
    let message = match message {
        Message::Channel(message) => message,
        Message::RealTime(byte) if takes_real_time(*byte) => return Ok(()),
        Message::RealTime(_) | Message::SystemExclusive(_) => return not_taken("S8-1"),
    };
    if message.data1 > DATA_MAX || message.data2 > DATA_MAX || message.status < crate::midi::STATUS_BIT {
        return not_taken("MIDI-11");
    }
    let half = message.channel() < HALF_CHANNELS;
    match message.kind() {
        status::KEY_PRESSURE | status::CHANNEL_PRESSURE => not_taken("S8-6"),
        status::PROGRAM_CHANGE if !half => not_taken("S8-2"),
        status::PROGRAM_CHANGE if usize::from(message.data1) >= MOST_PATCHES => not_taken("S8-29"),
        status::NOTE_OFF | status::NOTE_ON | status::PITCH_BEND | status::PROGRAM_CHANGE => Ok(()),
        status::CONTROL_CHANGE => {
            let number = message.data1;
            if number == controller::LOCAL_CONTROL {
                not_taken("MIDI-8")
            } else if is_performance_controller(number) {
                Ok(())
            } else if Param::of_controller(number).is_some() {
                if half { Ok(()) } else { not_taken("S8-2") }
            } else {
                not_taken("S8-16")
            }
        }
        _ => not_taken("S8-1"),
    }
}

/// Whether the arpeggio follows the system real-time message `byte`: the
/// timing clock, start, continue and stop (MIDI 1.0 4.2, printed page 30).
#[must_use]
pub const fn takes_real_time(byte: u8) -> bool {
    matches!(byte, status::TIMING_CLOCK | status::START | status::CONTINUE | status::STOP)
}

/// The VCO bend depth controller 41's value sets, in cents: `floor((v ×
/// 1,200 + 63) ÷ 127)` (S8-14). A value above 127 is taken as 127.
#[must_use]
pub fn vco_bend_cents(value: u8) -> u16 {
    let value = u32::from(value.min(DATA_MAX));
    let half = u32::from(DATA_MAX >> 1);
    let cents = value.saturating_mul(u32::from(BEND_MOST_CENTS)).saturating_add(half).checked_div(u32::from(DATA_MAX));
    u16::try_from(cents.unwrap_or(0)).unwrap_or(BEND_MOST_CENTS)
}

/// The VCO bend depth after a data entry, increment or decrement to
/// registered parameter number 0, from the depth `cents` before it (S8-31
/// item 2): coarse sets the semitones and clears the cents; fine sets the
/// cents above the semitones, a value above 99 taken as 99; increment and
/// decrement move by one cent; each result held to 0 to 1,200 cents.
#[must_use]
pub fn bend_entry(cents: u16, entry: DataEntry) -> u16 {
    let semitones = cents / CENTS_PER_SEMITONE;
    let wanted = match entry {
        DataEntry::Coarse(value) => u16::from(value).saturating_mul(CENTS_PER_SEMITONE),
        DataEntry::Fine(value) => {
            semitones.saturating_mul(CENTS_PER_SEMITONE).saturating_add(u16::from(value.min(BEND_FINE_MOST)))
        }
        DataEntry::Increment(_) => cents.saturating_add(1),
        DataEntry::Decrement(_) => cents.saturating_sub(1),
    };
    wanted.min(BEND_MOST_CENTS)
}

/// The data entry a control change is, if it is one.
#[must_use]
pub const fn data_entry(number: u8, value: u8) -> Option<DataEntry> {
    match number {
        controller::DATA_ENTRY => Some(DataEntry::Coarse(value)),
        controller::DATA_ENTRY_FINE => Some(DataEntry::Fine(value)),
        controller::DATA_INCREMENT => Some(DataEntry::Increment(value)),
        controller::DATA_DECREMENT => Some(DataEntry::Decrement(value)),
        _ => None,
    }
}

/// The patch as its 42 bytes (S8-23).
#[must_use]
pub const fn pack_patch(patch: &Patch) -> [u8; PATCH_BYTES] {
    patch.to_bytes()
}

/// The patch bytes hold (S8-23).
///
/// # Errors
///
/// [`PatchError::Length`] for bytes that are not 42 long, and
/// [`PatchError::Value`] for a byte above 127.
pub fn check_patch(bytes: &[u8]) -> Result<Patch, PatchError> {
    Patch::from_slice(bytes)
}

/// Why bytes are no synth8 bank image (S8-29 (a)).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BankError {
    /// No patch.
    Empty,
    /// More than [`MOST_PATCHES`] patches: how many.
    TooMany(usize),
    /// A length that is not a whole number of patches: the length.
    Length(usize),
    /// The output has no room for the image: the bytes it needs.
    Room(usize),
    /// Patch `index` is faulty.
    Patch {
        /// The patch's number in the bank, from 0.
        index: usize,
        /// What is wrong with it.
        error: PatchError,
    },
}

/// Writes the bank image of `patches` into `out`, patch k at byte `k ×
/// 42` (S8-29 (a)), and answers its length.
///
/// # Errors
///
/// [`BankError::Empty`] for no patch, [`BankError::TooMany`] past 64,
/// [`BankError::Room`] when `out` is shorter than the image.
pub fn build_bank(patches: &[Patch], out: &mut [u8]) -> Result<usize, BankError> {
    if patches.is_empty() {
        return Err(BankError::Empty);
    }
    if patches.len() > MOST_PATCHES {
        return Err(BankError::TooMany(patches.len()));
    }
    let length = patches.len().saturating_mul(PATCH_BYTES);
    let room = out.get_mut(..length).ok_or(BankError::Room(length))?;
    for (chunk, patch) in room.as_chunks_mut::<PATCH_BYTES>().0.iter_mut().zip(patches) {
        *chunk = pack_patch(patch);
    }
    Ok(length)
}

/// Checks a bank image (S8-29 (a)) and answers how many patches it holds,
/// every one of which the instrument would take.
///
/// # Errors
///
/// [`BankError::Empty`], [`BankError::Length`], [`BankError::TooMany`], or
/// [`BankError::Patch`] for the first faulty patch.
pub fn check_bank(image: &[u8]) -> Result<usize, BankError> {
    if image.is_empty() {
        return Err(BankError::Empty);
    }
    if !image.len().is_multiple_of(PATCH_BYTES) {
        return Err(BankError::Length(image.len()));
    }
    let count = image.len() / PATCH_BYTES;
    if count > MOST_PATCHES {
        return Err(BankError::TooMany(count));
    }
    for (index, chunk) in image.as_chunks::<PATCH_BYTES>().0.iter().enumerate() {
        Patch::from_bytes(chunk).map_err(|error| BankError::Patch { index, error })?;
    }
    Ok(count)
}

/// The units of the instrument's patch numbers, and their tens: each 1 to
/// 8 (owner's manual, printed pages 9 and 10, figure 2).
const DIGITS: u8 = 8;
/// A patch number's tens.
const TEN: u8 = 10;

/// The program of the instrument's patch number 11 to 88, `(tens − 1) ×
/// 8 + (units − 1)` (S8-28); `None` for a number whose either digit is
/// not 1 to 8.
#[must_use]
pub const fn program_of_patch_number(number: u8) -> Option<u8> {
    let (tens, units) = (number / TEN, number % TEN);
    if tens < 1 || tens > DIGITS || units < 1 || units > DIGITS {
        return None;
    }
    Some(tens.saturating_sub(1).saturating_mul(DIGITS).saturating_add(units.saturating_sub(1)))
}

/// The instrument's patch number of program 0 to 63 (S8-28); `None` past
/// 63.
#[must_use]
pub const fn patch_number_of_program(program: u8) -> Option<u8> {
    if program as usize >= MOST_PATCHES {
        return None;
    }
    let (tens, units) = (program / DIGITS, program % DIGITS);
    Some(tens.saturating_add(1).saturating_mul(TEN).saturating_add(units).saturating_add(1))
}

// Named by its path so that it is found both where this module is a file
// of its own and where the feature `interface` alone reads it through a
// path from the crate root (lib.rs).
#[path = "interface/parameters.rs"]
mod parameters;
pub use parameters::{
    PARAMETERS, PARTS, byte_value, default_value, live_controller, live_parameter, param_of, parameter, program_patch,
    set_live_parameter, set_parameter, setting_messages,
};
