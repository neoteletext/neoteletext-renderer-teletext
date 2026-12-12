//! What the server needs of synth80, with no synthesis: the devices'
//! core's interface (`neoteletext_audio_devices::synth80::interface`: which
//! messages it takes, its patch's packer and check, its bank's builder and
//! check, the choice of a patch by bank select and program change, its
//! settings), and beside it the tracker that writes its restatement
//! (`neoteletext-common/docs/audio/server.md`, SRV-68, SRV-69; S80-46) and
//! the reader of its fields for a page's rules (RULE-29).

use crate::midi::common::{Common, PEDAL_DOWN, Selected, VOLUME_FULL};
use crate::midi::{
    Banks, ChannelMessage, DATA_MAX, KIND_MASK, Message, PITCH_BEND_CENTRE, RPN_PITCH_BEND_SENSITIVITY, controller,
    status,
};

pub use neoteletext_audio_devices::synth80::interface::*;

/// A control change on `channel`.
const fn control(channel: u8, number: u8, value: u8) -> Message<'static> {
    Message::Channel(ChannelMessage::new(status::CONTROL_CHANGE, channel, number, value))
}

/// The channel synth80's restatement is written on: channel 1, which every
/// channel is to synth80 (S80-2, S80-46).
pub const RESTATEMENT_CHANNEL: u8 = 0;

/// How the patch was last set.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Base {
    /// Not since the sound began: program 0 of bank index 0 (MIDI-61).
    Start,
    /// By a program change, with controller 0's value then in force.
    Program {
        /// Controller 0's value at the program change.
        bank: u8,
        /// The program.
        program: u8,
    },
    /// Inline, as 85 control changes (S80-40).
    Inline(Patch),
}

/// Controllers 0 to 127.
const CONTROLLERS: usize = 128;

/// synth80's state as the server writes it, and its restatement (S80-46,
/// MIDI-93 to MIDI-99, SRV-68, SRV-69). Every channel is one state, as it
/// is to the instrument (S80-2), and its size is fixed: the patch's
/// controllers once each and the common layer's one channel (MIDI-94).
#[derive(Clone, Debug)]
pub struct Tracker {
    base: Base,
    /// Every control of the patch moved since it was set, by controller.
    moved: [Option<u8>; CONTROLLERS],
    /// The common layer as the instrument keeps it: bank select, the
    /// parameter selected, the bend and its range, the pressure, volume,
    /// the wheel and the pedal.
    common: Common,
    /// Coarse and fine pitch (S80-47).
    tuning: [u8; 2],
}

impl Default for Tracker {
    fn default() -> Self {
        Self::new()
    }
}

impl Tracker {
    /// A synth80 as a sound starts it.
    #[must_use]
    pub fn new() -> Self {
        Self { base: Base::Start, moved: [None; CONTROLLERS], common: Common::new(CONFIG), tuning: [TUNING_CENTRE; 2] }
    }

    /// How the patch was last set.
    #[must_use]
    pub const fn base(&self) -> Base {
        self.base
    }

    /// The value controller `controller` of the patch was last moved to
    /// since the patch was set; `None` where it has not moved.
    #[must_use]
    pub fn moved(&self, controller: u8) -> Option<u8> {
        self.moved.get(usize::from(controller)).copied().flatten()
    }

