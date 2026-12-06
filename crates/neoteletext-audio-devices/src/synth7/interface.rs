//! synth7's interface, with no synthesis code: built under the feature
//! `interface` as well as `synth7`, so that a program checks and packs with
//! the instrument's own code (MIDI-21).
//!
//! - [`accepts`]: whether synth7 acts on a message (S7-5, S7-37).
//! - [`Patch`], [`pack_patch`] and [`check_patch`]: a voice, its
//!   single-voice dump, and the check of one (S7-38 to S7-40, S7-45).
//! - [`build_bank`] and [`check_bank`]: the 32-voice dump of a bank, and
//!   its check (S7-41, S7-42; DEC-6465 answer 18).
//! - [`program_voice`]: the voice a program change chooses (S7-50).
//! - [`PARAMETERS`]: the settings, by name.

use super::patch::{BANK_VOICES, SYSEX_BYTES};
use super::sysex::{
    self, DumpError, Kind, VOICE_DUMP_BYTES, bank_dump, bank_voice, check_bank_dump, classify_event,
    read_parameter_change_event, read_voice_dump, voice_dump,
};
use crate::midi::{Banks, ChannelMessage, DATA_MAX, Message, Outcome, controller, status};

pub use super::patch::Patch;
pub use super::patch::{BankError, PatchError};

/// The most banks synth7 reads: the internal voices and the cartridge's,
/// which program changes 0 to 31 and 32 to 63 reach (S7-50).
pub const MOST_BANKS: usize = 2;
/// The program numbers of one bank: 32 (S7-50).
const PROGRAMS_PER_BANK: u8 = 32;
const _: () = assert!(PROGRAMS_PER_BANK as usize == BANK_VOICES);

/// The controllers synth7 acts on (S7-10): the modulation wheel, breath,
/// foot, portamento time, data entry, volume, the fine data entry, the
/// sustain and portamento switches, increment and decrement, the
/// registered parameter number, and the channel mode messages 120, 121
/// and 123 to 127. Data entry, increment and decrement act only while
/// registered parameter number 0 is selected (S7-9, S7-18).
pub const CONTROLLERS: [u8; 20] = [
    controller::MODULATION,
    BREATH,
    FOOT,
    PORTAMENTO_TIME,
    controller::DATA_ENTRY,
    controller::VOLUME,
    controller::DATA_ENTRY_FINE,
    controller::SUSTAIN,
    controller::PORTAMENTO,
    controller::DATA_INCREMENT,
    controller::DATA_DECREMENT,
    controller::RPN_FINE,
    controller::RPN_COARSE,
    controller::ALL_SOUND_OFF,
    controller::RESET_ALL_CONTROLLERS,
    controller::ALL_NOTES_OFF,
    controller::OMNI_OFF,
    controller::OMNI_ON,
    controller::MONO_ON,
    controller::POLY_ON,
];

/// Controller 2, the breath controller (S7-12; DX7 manual, page 32).
pub const BREATH: u8 = 2;
/// Controller 4, the foot controller (S7-13; DX7 manual, page 32).
pub const FOOT: u8 = 4;
/// Controller 5, portamento time (S7-14; DX7 manual, page 32).
pub const PORTAMENTO_TIME: u8 = 5;

/// Whether synth7 acts on `message` (S7-5): a note off or on, a control
/// change of [`CONTROLLERS`], a program change, channel pressure, a pitch
/// bend, every data byte at most 127; or a single-voice dump or parameter
/// change that is whole and in range (S7-37 to S7-45). Everything else,
/// the 32-voice dump among it, is refused.
#[must_use]
pub fn accepts(message: &Message<'_>) -> bool {
    match message {
        Message::Channel(ChannelMessage { status, data1, data2 }) => {
            if *data1 > DATA_MAX || *data2 > DATA_MAX {
                return false;
            }
            match status & crate::midi::KIND_MASK {
                status::NOTE_OFF
                | status::NOTE_ON
                | status::PROGRAM_CHANGE
                | status::CHANNEL_PRESSURE
                | status::PITCH_BEND => true,
                status::CONTROL_CHANGE => CONTROLLERS.contains(data1),
                _ => false,
            }
        }
        Message::SystemExclusive(after_start) => match classify_event(after_start).0 {
            Kind::VoiceDump => check_voice_event(after_start).is_ok(),
            Kind::ParameterChange => read_parameter_change_event(after_start).is_ok(),
            Kind::BankDump | Kind::Other => false,
        },
        // No system real-time message is taken (MIDI-8).
        Message::RealTime(_) => false,
    }
}

