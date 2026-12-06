//! synth303's interface, with no synthesis: which messages it takes, its
//! patch's packer and check, its bank's builder and check, the choice of a
//! patch by program change, and its settings
//! (`neoteletext-common/docs/audio/synth303.md`, cited here as "S303-n").
//!
//! It is built with the crate's `interface` feature alone, which carries
//! no family's synthesis code, as well as with `synth303`; the instrument
//! (`synth303::midi`) uses the same tables, so that a program's check is
//! the instrument's own (MIDI-21).

use crate::midi::common::Config;
use crate::midi::{
    ChannelMessage, DATA_MAX, KIND_MASK, MOST_BANK_BYTES, MOST_BANK_PATCHES, Message, STATUS_BIT, controller, status,
};

pub use super::patch::{
    CONTROLLERS, DEFAULT_BYTES, PATCH_BYTES, Patch, PatchFault, SLIDE_CONTROLLER, SWITCH_ON, Waveform, bank_patch,
    controlled, place,
};

/// How far a full pitch bend moves the pitch before any message sets it,
/// in cents (S303-6).
///
/// Source: own choice: the instrument has no bender. Two semitones is
/// what a player assumes before registered parameter 0 says otherwise.
pub const BEND_RANGE_CENTS: u16 = 200;
/// The largest pitch bend range, a larger being set to it, in cents
/// (S303-6).
///
/// Source: own choice: two octaves, the most MIDI's data entry of
/// semitones is commonly given.
pub const MOST_BEND_RANGE_CENTS: u16 = 2_400;
/// The bytes of a bank of the most patches: 128 × 8 = 1,024 (S303-21).
pub const MOST_BANK_IMAGE_BYTES: usize = MOST_BANK_PATCHES * PATCH_BYTES;
const _: () = assert!(MOST_BANK_IMAGE_BYTES <= MOST_BANK_BYTES);

/// synth303's figures for the common layer: the bend range of S303-6, no
/// bank select (one bank, reached by program changes, S303-10), and
/// controllers 99 and 98 select a non-registered parameter, to which data
/// entry then changes nothing (S303-6).
pub const CONFIG: Config = Config {
    bend_range_cents: BEND_RANGE_CENTS,
    most_bend_range_cents: MOST_BEND_RANGE_CENTS,
    bank_select: false,
    non_registered: true,
};

/// Whether a controller that the common layer hands on moves something of
/// synth303: a control of the panel (S303-15) or the slide switch
/// (S303-14).
#[must_use]
pub fn moves(number: u8) -> bool {
    number == SLIDE_CONTROLLER || place(number).is_some()
}

/// Whether synth303 acts on a message (S303-1): note off and on, program change and
/// pitch bend; a control change of the controllers S303-6, S303-8,
/// S303-9, S303-11, S303-14 and S303-15 name; and never a pressure, a
/// system exclusive message or a data byte above 127.
#[must_use]
pub fn accepts(message: &Message<'_>) -> bool {
    let Message::Channel(message) = message else { return false };
    if message.status & STATUS_BIT == 0 || message.data1 > DATA_MAX || message.data2 > DATA_MAX {
        return false;
    }
    match message.status & KIND_MASK {
        status::NOTE_OFF | status::NOTE_ON | status::PROGRAM_CHANGE | status::PITCH_BEND => true,
        status::CONTROL_CHANGE => takes_controller(message.data1),
        _ => false,
    }
}

/// Whether a control change of `number` is one synth303 takes (S303-1).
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

/// A patch's 8 bytes (S303-19).
#[must_use]
pub const fn pack_patch(patch: &Patch) -> [u8; PATCH_BYTES] {
    patch.to_bytes()
}

/// The patch `bytes` hold, checked as the instrument checks it: exactly 8
/// bytes, each knob 0 to 127 and the WAVEFORM byte 0 or 1 (S303-19).
///
/// # Errors
///
/// [`PatchFault`] says which rule the bytes break.
pub fn check_patch(bytes: &[u8]) -> Result<Patch, PatchFault> {
    Patch::from_bytes(bytes)
}

/// Why bytes are not a synth303 bank (S303-21).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BankError {
    /// No patch, more than 128, or a length that is not whole patches:
    /// the length.
    Length(usize),
    /// The patch of this number is faulty.
    Patch(usize, PatchFault),
}

/// Writes a bank image of `patches` into `out`: 1 to 128 patches of 8
/// bytes back to back, patch k at byte `k × 8` (S303-21, MIDI-56 form 2),
/// and answers its length.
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
/// [`check_patch`] takes (S303-21, MIDI-53, MIDI-63).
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

/// The value a control change carries to set a patch's byte at `place`:
/// the byte for a knob, and for the WAVEFORM switch 0 for the sawtooth
/// and 127 for the square wave, the canonical values of its two bands
/// (S303-17).
#[must_use]
pub const fn canonical(place: usize, byte: u8) -> u8 {
    if place == super::patch::byte::WAVEFORM && byte != 0 { DATA_MAX } else { byte }
}

/// The 8 control changes a patch stands for, in its byte order, on
/// `channel` (S303-20): a patch sent as messages, all at one instant.
pub fn patch_messages(patch: &Patch, channel: u8) -> impl Iterator<Item = Message<'static>> {
    CONTROLLERS
        .into_iter()
        .zip(patch.to_bytes())
        .enumerate()
        .map(move |(place, (number, byte))| control(channel, number, canonical(place, byte)))
}

// Named by its path so that it is found both where this module is a file
// of its own and where the feature `interface` alone reads it through a
// path from the crate root (lib.rs).
#[path = "interface/parameters.rs"]
mod parameters;
pub use parameters::{PARAMETERS, default_value, parameter, set_parameter, setting_messages};
