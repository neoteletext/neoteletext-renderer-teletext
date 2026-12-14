//! What the server needs of synthd, with no synthesis: the devices' core's
//! interface (`neoteletext_audio_devices::synthd::interface`: the controller map,
//! the 60-byte patch, the bank image, which messages synthd takes, its
//! settings), and beside it the tracker that writes its restatement
//! (SD-28; `server.md`, SRV-68, SRV-69) and the reader of its fields for a
//! page's rules (RULE-29).

use crate::midi::common::{Action, CENTS_PER_SEMITONE, Common, VOLUME_FULL};
use crate::midi::{
    Banks, ChannelMessage, DATA_MAX, Message, NULL_PARAMETER, PITCH_BEND_CENTRE, RPN_PITCH_BEND_SENSITIVITY,
    controller, status,
};

pub use neoteletext_audio_devices::synthd::interface::*;

/// The bytes of the pair or single control byte `at` belongs to: a pair's
/// coarse and fine bytes, or the one byte twice.
fn control_bytes(at: usize) -> (usize, usize) {
    match LAYOUT.get(at).map(|&(_, role)| role) {
        Some(Role::Coarse) => (at, at.saturating_add(1)),
        Some(Role::Fine) => (at.saturating_sub(1), at),
        _ => (at, at),
    }
}

/// All 60 bytes moved.
const ALL_MOVED: u64 = (1 << PATCH_BYTES) - 1;

/// The sender's copy of a synthd sound's state, kept from every message
/// the server writes (SRV-68, MIDI-94), and the restatement SD-28 states
/// (SRV-69). It is bounded: one panel, one common layer of 16 channels.
#[derive(Clone, Debug)]
pub struct Tracker {
    common: Common,
    values: [u8; PATCH_BYTES],
    program: Option<u8>,
    /// The bytes of the panel moved by a control change since the last
    /// program change, one bit each; both bytes of a pair together.
    moved: u64,
    /// The modulation wheel's 14-bit number (SD-9).
    wheel: u16,
}

impl Tracker {
    /// A sound at its start, at patch 0 of bank index 0 (SD-12, MIDI-61).
    #[must_use]
    pub fn new(banks: &Banks<'_>) -> Self {
        let (values, _) = bank_patch(banks, 0);
        Self { common: Common::new(COMMON), values, program: None, moved: 0, wheel: 0 }
    }

    /// The panel's values as the receiver now holds them.
    #[must_use]
    pub const fn values(&self) -> &[u8; PATCH_BYTES] {
        &self.values
    }

    /// The pitch bend range, in cents (SD-6).
    #[must_use]
    pub fn bend_range_cents(&self) -> u16 {
        self.common.channel(0).bend_range_cents
    }

    /// The modulation wheel's 14-bit number.
    #[must_use]
    pub const fn wheel(&self) -> u16 {
        self.wheel
    }

    /// Takes one message the server wrote, with the sound's banks.
    pub fn take(&mut self, message: &Message<'_>, banks: &Banks<'_>) {
        let Message::Channel(message) = message else { return };
        let message = on_one_channel(*message);
        let taken = self.common.take(message);
        match taken.action {
            Action::ProgramChange { program, .. } => {
                self.values = bank_patch(banks, program).0;
                self.program = Some(program);
                self.moved = 0;
            }
            Action::ResetAllControllers => {
                self.wheel = 0;
                self.set(controller::PORTAMENTO, 0);
            }
            Action::Control { controller: number, value } => match number {
                controller::MODULATION => self.wheel = u16::from(value) << 7,
                MODULATION_FINE => self.wheel = (self.wheel & !u16::from(DATA_MAX)) | u16::from(value),
                _ => self.set(number, value),
            },
            _ => {}
        }
    }

    fn set(&mut self, number: u8, value: u8) {
        if set_value(&mut self.values, number, value).is_some()
            && let Some((at, _)) = place(number)
        {
            let (first, second) = control_bytes(at);
            self.moved |= 1 << first | 1 << second;
        }
    }

    /// Gives synthd's restatement, in SD-28's order, on channel 0: (1) the
    /// program change of the patch last chosen, unless every panel control
    /// was moved since, when the 60 control changes stand for it; (2) every
    /// panel controller moved by a control change since, in ascending order
    /// of number, both of a pair; (3) a bend range not the default, by
    /// registered parameter 0, then the null parameter number; (4) pitch
    /// bend, controller 7, the modulation wheel as 1 then 33, and the
    /// pedal, each only where it is not as a fresh synthd holds it.
    pub fn restate(&self, out: &mut dyn FnMut(Message<'_>)) {
        let mut send =
            |kind: u8, data1: u8, data2: u8| out(Message::Channel(ChannelMessage::new(kind, 0, data1, data2)));
        if let Some(program) = self.program
            && self.moved != ALL_MOVED
        {
            send(status::PROGRAM_CHANGE, program, 0);
        }
        for (at, (&(number, _), &value)) in LAYOUT.iter().zip(&self.values).enumerate() {
            if self.moved & 1 << at != 0 {
                send(status::CONTROL_CHANGE, number, value);
            }
        }
        let state = self.common.channel(0);
        let range = state.bend_range_cents;
        if range != DEFAULT_BEND_RANGE_CENTS {
            let [coarse, fine] = pair_bytes(RPN_PITCH_BEND_SENSITIVITY);
            let semitones = range / CENTS_PER_SEMITONE;
            let cents = range % CENTS_PER_SEMITONE;
            let [null_coarse, null_fine] = pair_bytes(NULL_PARAMETER);
            send(status::CONTROL_CHANGE, controller::RPN_COARSE, coarse);
            send(status::CONTROL_CHANGE, controller::RPN_FINE, fine);
            send(status::CONTROL_CHANGE, controller::DATA_ENTRY, u8::try_from(semitones).unwrap_or(DATA_MAX));
            send(status::CONTROL_CHANGE, controller::DATA_ENTRY_FINE, u8::try_from(cents).unwrap_or(0));
            send(status::CONTROL_CHANGE, controller::RPN_COARSE, null_coarse);
            send(status::CONTROL_CHANGE, controller::RPN_FINE, null_fine);
        }
        if state.bend != PITCH_BEND_CENTRE {
            let [high, low] = pair_bytes(state.bend);
            send(status::PITCH_BEND, low, high);
        }
        if state.volume != VOLUME_FULL {
            send(status::CONTROL_CHANGE, controller::VOLUME, state.volume);
        }
        if self.wheel != 0 {
            let [coarse, fine] = pair_bytes(self.wheel);
            send(status::CONTROL_CHANGE, controller::MODULATION, coarse);
            send(status::CONTROL_CHANGE, MODULATION_FINE, fine);
        }
        if state.sustain {
            send(status::CONTROL_CHANGE, controller::SUSTAIN, DATA_MAX);
        }
    }
}

/// The present value of field `number` (RULE-29): a pair's 14-bit value or
/// a single byte, as the panel stands. Every channel is the one panel
/// (SD-2), so there is no part. `None` for a number past the table.
#[must_use]
pub fn read_parameter(tracker: &Tracker, number: u16) -> Option<i32> {
    parameter(tracker.values(), number)
}
