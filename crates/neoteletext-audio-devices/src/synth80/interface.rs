//! synth80's interface, with no synthesis: which messages it takes, its
//! patch's packer and check, its bank's builder and check, the choice of a
//! patch by bank select and program change, and its settings
//! (`neoteletext-common/docs/audio/synth80.md`, S80-1, S80-33, S80-36, S80-40,
//! S80-41).
//!
//! It is built with the crate's `interface` feature alone, which carries
//! no family's synthesis code, as well as with `synth80`; the instrument
//! uses the same tables.

use crate::midi::common::Config;
use crate::midi::{
    Banks, ChannelMessage, DATA_MAX, KIND_MASK, MOST_BANK_BYTES, MOST_BANK_PATCHES, Message, Outcome, controller,
    status,
};

pub use super::patch::{PATCH_BYTES, Patch, PatchError, Tone, controller_of, place_of};
pub use super::presets::PRESETS;

/// The pitch bend range before any message: 3 semitones (S80-7; DD
/// manual, PDF page 60: "The default setting is 3 semitones").
pub const BEND_RANGE_CENTS: u16 = 300;
/// The largest pitch bend range, a larger being set to it: 99 semitones
/// (S80-7; DD manual, PDF page 60: "The allowable range is 1 to 99
/// semitones").
pub const MOST_BEND_RANGE_CENTS: u16 = 9_900;
/// The banks controller 0 reaches: values 0, 1 and 2 (S80-36; DD manual,
/// PDF page 18: "0 = User Bank 1, 1 = User Bank 2, and 2 = Factory
/// Bank").
pub const BANKS: usize = 3;
/// COARSE PITCH, a performance controller outside the patch (S80-47; DD
/// manual, PDF page 73).
pub const COARSE_PITCH: u8 = 93;
/// FINE PITCH (S80-47; DD manual, PDF page 73).
pub const FINE_PITCH: u8 = 94;
/// How far coarse pitch reaches either way, in cents: the manual's
/// "approximately 5 semitones" taken as exactly 500 (S80-47; DD manual,
/// PDF page 34).
pub const COARSE_CENTS: u16 = 500;
/// How far fine pitch reaches either way: "approximately 1 semitone"
/// (S80-47; DD manual, PDF page 34).
pub const FINE_CENTS: u16 = 100;
/// The tuning controllers' value before any arrives: their centre
/// (S80-47).
pub const TUNING_CENTRE: u8 = super::patch::LEVER_CENTRE;
/// The RIBBON CONTROLLER \[19\]'s position, its most significant seven
/// bits, a performance controller outside the patch (S80-48, S80-7 as
/// amended, DEC-7904 item 2). Section 6.2, rule 6: the ribbon takes 14
/// and 15, the one pair of consecutive numbers its rules 1 to 3 leave free,
/// as a coarse and a fine controller; 9 stays free and is counted as
/// ignored (S80-1).
pub const RIBBON: u8 = 14;
/// The ribbon's least significant seven bits (S80-48). MIDI 1.0's own
/// partner of controller 14, controller 46, is channel I's tone control in
/// the adopted table (S80-22).
pub const RIBBON_FINE: u8 = 15;
/// The ribbon's position before any arrives, and where its controllers'
/// 14 bits move nothing: its centre, coded as a pitch bend's (controller
/// 14 at 64 and 15 at 0; S80-48).
pub const RIBBON_CENTRE: u16 = crate::midi::PITCH_BEND_CENTRE;
/// The bytes of a bank of the most patches: 128 × 85 = 10,880 (S80-41
/// (a)).
pub const MOST_BANK_IMAGE_BYTES: usize = MOST_BANK_PATCHES * PATCH_BYTES;
const _: () = assert!(MOST_BANK_IMAGE_BYTES <= MOST_BANK_BYTES);

/// synth80's figures for the common layer: the bend range of S80-7, bank
/// select by controller 0 (S80-36), and non-registered parameter numbers
/// selected, so that a data entry after one goes to no parameter of
/// synth80 and is counted (S80-7).
pub const CONFIG: Config = Config {
    bend_range_cents: BEND_RANGE_CENTS,
    most_bend_range_cents: MOST_BEND_RANGE_CENTS,
    bank_select: true,
    non_registered: true,
};

/// Whether a controller that the common layer hands on moves something of
/// synth80: the modulation wheel (S80-24), coarse and fine pitch (S80-47),
/// the ribbon (S80-48) or a control of the patch (S80-10, S80-11,
/// S80-18, S80-20).
#[must_use]
pub fn moves(number: u8) -> bool {
    matches!(number, controller::MODULATION | COARSE_PITCH | FINE_PITCH | RIBBON | RIBBON_FINE)
        || place_of(number).is_some()
}

/// Whether synth80 acts on a message (S80-1): note off and on, both pressures,
/// program change and pitch bend; a control change of the controllers
/// S80-7, S80-10, S80-11, S80-18, S80-20, S80-24 to S80-29, S80-36,
/// S80-47 and S80-48 name; and never a system exclusive message (S80-9)
/// or a data byte above 127.
#[must_use]
pub fn accepts(message: &Message<'_>) -> bool {
    let Message::Channel(message) = message else { return false };
    if message.status & crate::midi::STATUS_BIT == 0 || message.data1 > DATA_MAX || message.data2 > DATA_MAX {
        return false;
    }
    match message.status & KIND_MASK {
        status::NOTE_OFF
        | status::NOTE_ON
        | status::KEY_PRESSURE
        | status::PROGRAM_CHANGE
        | status::CHANNEL_PRESSURE
        | status::PITCH_BEND => true,
        status::CONTROL_CHANGE => takes_controller(message.data1),
        _ => false,
    }
}

