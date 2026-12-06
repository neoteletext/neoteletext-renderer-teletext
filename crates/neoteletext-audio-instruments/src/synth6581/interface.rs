//! synth6581's and synth8580's adopted interface, ASID: the devices'
//! core's (`neoteletext_audio_devices::synth6581::interface`: the reading and
//! writing of register writes carried in system exclusive messages, the
//! patch's packer and check), and beside it what the audio profile adds:
//! the bound of a block ([`BlockBudget`], S6581-42), the tracker that
//! writes a live sound's restatement (S6581-47; `server.md`, SRV-68,
//! SRV-69) and the reader of its fields for a page's rules (RULE-29).

use crate::midi::{DATA_MAX, MOST_QUANTITY_BYTES, Message};

pub use neoteletext_audio_devices::synth6581::interface::*;

/// The most register data messages a block holds (S6581-42, DEC-6465
/// answer to the family's open question 5): one update a millisecond, the
/// highest speed command 0x31 names, 16 a frame at 50 frames a second, with
/// a quarter more.
pub const MOST_REGISTER_DATA_A_BLOCK: usize = 20;
/// The most start messages a block holds, and the most stop messages
/// (S6581-42).
pub const MOST_STARTS_A_BLOCK: usize = 1;

/// The block-form bytes of a message of `midi_form` bytes, with the longest
/// delta time: the delta, `0xF0`, a one-byte length and the bytes after
/// `0xF0` (S6581-6).
const fn longest_event(midi_form: usize) -> usize {
    MOST_QUANTITY_BYTES.saturating_add(1).saturating_add(midi_form)
}
/// The most bytes a block of this family needs: 874 (S6581-43), 20 register
/// data messages of all 28 IDs and one start and one stop message, each at
/// the longest delta time.
pub const MOST_BLOCK_BYTES: usize = MOST_REGISTER_DATA_A_BLOCK * longest_event(MOST_MESSAGE_BYTES)
    + 2 * MOST_STARTS_A_BLOCK * longest_event(START_STOP_BYTES);
const _: () = assert!(MOST_BLOCK_BYTES == 874);
// Within the architecture's bound for every event codec (MIDI-30), and every
// message's length after 0xF0 is one byte of variable-length quantity
// (S6581-6: "at most 39 and so is one byte").
const _: () = assert!(MOST_BLOCK_BYTES <= crate::midi::MOST_BLOCK_BYTES);
const _: () = assert!(MOST_MESSAGE_BYTES - 1 <= DATA_MAX as usize);

/// What a block may still hold: the receiver applies, and the server
/// writes, at most [`MOST_REGISTER_DATA_A_BLOCK`] register data messages
/// and one start and one stop message a block (S6581-42).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct BlockBudget {
    register_data: usize,
    starts: usize,
    stops: usize,
}

impl BlockBudget {
    /// An empty block's.
    #[must_use]
    pub const fn new() -> Self {
        Self { register_data: 0, starts: 0, stops: 0 }
    }

    /// Takes `message` into the block if it fits there, answering whether
    /// it did; one that does not is passed over and counted by the
    /// receiver, and refused by the server with `block_full`.
    pub fn admit(&mut self, message: &Asid) -> bool {
        let (count, most) = match message {
            Asid::Start => (&mut self.starts, MOST_STARTS_A_BLOCK),
            Asid::Stop => (&mut self.stops, MOST_STARTS_A_BLOCK),
            Asid::RegisterData(_) => (&mut self.register_data, MOST_REGISTER_DATA_A_BLOCK),
        };
        if *count >= most {
            return false;
        }
        *count = count.saturating_add(1);
        true
    }

    /// Register data messages taken so far.
    #[must_use]
    pub const fn register_data(&self) -> usize {
        self.register_data
    }
}

/// The registers of a sound as its sender writes them, for the server
/// (MIDI-94, S6581-46, SRV-68): it is given every message written, in
/// order, and gives the family's restatement, a full register update of
/// the values the 25 registers hold (MIDI-93).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Tracker {
    /// By address.
    registers: [u8; REGISTERS],
    opened: bool,
}

impl Tracker {
    /// A sound's before its first message: every register zero, as a chip
    /// is at the start of a sound (S6581-36).
    #[must_use]
    pub const fn new() -> Self {
        Self { registers: [0; REGISTERS], opened: false }
    }

    /// Takes one message written into the sound.
    pub fn take(&mut self, message: &Asid) {
        if let Asid::RegisterData(data) = message {
            if data.is_full_update() {
                self.opened = true;
            }
            for (address, value) in data.writes() {
                if let Some(place) = self.registers.get_mut(usize::from(address)) {
                    *place = value;
                }
            }
        }
    }

    /// Whether a full register update has been taken, which a sound's first
    /// update must be (S6581-45, S6581-46).
    #[must_use]
    pub const fn opened(&self) -> bool {
        self.opened
    }

    /// The registers, by address.
    #[must_use]
    pub const fn registers(&self) -> &[u8; REGISTERS] {
        &self.registers
    }

    /// The restatement: a full register update of every register's present
    /// value (S6581-46), which changes nothing in a receiver that missed
    /// nothing (S6581-47).
    #[must_use]
    pub fn restatement(&self) -> RegisterData {
        let mut values = [0; FULL_UPDATE_IDS];
        for (value, &address) in values.iter_mut().zip(&ADDRESS_OF_ID) {
            *value = self.registers.get(usize::from(address)).copied().unwrap_or(0);
        }
        RegisterData::full(&values)
    }

    /// Gives the restatement to `out` as the message a block carries,
    /// every byte after `0xF0` (SRV-69).
    pub fn restate(&self, out: &mut dyn FnMut(Message<'_>)) {
        let mut message = [0; MOST_MESSAGE_BYTES];
        let length = self.restatement().write_midi(&mut message);
        if let Some(after_start) = message.get(1..length) {
            out(Message::SystemExclusive(after_start));
        }
    }
}

/// The present value of field `number`: the last byte written to the
/// register its identifier names, 0 before any; `None` for a number past
/// the table.
#[must_use]
pub fn read_parameter(tracker: &Tracker, number: u16) -> Option<i32> {
    let address = ADDRESS_OF_ID.get(usize::from(number))?;
    tracker.registers().get(usize::from(*address)).map(|&value| i32::from(value))
}

#[cfg(test)]
#[path = "interface/tests.rs"]
mod tests;
