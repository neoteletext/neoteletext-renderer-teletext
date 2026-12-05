//! synth808 as the receiver plays it (MIDI-10, [`crate::midi::Instrument`]):
//! the common layer ([`crate::midi::common`]) settles what every
//! synthesizer shares, and synth808's own messages go to its circuits.
//!
//! Every channel is the one instrument: each message is taken as if on
//! channel 0. A program change sets the panel from patch `program` of bank
//! index 0, 22 bytes a patch ([`super::patch`]); registered parameter 0
//! sets the pitch bend's range, which nothing of the instrument uses;
//! everything synth808 does not take is passed over and counted.

use crate::midi::common::{Action, Common, Selected};
use crate::midi::{
    Banks, ChannelMessage, Instrument, Message, Meter, Outcome, RPN_PITCH_BEND_SENSITIVITY, controller, status,
};

use super::Synth808;
use super::interface::CONFIG;
use super::patch::{self, bank_patch, drum_of_key};

/// synth808 as the receiver plays it.
#[derive(Clone, Debug)]
pub struct Midi {
    synth808: Synth808,
    common: Common,
}

impl Midi {
    /// `synth808`, behind a fresh common layer.
    #[must_use]
    pub fn new(synth808: Synth808) -> Self {
        Self { synth808, common: Common::new(CONFIG) }
    }

    /// The instrument.
    #[must_use]
    pub const fn synth808(&self) -> &Synth808 {
        &self.synth808
    }

    /// The common layer's state; its channel 0 is synth808's.
    #[must_use]
    pub const fn common(&self) -> &Common {
        &self.common
    }

    fn control(&mut self, number: u8, value: u8) {
        self.synth808.event(status::CONTROL_CHANGE, number, value);
    }
}

impl Instrument for Midi {
    fn start(&mut self, banks: &Banks<'_>) -> Outcome {
        let (patch, outcome) = bank_patch(banks, 0);
        self.synth808.set_patch(&patch);
        // A bank that lacks program 0 leaves the default, which is no
        // fault of a message (MIDI-61).
        if outcome == Outcome::PassedOver { Outcome::Applied } else { outcome }
    }

    fn midi(&mut self, message: &Message<'_>, banks: &Banks<'_>) -> Outcome {
        // synth808 takes no system exclusive.
        let Message::Channel(message) = message else { return Outcome::PassedOver };
        let message = ChannelMessage::new(message.kind(), 0, message.data1, message.data2);
        // A note of a key the drum map does not name is passed over, on
        // or off.
        if matches!(message.kind(), status::NOTE_ON | status::NOTE_OFF) && drum_of_key(message.data1).is_none() {
            return Outcome::PassedOver;
        }
        // A data entry to no parameter changes nothing and is counted;
        // the common layer answers it as nothing.
        let data_entry = message.kind() == status::CONTROL_CHANGE
            && matches!(
                message.data1,
                controller::DATA_ENTRY
                    | controller::DATA_ENTRY_FINE
                    | controller::DATA_INCREMENT
                    | controller::DATA_DECREMENT
            );
        let to_bend_range = self.common.channel(0).selected == Selected::Registered(RPN_PITCH_BEND_SENSITIVITY);
        if data_entry && !to_bend_range {
            let _ = self.common.take(message);
            return Outcome::PassedOver;
        }
        let taken = self.common.take(message);
        match taken.action {
            // The voices are struck and die away by themselves: a note
            // off, the pedal, all notes off and the bend change nothing
            // they have.
            Action::None
            | Action::NoteOff { .. }
            | Action::Sustain { .. }
            | Action::AllNotesOff
            | Action::PitchBend { .. }
            | Action::BendRange { .. } => {}
            Action::NoteOn { key, velocity } => self.synth808.event(status::NOTE_ON, key, velocity),
            Action::AllSoundOff => self.control(controller::ALL_SOUND_OFF, 0),
            Action::ResetAllControllers => self.control(controller::RESET_ALL_CONTROLLERS, 0),
            Action::Volume { value } => self.control(controller::VOLUME, value),
            Action::ProgramChange { program, .. } => {
                let (patch, outcome) = bank_patch(banks, program);
                self.synth808.set_patch(&patch);
                return outcome;
            }
            Action::Control { controller: number, value } if patch::place(number).is_some() => {
                self.control(number, value);
            }
            Action::PassedOver
            | Action::ChannelPressure { .. }
            | Action::KeyPressure { .. }
            | Action::Control { .. }
            | Action::Registered { .. }
            | Action::NonRegistered { .. } => return Outcome::PassedOver,
        }
        Outcome::Applied
    }

    fn lost(&mut self) {
        // No parameter selected and the pedal up; the voices ring on, as
        // a struck drum does whatever comes after it.
        self.common.lost();
    }

    fn render(&mut self, out: &mut [i16]) {
        self.synth808.render(out);
    }

    /// Every channel is the one instrument.
    fn meter(&self, _part: u8) -> Meter {
        self.synth808.meter()
    }
}
