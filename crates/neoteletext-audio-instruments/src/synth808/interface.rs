//! What the server needs of synth808, with no synthesis: which messages it
//! takes, its patch's packer and check, its bank's builder and check, the
//! choice of a patch by program change, and the tracker that writes its
//! restatement (`server.md`, SRV-87, SRV-88).
//!
//! It is built with the crate's `interface` feature alone, which carries
//! no family's synthesis code, as well as with `synth808`; the receiver's
//! instrument (`synth808::midi`) uses the same tables, so that the
//! server's check is the receiver's own (MIDI-21).

use crate::midi::common::{Action, CENTS_PER_SEMITONE, Common, Config, PEDAL_DOWN, Selected, VOLUME_FULL};
use crate::midi::{
    Banks, ChannelMessage, DATA_MAX, KIND_MASK, MOST_BANK_BYTES, MOST_BANK_PATCHES, Message, NULL_PARAMETER,
    PITCH_BEND_CENTRE, RPN_PITCH_BEND_SENSITIVITY, STATUS_BIT, controller, status,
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
/// Source: own choice: two semitones, what a receiver assumes before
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

/// Whether synth808 acts on a message, which the server checks every event
/// against (SRV-24): a note off or on of a key of the drum map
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

/// A patch's 22 bytes, as the server writes it from named fields (SRV-55).
#[must_use]
pub const fn pack_patch(patch: &Patch) -> [u8; PATCH_BYTES] {
    patch.to_bytes()
}

/// The patch `bytes` hold, checked as the receiver checks it: exactly 22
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

/// Checks a bank image as the receiver reads it, and answers how many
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
/// `channel`: what the server writes for an inline patch, at one tick of
/// one block.
pub fn patch_messages(patch: &Patch, channel: u8) -> impl Iterator<Item = Message<'static>> {
    CONTROLLERS.into_iter().zip(patch.to_bytes()).map(move |(number, byte)| control(channel, number, byte))
}

/// The channel synth808's restatement is written on: channel 1, which
/// every channel is to synth808.
pub const RESTATEMENT_CHANNEL: u8 = 0;

/// How the patch was last set.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Base {
    /// Not since the sound began: program 0 of bank index 0 (MIDI-61).
    Start,
    /// By a program change: the program.
    Program(u8),
    /// Inline, as 22 control changes.
    Inline(Patch),
}

/// synth808's state as the server writes it, and its restatement
/// (MIDI-93 to MIDI-99, SRV-68, SRV-69). Every channel is one state, as it
/// is to the instrument, and its size is fixed: the patch's knobs once
/// each and the common layer's one channel (MIDI-94).
///
/// The voices are struck and die away by themselves, so no note is
/// restated: a sound restated mid-way sounds from its next note.
#[derive(Clone, Debug)]
pub struct Tracker {
    base: Base,
    /// Every knob of the patch moved since it was set: its byte, by its
    /// place in the patch.
    moved: [Option<u8>; PATCH_BYTES],
    /// The common layer as the instrument keeps it: the parameter
    /// selected, the bend and its range, volume and the pedal.
    common: Common,
}

impl Default for Tracker {
    fn default() -> Self {
        Self::new()
    }
}

impl Tracker {
    /// A synth808 as a sound starts it.
    #[must_use]
    pub fn new() -> Self {
        Self { base: Base::Start, moved: [None; PATCH_BYTES], common: Common::new(CONFIG) }
    }

    /// How the patch was last set.
    #[must_use]
    pub const fn base(&self) -> Base {
        self.base
    }

    /// The byte the knob at `place` of the patch was last moved to since
    /// the patch was set; `None` where it has not moved, and for a place
    /// past the patch.
    #[must_use]
    pub fn moved(&self, place: usize) -> Option<u8> {
        self.moved.get(place).copied().flatten()
    }

    /// Takes one message the server wrote, in order, whatever its channel.
    /// An inline patch's 22 control changes are given through
    /// [`Tracker::inline_patch`] instead (taken one by one they leave the
    /// same state, restated by controller rather than as the patch).
    pub fn take(&mut self, message: &Message<'_>) {
        let Message::Channel(message) = message else { return };
        let message = ChannelMessage { status: message.status & KIND_MASK, ..*message };
        match self.common.take(message).action {
            Action::ProgramChange { program, .. } => {
                self.base = Base::Program(program);
                self.moved = [None; PATCH_BYTES];
            }
            Action::Control { controller: number, value } => {
                if let Some(place) = place(number)
                    && let Some(moved) = self.moved.get_mut(place)
                {
                    *moved = Some(value.min(DATA_MAX));
                }
            }
            _ => {}
        }
    }

    /// An inline patch was written.
    pub fn inline_patch(&mut self, patch: &Patch) {
        self.base = Base::Inline(*patch);
        self.moved = [None; PATCH_BYTES];
    }

