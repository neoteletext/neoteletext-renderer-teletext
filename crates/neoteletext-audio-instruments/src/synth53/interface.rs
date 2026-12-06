//! What the server needs of synth53, synth52 and synth51, with no
//! synthesis: the devices' core's interface
//! (`neoteletext_audio_devices::synth53::interface`: the programs, their dumps and
//! banks, which messages the family takes, its settings, and the part as
//! the instrument plays it), and beside it the tracker that adds the
//! program last chosen and writes the part's restatement (S53-46; MIDI-93
//! to MIDI-98; `server.md`, SRV-68, SRV-69), and the reader of its fields
//! for a page's rules (RULE-29).

use crate::midi::common::{CENTS_PER_SEMITONE, PEDAL_DOWN, VOLUME_FULL};
use crate::midi::{Banks, ChannelMessage, DATA_MAX, Message, Outcome, PITCH_BEND_CENTRE, controller, status};

pub use neoteletext_audio_devices::synth53::interface::*;

/// The program a program change chose, and in which group, for the
/// restatement: it is restated by its program change while the edit
/// buffer still holds it (S53-46).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Chosen {
    group: u8,
    number: u8,
    program: Program,
}

/// The value of controller 32 that chooses a group: 1 to 10 for groups 0
/// to 9 (S53-13).
const fn bank_select_of(group: u8) -> u8 {
    group.saturating_add(1)
}

/// The value of controller 64 that a restatement writes for a pedal down.
const PEDAL_DOWN_VALUE: u8 = DATA_MAX;
const _: () = assert!(PEDAL_DOWN_VALUE >= PEDAL_DOWN);

/// The family's one part as the server keeps it (MIDI-94; S53-3: every
/// channel addresses it): the part as the instrument plays it, and the
/// program last chosen by a program change, from which the restatement is
/// written ([`Tracker::restate`]).
#[derive(Clone, Debug)]
pub struct Tracker {
    part: Part,
    chosen: Option<Chosen>,
}

impl Tracker {
    /// A part as a sound starts it, before [`Tracker::start`].
    #[must_use]
    pub fn new(variant: Variant) -> Self {
        Self { part: Part::new(variant), chosen: None }
    }

    /// The part as the instrument plays it.
    #[must_use]
    pub const fn part(&self) -> &Part {
        &self.part
    }

    /// The sound's start (S53-18, MIDI-61): the edit buffer holds program
    /// 0 of bank index 0, or the default program.
    pub fn start(&mut self, banks: &Banks<'_>) -> Outcome {
        self.chosen = None;
        self.part.start(banks)
    }

    /// Input was lost (MIDI-102).
    pub fn lost(&mut self) {
        self.part.lost();
    }

    /// Takes one message as the instrument takes it, and keeps the program
    /// a program change chose; an edit buffer dump chooses none.
    pub fn take(&mut self, message: &Message<'_>, banks: &Banks<'_>) -> Change {
        let change = self.part.take(message, banks);
        if let Change::Program { .. } = change {
            self.chosen = match message {
                Message::Channel(message) if message.kind() == status::PROGRAM_CHANGE => {
                    Some(Chosen { group: self.part.group(), number: message.data1, program: *self.part.program() })
                }
                _ => None,
            };
        }
        change
    }

    /// Gives the part's restatement to `out` on `channel`, in S53-46's
    /// order, to be written at one tick of one block (MIDI-93 to MIDI-98):
    /// controller 32 for the present group; the program change that chose
    /// the edit buffer, where it still is that program and the group is the
    /// one it was chosen in, and otherwise an edit buffer dump of it; the
    /// range by registered parameter 0 where it is not the default; then
    /// the pitch bend, controllers 7, 1, 64 and 74 where each is not at its
    /// value at a sound's start.
    pub fn restate(&self, channel: u8, out: &mut dyn FnMut(Message<'_>)) {
        let channel = channel & crate::midi::CHANNEL_MASK;
        let cc = |out: &mut dyn FnMut(Message<'_>), number: u8, value: u8| {
            out(Message::Channel(ChannelMessage::new(status::CONTROL_CHANGE, channel, number, value)));
        };
        cc(out, controller::BANK_SELECT_FINE, bank_select_of(self.part.group()));
        match self.chosen {
            Some(chosen) if chosen.group == self.part.group() && chosen.program == *self.part.program() => {
                out(Message::Channel(ChannelMessage::new(status::PROGRAM_CHANGE, channel, chosen.number, 0)));
            }
            _ => {
                let dump = edit_buffer_dump(self.part.program());
                out(Message::SystemExclusive(dump.get(1..).unwrap_or(&[])));
            }
        }
        if self.part.bend_range_cents() != DEFAULT_BEND_RANGE_CENTS {
            let semitones = self.part.bend_range_cents() / CENTS_PER_SEMITONE;
            let cents = self.part.bend_range_cents() % CENTS_PER_SEMITONE;
            let byte = |value: u16| u8::try_from(value).unwrap_or(DATA_MAX);
            cc(out, controller::RPN_COARSE, 0);
            cc(out, controller::RPN_FINE, 0);
            cc(out, controller::DATA_ENTRY, byte(semitones));
            cc(out, controller::DATA_ENTRY_FINE, byte(cents));
        }
        if self.part.bend() != PITCH_BEND_CENTRE {
            let seven = u16::from(DATA_MAX);
            let low = u8::try_from(self.part.bend() & seven).unwrap_or(0);
            let high = u8::try_from((self.part.bend() >> 7) & seven).unwrap_or(0);
            out(Message::Channel(ChannelMessage::new(status::PITCH_BEND, channel, low, high)));
        }
        if self.part.volume() != VOLUME_FULL {
            cc(out, controller::VOLUME, self.part.volume());
        }
        if self.part.modulation() != 0 {
            cc(out, controller::MODULATION, self.part.modulation());
        }
        if self.part.sustain() {
            cc(out, controller::SUSTAIN, PEDAL_DOWN_VALUE);
        }
        if self.part.brightness() != 0 {
            cc(out, BRIGHTNESS, self.part.brightness());
        }
    }
}

/// The present value of field `number` (RULE-29): the edit buffer's. Every
/// channel is the one part (S53-3). `None` for a number past the table.
#[must_use]
pub fn read_parameter(tracker: &Tracker, number: u16) -> Option<i32> {
    parameter(tracker.part().program(), number)
}

#[cfg(test)]
#[path = "interface/tests.rs"]
mod tests;