/// Checks a single-voice dump given as its bytes after its `F0`.
///
/// # Errors
///
/// As [`check_patch`].
pub fn check_voice_event(after_start: &[u8]) -> Result<(u8, Patch), DumpError> {
    let mut message = [0_u8; VOICE_DUMP_BYTES];
    if after_start.len() != VOICE_DUMP_BYTES.saturating_sub(1) {
        return Err(DumpError::Length);
    }
    for (place, &byte) in message.iter_mut().zip(core::iter::once(&sysex::START).chain(after_start)) {
        *place = byte;
    }
    read_voice_dump(&message)
}

/// The single-voice dump of `patch` on `channel` (0 to 15), a patch sent
/// as a message (S7-38).
#[must_use]
pub fn pack_patch(patch: &Patch, channel: u8) -> [u8; VOICE_DUMP_BYTES] {
    voice_dump(patch, channel)
}

/// Checks a single-voice dump of exactly 163 bytes, `F0` to `F7`, any
/// channel, as the instrument does (S7-29, S7-38, S7-39, S7-45), and
/// gives its voice.
///
/// # Errors
///
/// A [`DumpError`] naming the fault, and the byte where it has one.
pub fn check_patch(message: &[u8]) -> Result<Patch, DumpError> {
    read_voice_dump(message).map(|(_, patch)| patch)
}

/// Why a bank could not be built.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildError {
    /// No voice was given.
    Empty,
    /// More than 32 voices were given (DEC-6465 answer 18).
    TooLong,
}

/// The 32-voice dump of `voices`, voice k at program k, on channel 0;
/// places past the voices given hold the default voice (S7-51; DEC-6465
/// answer 18).
///
/// # Errors
///
/// [`BuildError::Empty`] for no voice, [`BuildError::TooLong`] for more
/// than 32.
pub fn build_bank(voices: &[Patch]) -> Result<[u8; SYSEX_BYTES], BuildError> {
    if voices.is_empty() {
        return Err(BuildError::Empty);
    }
    if voices.len() > BANK_VOICES {
        return Err(BuildError::TooLong);
    }
    let mut all = [Patch::DEFAULT; BANK_VOICES];
    for (place, voice) in all.iter_mut().zip(voices) {
        *place = *voice;
    }
    Ok(bank_dump(&all))
}

/// Checks a bank image: exactly one 32-voice dump of 4,104 bytes, any
/// channel, whose every voice is in range (S7-41, S7-42, S7-45 to
/// S7-48).
///
/// # Errors
///
/// A [`BankError`] naming the fault, and the voice where it is in one.
pub fn check_bank(image: &[u8]) -> Result<(), BankError> {
    super::Bank::from_sysex(image).map(|_| ())
}

/// The voice program change `program` chooses from `banks` (S7-50,
/// MIDI-59): programs 0 to 31 voice `p` of bank index 0, programs 32 to 63
/// voice `p − 32` of bank index 1. Where the mapping reaches no voice (64
/// to 127, or a bank the sound does not name) the default voice and
/// [`Outcome::PassedOver`]; where the dump or the voice is faulty, the
/// default voice and [`Outcome::PatchRefused`] (MIDI-63). The whole dump's
/// frame and checksum are checked before its voice is read, so the work is
/// bounded by the image's 4,104 bytes (MIDI-66).
#[must_use]
pub fn program_voice(banks: &Banks<'_>, program: u8) -> (Patch, Outcome) {
    let bank = usize::from(program / PROGRAMS_PER_BANK);
    let voice = usize::from(program % PROGRAMS_PER_BANK);
    if bank >= MOST_BANKS {
        return (Patch::DEFAULT, Outcome::PassedOver);
    }
    let Some(image) = banks.get(bank) else { return (Patch::DEFAULT, Outcome::PassedOver) };
    match check_bank_dump(image).and_then(|data| bank_voice(data, voice)) {
        Ok(patch) => (patch, Outcome::Applied),
        Err(_) => (Patch::DEFAULT, Outcome::PatchRefused),
    }
}

/// What controller 5's value, 0 to 127, sets PORTAMENTO TIME to, 0 to 99:
/// `floor((value × 99 + 63) ÷ 127)` (S7-14; this family's own,
/// `neoteletext-common/docs/audio/synth7.md` section 15 item 7).
#[must_use]
pub fn portamento_time(value: u8) -> u8 {
    let scaled = u16::from(value.min(DATA_MAX))
        .saturating_mul(u16::from(super::patch::MAX_99))
        .saturating_add(u16::from(DATA_MAX / 2))
        .checked_div(u16::from(DATA_MAX))
        .unwrap_or(0);
    u8::try_from(scaled).unwrap_or(super::patch::MAX_99)
}

// Named by its path so that it is found both where this module is a file
// of its own and where the feature `interface` alone reads it through a
// path from the crate root (lib.rs).
#[path = "interface/parameters.rs"]
mod parameters;
pub use parameters::{
    PARAMETER_COUNT, PARAMETERS, default_value, parameter, parameter_of, set_parameter, setting_messages,
};
