//! synth808's interface, with no synthesis: which messages it takes, its
//! patch's packer and check, its bank's builder and check, the choice of a
//! patch by program change, and its settings.
//!
//! It is built with the crate's `interface` feature alone, which carries
//! no family's synthesis code, as well as with `synth808`; the instrument
//! (`synth808::midi`) uses the same tables, so that a program's check is
//! the instrument's own (MIDI-21).

use crate::midi::common::Config;
use crate::midi::{
    ChannelMessage, DATA_MAX, KIND_MASK, MOST_BANK_BYTES, MOST_BANK_PATCHES, Message, STATUS_BIT, controller, status,
};

pub use super::patch::{
    ACCENT_VELOCITY, CIRCUITS, CONTROLLERS, Circuit, DEFAULT_BYTES, Drum, PATCH_BYTES, Patch, PatchFault, bank_patch,
    drum_of_key, place,
};

/// How far a full pitch bend would move a pitch before any message sets
/// it, in cents (MIDI-90). Nothing of the instrument has a pitch a bend
/// moves; the range is kept because the common layer keeps it for every
/// family that plays notes (MIDI-9).
///
/// Source: own choice: two semitones, what a player assumes before
/// registered parameter 0 says otherwise, as synth303's.
pub const BEND_RANGE_CENTS: u16 = 200;
/// The largest pitch bend range, a larger being set to it, in cents.
///
/// Source: own choice: two octaves, as synth303's.
pub const MOST_BEND_RANGE_CENTS: u16 = 2_400;
/// The bytes of a bank of the most patches: 128 × 22 = 2,816.
pub const MOST_BANK_IMAGE_BYTES: usize = MOST_BANK_PATCHES * PATCH_BYTES;
const _: () = assert!(MOST_BANK_IMAGE_BYTES <= MOST_BANK_BYTES);

/// synth808's figures for the common layer: the bend range above, no bank
/// select (one bank, reached by program changes), and controllers 99 and
/// 98 select a non-registered parameter, to which data entry then changes
/// nothing.
pub const CONFIG: Config = Config {
    bend_range_cents: BEND_RANGE_CENTS,
    most_bend_range_cents: MOST_BEND_RANGE_CENTS,
    bank_select: false,
    non_registered: true,
};

/// Whether a controller that the common layer hands on moves a knob of
/// synth808's panel.
#[must_use]
pub fn moves(number: u8) -> bool {
    place(number).is_some()
}

/// Whether synth808 acts on a message: a note off or on of a key of the drum map
/// ([`drum_of_key`]), program change and pitch bend; a control change of
/// the panel or of the common layer (MIDI-9); and never a note of another
/// key, a pressure, a system exclusive message or a data byte above 127.
#[must_use]
pub fn accepts(message: &Message<'_>) -> bool {
    let Message::Channel(message) = message else { return false };
    if message.status & STATUS_BIT == 0 || message.data1 > DATA_MAX || message.data2 > DATA_MAX {
        return false;
    }
    match message.status & KIND_MASK {
        status::NOTE_OFF | status::NOTE_ON => drum_of_key(message.data1).is_some(),
        status::PROGRAM_CHANGE | status::PITCH_BEND => true,
        status::CONTROL_CHANGE => takes_controller(message.data1),
        _ => false,
    }
}

/// Whether a control change of `number` is one synth808 takes.
fn takes_controller(number: u8) -> bool {
    moves(number)
        || matches!(
            number,
            controller::DATA_ENTRY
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

/// A patch's 22 bytes.
#[must_use]
pub const fn pack_patch(patch: &Patch) -> [u8; PATCH_BYTES] {
    patch.to_bytes()
}

/// The patch `bytes` hold, checked as the instrument checks it: exactly 22
/// bytes, each 0 to 127.
///
/// # Errors
///
/// [`PatchFault`] says which rule the bytes break.
pub fn check_patch(bytes: &[u8]) -> Result<Patch, PatchFault> {
    Patch::from_bytes(bytes)
}

/// Why bytes are not a synth808 bank.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BankError {
    /// No patch, more than 128, or a length that is not whole patches:
    /// the length.
    Length(usize),
    /// The patch of this number is faulty.
    Patch(usize, PatchFault),
}

/// Writes a bank image of `patches` into `out`: 1 to 128 patches of 22
/// bytes back to back, patch k at byte `k × 22` (MIDI-56 form 2), and
/// answers its length.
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
/// [`check_patch`] takes (MIDI-53, MIDI-63).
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

/// A control change on `channel`.
const fn control(channel: u8, number: u8, value: u8) -> Message<'static> {
    Message::Channel(ChannelMessage::new(status::CONTROL_CHANGE, channel, number, value))
}

/// The 22 control changes a patch stands for, in its byte order, on
/// `channel`: a patch sent as messages, all at one instant.
pub fn patch_messages(patch: &Patch, channel: u8) -> impl Iterator<Item = Message<'static>> {
    CONTROLLERS.into_iter().zip(patch.to_bytes()).map(move |(number, byte)| control(channel, number, byte))
}

// Named by its path so that it is found both where this module is a file
// of its own and where the feature `interface` alone reads it.
#[path = "interface/parameters.rs"]
mod parameters;
pub use parameters::{PARAMETERS, default_value, parameter, set_parameter, setting_messages};
