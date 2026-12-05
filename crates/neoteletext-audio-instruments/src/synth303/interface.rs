//! What the server needs of synth303, with no synthesis: which messages it
//! takes, its patch's packer and check, its bank's builder and check, the
//! choice of a patch by program change, and the tracker that writes its
//! restatement (`neoteletext-common/docs/audio/synth303.md`, cited here
//! as "S303-n"; `server.md`, SRV-87, SRV-88).
//!
//! It is built with the crate's `interface` feature alone, which carries
//! no family's synthesis code, as well as with `synth303`; the receiver's
//! instrument (`synth303::midi`) uses the same tables, so that the
//! server's check is the receiver's own (MIDI-21).

use crate::midi::common::{Action, CENTS_PER_SEMITONE, Common, Config, PEDAL_DOWN, Selected, VOLUME_FULL};
use crate::midi::{
    Banks, ChannelMessage, DATA_MAX, KIND_MASK, MOST_BANK_BYTES, MOST_BANK_PATCHES, Message, NULL_PARAMETER,
    PITCH_BEND_CENTRE, RPN_PITCH_BEND_SENSITIVITY, STATUS_BIT, controller, status,
};

pub use super::patch::{
    CONTROLLERS, DEFAULT_BYTES, PATCH_BYTES, Patch, PatchFault, SLIDE_CONTROLLER, SWITCH_ON, Waveform, bank_patch,
    controlled, place,
};

/// How far a full pitch bend moves the pitch before any message sets it,
/// in cents (S303-6).
///
/// Source: own choice: the instrument has no bender. Two semitones is
/// what a receiver assumes before registered parameter 0 says otherwise.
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

/// Whether synth303 acts on a message, which the server checks every
/// event against (S303-1, SRV-24): note off and on, program change and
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

/// A patch's 8 bytes (S303-19), as the server writes it from named fields
/// (SRV-55).
#[must_use]
pub const fn pack_patch(patch: &Patch) -> [u8; PATCH_BYTES] {
    patch.to_bytes()
}

/// The patch `bytes` hold, checked as the receiver checks it: exactly 8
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

/// Checks a bank image as the receiver reads it, and answers how many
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
const fn canonical(place: usize, byte: u8) -> u8 {
    if place == super::patch::byte::WAVEFORM && byte != 0 { DATA_MAX } else { byte }
}

/// The 8 control changes a patch stands for, in its byte order, on
/// `channel` (S303-20): what the server writes for an inline patch, at one
/// tick of one block.
pub fn patch_messages(patch: &Patch, channel: u8) -> impl Iterator<Item = Message<'static>> {
    CONTROLLERS
        .into_iter()
        .zip(patch.to_bytes())
        .enumerate()
        .map(move |(place, (number, byte))| control(channel, number, canonical(place, byte)))
}

/// The channel synth303's restatement is written on: channel 1, which
/// every channel is to synth303 (S303-2, S303-22).
pub const RESTATEMENT_CHANNEL: u8 = 0;

/// How the patch was last set.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Base {
    /// Not since the sound began: program 0 of bank index 0 (MIDI-61).
    Start,
    /// By a program change: the program.
    Program(u8),
    /// Inline, as 8 control changes (S303-20).
    Inline(Patch),
}

/// synth303's state as the server writes it, and its restatement
/// (S303-22, MIDI-93 to MIDI-99, SRV-68, SRV-69). Every channel is one
/// state, as it is to the instrument (S303-2), and its size is fixed: the
/// patch's controls once each and the common layer's one channel
/// (MIDI-94).
#[derive(Clone, Debug)]
pub struct Tracker {
    base: Base,
    /// Every control of the patch moved since it was set: its byte, by
    /// its place in the patch.
    moved: [Option<u8>; PATCH_BYTES],
    /// The common layer as the instrument keeps it: the parameter
    /// selected, the bend and its range, volume, the pedal and the slide
    /// switch.
    common: Common,
}

impl Default for Tracker {
    fn default() -> Self {
        Self::new()
    }
}

impl Tracker {
    /// A synth303 as a sound starts it.
    #[must_use]
    pub fn new() -> Self {
        Self { base: Base::Start, moved: [None; PATCH_BYTES], common: Common::new(CONFIG) }
    }

    /// How the patch was last set.
    #[must_use]
    pub const fn base(&self) -> Base {
        self.base
    }

    /// The byte the control at `place` of the patch was last moved to
    /// since the patch was set; `None` where it has not moved, and for a
    /// place past the patch.
    #[must_use]
    pub fn moved(&self, place: usize) -> Option<u8> {
        self.moved.get(place).copied().flatten()
    }

    /// Takes one message the server wrote, in order, whatever its channel
    /// (S303-2). An inline patch's 8 control changes are given through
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
                    *moved = Some(controlled(place, value));
                }
            }
            _ => {}
        }
    }

    /// An inline patch was written (S303-20).
    pub fn inline_patch(&mut self, patch: &Patch) {
        self.base = Base::Inline(*patch);
        self.moved = [None; PATCH_BYTES];
    }

    /// The patch as it stands: the patch last set, a program's read from
    /// `banks` as the instrument reads it (S303-10), with every control
    /// moved since.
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

    /// Gives the restatement to `out`, in S303-22's order, on channel 1:
    /// (1) the program change, or the inline patch's 8 control changes;
    /// (2) every control of the patch moved since, in the patch's order;
    /// (3) the bend range where it is not 2 semitones, and the parameter
    /// selection where it is not what that leaves; (4) the pitch bend,
    /// controller 7, the sustain pedal and the slide switch where they
    /// are not as a sound starts with them.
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
        for (place, (number, moved)) in CONTROLLERS.into_iter().zip(&self.moved).enumerate() {
            if let Some(byte) = moved {
                out(control(channel, number, canonical(place, *byte)));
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
        if state.portamento {
            out(control(channel, SLIDE_CONTROLLER, DATA_MAX));
        }
    }
}

// The pedal and the slide switch are restated on with 127, which is down
// and on (MIDI-87, S303-14).
const _: () = assert!(DATA_MAX >= PEDAL_DOWN && DATA_MAX >= SWITCH_ON);
// The slide switch is the pedal the common layer keeps as portamento, on
// from the same value.
const _: () = assert!(SLIDE_CONTROLLER == controller::PORTAMENTO && SWITCH_ON == PEDAL_DOWN);

// Named by its path so that it is found both where this module is a file
// of its own and where the feature `interface` alone reads it through a
// path from the crate root (lib.rs).
#[path = "interface/parameters.rs"]
mod parameters;
pub use parameters::{PARAMETERS, read_parameter};