    /// Takes one message the server wrote, in order. An inline patch's 85
    /// control changes are given through [`Tracker::inline_patch`] instead
    /// (taken one by one they leave the same state, restated by
    /// controller rather than as the patch).
    pub fn take(&mut self, message: &Message<'_>) {
        let Message::Channel(message) = message else { return };
        let message = ChannelMessage { status: message.status & KIND_MASK, ..*message };
        if message.kind() == status::CONTROL_CHANGE && message.data1 == controller::BANK_SELECT_FINE {
            return;
        }
        let taken = self.common.take(message);
        match taken.action {
            crate::midi::common::Action::ProgramChange { program, bank_coarse, .. } => {
                self.base = Base::Program { bank: bank_coarse, program };
                self.moved = [None; CONTROLLERS];
            }
            crate::midi::common::Action::Control { controller: number, value } => match number {
                COARSE_PITCH | FINE_PITCH => {
                    if let Some(tuning) = self.tuning.get_mut(usize::from(number == FINE_PITCH)) {
                        *tuning = value;
                    }
                }
                _ if place_of(number).is_some() => {
                    if let Some(place) = self.moved.get_mut(usize::from(number)) {
                        *place = Some(value);
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }

    /// An inline patch was written (S80-40).
    pub fn inline_patch(&mut self, patch: &Patch) {
        self.base = Base::Inline(*patch);
        self.moved = [None; CONTROLLERS];
    }

    /// Gives the restatement to `out`, in S80-46's order, on channel 1:
    /// (1) the bank select and program change, or the inline patch's 85
    /// control changes; (2) every control of the patch moved since, by
    /// controller number; (3) the bend range where it is not 3
    /// semitones; (4) the pitch bend, channel pressure, controllers 7, 1
    /// and 64 where they are not as reset all controllers leaves them; (5)
    /// controllers 93 and 94 where they are not at 64.
    ///
    /// Beyond S80-46's list, so that the state restated is the state held
    /// (MIDI-93): controller 0 again after the program change where it has
    /// changed since, which only the next program change reads (S80-36);
    /// and the registered or non-registered parameter selection where it
    /// is not none, after the bend range.
    pub fn restate(&self, out: &mut dyn FnMut(Message<'_>)) {
        let channel = RESTATEMENT_CHANNEL;
        let state = *self.common.channel(channel);
        // (1)
        let bank_after = match self.base {
            Base::Start => 0,
            Base::Program { bank, program } => {
                out(control(channel, controller::BANK_SELECT, bank));
                out(Message::Channel(ChannelMessage::new(status::PROGRAM_CHANGE, channel, program, 0)));
                bank
            }
            Base::Inline(patch) => {
                patch_messages(&patch, channel).for_each(&mut *out);
                0
            }
        };
        if state.bank_coarse != bank_after {
            out(control(channel, controller::BANK_SELECT, state.bank_coarse));
        }
        // (2)
        for (number, value) in (0..=DATA_MAX).zip(&self.moved) {
            if let Some(value) = value {
                out(control(channel, number, *value));
            }
        }
        // (3)
        let mut selected_now = Selected::None;
        if state.bend_range_cents != BEND_RANGE_CENTS {
            let semitones = state.bend_range_cents / crate::midi::common::CENTS_PER_SEMITONE;
            let cents = state.bend_range_cents % crate::midi::common::CENTS_PER_SEMITONE;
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
                Selected::None => (controller::RPN_COARSE, controller::RPN_FINE, crate::midi::NULL_PARAMETER),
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
        if state.channel_pressure != 0 {
            out(Message::Channel(ChannelMessage::new(status::CHANNEL_PRESSURE, channel, state.channel_pressure, 0)));
        }
        if state.volume != VOLUME_FULL {
            out(control(channel, controller::VOLUME, state.volume));
        }
        if state.modulation != 0 {
            out(control(channel, controller::MODULATION, state.modulation));
        }
        if state.sustain {
            out(control(channel, controller::SUSTAIN, DATA_MAX));
        }
        // (5)
        let [coarse, fine] = self.tuning;
        for (number, value) in [(COARSE_PITCH, coarse), (FINE_PITCH, fine)] {
            if value != TUNING_CENTRE {
                out(control(channel, number, value));
            }
        }
    }
}

// The pedal is restated down with 127, which is down (MIDI-87).
const _: () = assert!(DATA_MAX >= PEDAL_DOWN);

/// The present value of field `number` (RULE-29): the control's value as
/// last moved, or as the patch last set has it, a selector's the position
/// its band selects, a program's read from
/// `banks`. Every channel is the one instrument (S80-2), so there is no
/// part. `None` for a number past the table.
#[must_use]
pub fn read_parameter(tracker: &Tracker, banks: &Banks<'_>, number: u16) -> Option<i32> {
    let place = place_of_parameter(number)?;
    if let Some(moved) = controller_of(place).and_then(|controller| tracker.moved(controller)) {
        return byte_value(number, moved);
    }
    let patch = match tracker.base() {
        Base::Start => program_patch(banks, 0, 0).0,
        Base::Program { bank, program } => program_patch(banks, bank, program).0,
        Base::Inline(patch) => patch,
    };
    parameter(&patch, number)
}