/// Whether a control change of `number` is one synth80 takes (S80-1).
fn takes_controller(number: u8) -> bool {
    moves(number)
        || matches!(
            number,
            controller::BANK_SELECT
                | controller::DATA_ENTRY
                | controller::VOLUME
                | controller::DATA_ENTRY_FINE
                | controller::SUSTAIN
                | controller::DATA_INCREMENT
                | controller::DATA_DECREMENT
                | controller::NRPN_FINE
                | controller::NRPN_COARSE
                | controller::RPN_FINE
                | controller::RPN_COARSE
                | controller::ALL_SOUND_OFF
                | controller::RESET_ALL_CONTROLLERS
                | controller::ALL_NOTES_OFF..=controller::POLY_ON
        )
}

/// A patch's 85 bytes (S80-33).
#[must_use]
pub fn pack_patch(patch: &Patch) -> [u8; PATCH_BYTES] {
    patch.to_bytes()
}

/// The patch `bytes` hold, checked as the instrument checks it: exactly 85
/// bytes, each 0 to 127 (S80-33).
///
/// # Errors
///
/// [`PatchError::Length`] or [`PatchError::Value`].
pub fn check_patch(bytes: &[u8]) -> Result<Patch, PatchError> {
    Patch::read(bytes)
}

/// Why bytes are not a synth80 bank (S80-41 (a)).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BankError {
    /// No patch, more than 128, or a length that is not whole patches:
    /// the length.
    Length(usize),
    /// The patch of this number is faulty.
    Patch(usize, PatchError),
}

/// Writes a bank image of `patches` into `out`: 1 to 128 patches of 85
/// bytes back to back, patch k at byte `k × 85` (S80-41 (a), MIDI-56 form
/// 2), and answers its length.
///
/// # Errors
///
/// [`BankError::Length`] for no patch or more than 128.
pub fn build_bank(patches: &[Patch], out: &mut [u8; MOST_BANK_IMAGE_BYTES]) -> Result<usize, BankError> {
    if patches.is_empty() || patches.len() > MOST_BANK_PATCHES {
        return Err(BankError::Length(patches.len().saturating_mul(PATCH_BYTES)));
    }
    for (place, patch) in out.as_chunks_mut::<PATCH_BYTES>().0.iter_mut().zip(patches) {
        *place = patch.to_bytes();
    }
    Ok(patches.len().saturating_mul(PATCH_BYTES))
}

/// Checks a bank image as the instrument reads it, and answers how many
/// patches it holds: 1 to 128 whole patches, each of which
/// [`check_patch`] takes (S80-41 (a), MIDI-53, MIDI-63).
///
/// # Errors
///
/// [`BankError::Length`] or the first faulty patch.
pub fn check_bank(image: &[u8]) -> Result<usize, BankError> {
    if image.is_empty() || image.len() > MOST_BANK_IMAGE_BYTES || !image.len().is_multiple_of(PATCH_BYTES) {
        return Err(BankError::Length(image.len()));
    }
    for (number, bytes) in image.as_chunks::<PATCH_BYTES>().0.iter().enumerate() {
        check_patch(bytes).map_err(|error| BankError::Patch(number, error))?;
    }
    Ok(image.len() / PATCH_BYTES)
}

/// The patch a program change chooses (S80-35, S80-36): controller 0's
/// value 0, 1 or 2 is the bank index, and the program the patch of that
/// number in it. Where controller 0 is 3 or more, the sound names no
/// such bank, or the bank holds no such patch, the default patch and
/// [`Outcome::PassedOver`]; where the patch is faulty, the default patch
/// and [`Outcome::PatchRefused`] (MIDI-59, MIDI-63).
#[must_use]
pub fn program_patch(banks: &Banks<'_>, bank: u8, program: u8) -> (Patch, Outcome) {
    let index = usize::from(bank);
    if index >= BANKS {
        return (Patch::DEFAULT, Outcome::PassedOver);
    }
    match banks.fixed_patch(index, usize::from(program), PATCH_BYTES) {
        None => (Patch::DEFAULT, Outcome::PassedOver),
        Some(bytes) => match check_patch(bytes) {
            Ok(patch) => (patch, Outcome::Applied),
            Err(_) => (Patch::DEFAULT, Outcome::PatchRefused),
        },
    }
}

/// A control change on `channel`.
const fn control(channel: u8, number: u8, value: u8) -> Message<'static> {
    Message::Channel(ChannelMessage::new(status::CONTROL_CHANGE, channel, number, value))
}

/// The 85 control changes a patch stands for, in its byte order, on
/// `channel` (S80-40): a patch sent as messages, all at one instant.
pub fn patch_messages(patch: &Patch, channel: u8) -> impl Iterator<Item = Message<'static>> {
    super::patch::CONTROLLERS
        .into_iter()
        .zip(patch.to_bytes())
        .map(move |(number, value)| control(channel, number, value))
}

/// The tone of a preset by its name on the button, as `PRESETS` holds it
/// (S80-42): "STRING 1", "BRASS 3" and so on.
#[must_use]
pub fn preset(name: &str) -> Option<Tone> {
    PRESETS.iter().find(|(button, _)| *button == name).map(|&(_, tone)| tone)
}

// Named by its path so that it is found both where this module is a file
// of its own and where the feature `interface` alone reads it through a
// path from the crate root (lib.rs).
#[path = "interface/parameters.rs"]
mod parameters;
pub use parameters::{
    PARAMETERS, byte_value, default_value, parameter, place_of_parameter, set_parameter, setting_messages,
};
