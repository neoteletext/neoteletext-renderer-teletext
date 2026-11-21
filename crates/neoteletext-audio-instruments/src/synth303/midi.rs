//! synth303 as the receiver plays it (MIDI-10, [`crate::midi::Instrument`]):
//! the common layer ([`crate::midi::common`]) settles what every
//! synthesizer shares, and synth303's own messages go to its voice.
//!
//! Every channel is the one panel: each message is taken as if on channel
//! 0. A program change sets the panel from patch `program` of bank index
//! 0, eight bytes a patch ([`super::patch`]); registered parameter 0 sets
//! the pitch bend's range; everything synth303 does not take is passed
//! over and counted.

use crate::midi::common::{Action, Common, Config, Selected};
use crate::midi::{
    Banks, ChannelMessage, Instrument, Message, Meter, Outcome, RPN_PITCH_BEND_SENSITIVITY, controller, status,
};

use super::patch::{self, bank_patch};
use super::{Synth303, law};

/// synth303's figures for the common layer: no bank select (one bank,
/// reached by program changes), and controllers 99 and 98 select a
/// non-registered parameter, to which data entry then changes nothing.
pub const COMMON: Config = Config {
    bend_range_cents: law::BEND_CENTS,
    most_bend_range_cents: law::MOST_BEND_CENTS,
    bank_select: false,
    non_registered: true,
};

/// A switch pedal's value to the voice: down or up.
const fn pedal(down: bool) -> u8 {
    if down { crate::midi::DATA_MAX } else { 0 }
}

/// synth303 as the receiver plays it.
#[derive(Clone, Debug)]
pub struct Midi {
    synth303: Synth303,
    common: Common,
}

impl Midi {
    /// `synth303`, behind a fresh common layer.
    #[must_use]
    pub fn new(synth303: Synth303) -> Self {
        Self { synth303, common: Common::new(COMMON) }
    }

    /// The instrument.
    #[must_use]
    pub const fn synth303(&self) -> &Synth303 {
        &self.synth303
    }

    /// The common layer's state; its channel 0 is synth303's.
    #[must_use]
    pub const fn common(&self) -> &Common {
        &self.common
    }

    fn control(&mut self, number: u8, value: u8) {
        self.synth303.event(status::CONTROL_CHANGE, number, value);
    }
}

impl Instrument for Midi {
    fn start(&mut self, banks: &Banks<'_>) -> Outcome {
        let (patch, outcome) = bank_patch(banks, 0);
        self.synth303.set_patch(&patch);
        // A bank that lacks program 0 leaves the default, which is no
        // fault of a message (MIDI-61).
        if outcome == Outcome::PassedOver { Outcome::Applied } else { outcome }
    }

    fn midi(&mut self, message: &Message<'_>, banks: &Banks<'_>) -> Outcome {
        // synth303 takes no system exclusive.
        let Message::Channel(message) = message else { return Outcome::PassedOver };
        let message = ChannelMessage::new(message.kind(), 0, message.data1, message.data2);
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
            Action::None => {}
            Action::NoteOn { key, velocity } => self.synth303.event(status::NOTE_ON, key, velocity),
            Action::NoteOff { key, velocity } => self.synth303.event(status::NOTE_OFF, key, velocity),
            Action::Sustain { down } => self.control(controller::SUSTAIN, pedal(down)),
            Action::AllNotesOff => self.control(controller::ALL_NOTES_OFF, 0),
            Action::AllSoundOff => self.control(controller::ALL_SOUND_OFF, 0),
            Action::ResetAllControllers => self.control(controller::RESET_ALL_CONTROLLERS, 0),
            Action::PitchBend { .. } => {
                self.synth303.event(message.status, message.data1, message.data2);
            }
            Action::BendRange { cents } => self.synth303.set_bend_range_cents(cents),
            Action::Volume { value } => self.control(controller::VOLUME, value),
            Action::ProgramChange { program, .. } => {
                let (patch, outcome) = bank_patch(banks, program);
                self.synth303.set_patch(&patch);
                return outcome;
            }
            Action::Control { controller: number, value }
                if number == patch::SLIDE_CONTROLLER || patch::place(number).is_some() =>
            {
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
        // The note released, the pedal lifted, no parameter selected; the
        // panel, the bend, its range and the volume stay.
        self.common.lost();
        self.synth303.release_all();
    }

    fn render(&mut self, out: &mut [i16]) {
        self.synth303.render(out);
    }

    /// Every channel is the one panel.
    fn meter(&self, _part: u8) -> Meter {
        self.synth303.meter()
    }
}