    /// The patch as it stands: the patch last set, a program's read from
    /// `banks` as the instrument reads it, with every knob moved since.
    #[must_use]
    pub fn patch(&self, banks: &Banks<'_>) -> Patch {
        let set = match self.base {
            Base::Start => bank_patch(banks, 0).0,
            Base::Program(program) => bank_patch(banks, program).0,
            Base::Inline(patch) => patch,
        };
        let mut bytes = set.to_bytes();
        for (byte, moved) in bytes.iter_mut().zip(&self.moved) {
            if let Some(moved) = moved {
                *byte = *moved;
            }
        }
        Patch::from_bytes(&bytes).unwrap_or(set)
    }

    /// Gives the restatement to `out`, on channel 1: (1) the program
    /// change, or the inline patch's 22 control changes; (2) every knob of
    /// the patch moved since, in the patch's order; (3) the bend range
    /// where it is not 2 semitones, and the parameter selection where it
    /// is not what that leaves; (4) the pitch bend, controller 7 and the
    /// sustain pedal where they are not as a sound starts with them.
    pub fn restate(&self, out: &mut dyn FnMut(Message<'_>)) {
        let channel = RESTATEMENT_CHANNEL;
        let state = *self.common.channel(channel);
        // (1)
        match self.base {
            Base::Start => {}
            Base::Program(program) => {
                out(Message::Channel(ChannelMessage::new(status::PROGRAM_CHANGE, channel, program, 0)));
            }
            Base::Inline(patch) => patch_messages(&patch, channel).for_each(&mut *out),
        }
        // (2)
        for (number, moved) in CONTROLLERS.into_iter().zip(&self.moved) {
            if let Some(byte) = moved {
                out(control(channel, number, *byte));
            }
        }
        // (3)
        let mut selected_now = Selected::None;
        if state.bend_range_cents != BEND_RANGE_CENTS {
            let semitones = state.bend_range_cents / CENTS_PER_SEMITONE;
            let cents = state.bend_range_cents % CENTS_PER_SEMITONE;
            out(control(channel, controller::RPN_COARSE, 0));
            out(control(channel, controller::RPN_FINE, 0));
            out(control(channel, controller::DATA_ENTRY, u8::try_from(semitones).unwrap_or(DATA_MAX)));
            out(control(channel, controller::DATA_ENTRY_FINE, u8::try_from(cents).unwrap_or(0)));
            selected_now = Selected::Registered(RPN_PITCH_BEND_SENSITIVITY);
        }
        if state.selected != selected_now {
            let seven = u16::from(DATA_MAX);
            let byte = |number: u16, shift: u32| u8::try_from((number >> shift) & seven).unwrap_or(DATA_MAX);
            let (coarse, fine, number) = match state.selected {
                Selected::NonRegistered(number) => (controller::NRPN_COARSE, controller::NRPN_FINE, number),
                Selected::Registered(number) => (controller::RPN_COARSE, controller::RPN_FINE, number),
                Selected::None => (controller::RPN_COARSE, controller::RPN_FINE, NULL_PARAMETER),
            };
            out(control(channel, coarse, byte(number, 7)));
            out(control(channel, fine, byte(number, 0)));
        }
        // (4)
        if state.bend != PITCH_BEND_CENTRE {
            let seven = u16::from(DATA_MAX);
            let low = u8::try_from(state.bend & seven).unwrap_or(0);
            let high = u8::try_from((state.bend >> 7) & seven).unwrap_or(0);
            out(Message::Channel(ChannelMessage::new(status::PITCH_BEND, channel, low, high)));
        }
        if state.volume != VOLUME_FULL {
            out(control(channel, controller::VOLUME, state.volume));
        }
        if state.sustain {
            out(control(channel, controller::SUSTAIN, DATA_MAX));
        }
    }
}

// The pedal is restated down with 127 (MIDI-87).
const _: () = assert!(DATA_MAX >= PEDAL_DOWN);
// No knob's controller is one the common layer acts on.
#[allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "worked out by the compiler: a fault here stops the build, and no program"
)]
const _: () = {
    let mut index = 0;
    while index < CONTROLLERS.len() {
        let number = CONTROLLERS[index];
        assert!(
            number != controller::MODULATION
                && number != controller::VOLUME
                && number != controller::SUSTAIN
                && (number < controller::DATA_INCREMENT || number > controller::RPN_COARSE)
                && number < controller::ALL_SOUND_OFF
                && number != controller::DATA_ENTRY
                && number != controller::DATA_ENTRY_FINE
                && number != controller::BANK_SELECT
                && number != controller::BANK_SELECT_FINE
        );
        index += 1;
    }
};

// Named by its path so that it is found both where this module is a file
// of its own and where the feature `interface` alone reads it.
#[path = "interface/parameters.rs"]
mod parameters;
pub use parameters::{PARAMETERS, read_parameter};
