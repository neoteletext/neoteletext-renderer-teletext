//! What the server needs of synth7, with no synthesis: the devices' core's
//! interface (`neoteletext_audio_devices::synth7::interface`: which messages it
//! takes, its voice dump and bank, the choice of a voice by program
//! change, its settings), and beside it the tracker of the sixteen parts
//! as the sender keeps them, with each part's restatement (S7-49; MIDI-93
//! to MIDI-99; `server.md`, SRV-68, SRV-69), and the reader of its fields
//! for a page's rules (RULE-29).

use super::functions::{
    FIRST_FUNCTION_PARAMETER, FUNCTION_DEFAULTS, Functions, LAST_FUNCTION_PARAMETER, MAX_BEND_SEMITONES, number,
};
use super::patch::{ALL_OPERATORS_ON, OPERATOR_SWITCH_PARAMETER};
use super::sysex::{self, Kind, Parameter, ParameterChange, voice_dump};
use crate::midi::common::{PEDAL_DOWN, VOLUME_FULL};
use crate::midi::{
    Banks, CHANNEL_MASK, CHANNELS, ChannelMessage, DATA_MAX, Message, NULL_PARAMETER, PITCH_BEND_CENTRE,
    RPN_PITCH_BEND_SENSITIVITY, controller, status,
};

pub use neoteletext_audio_devices::synth7::interface::*;

/// One part's state as the sender keeps it (S7-49 item 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TrackedPart {
    program: u8,
    /// The current voice, as program changes, dumps and parameter changes
    /// left it.
    voice: Patch,
    /// Whether the current voice differs from the voice its program chose.
    edited: bool,
    operators_on: u8,
    functions: Functions,
    bend: u16,
    pressure: u8,
    wheel: u8,
    breath: u8,
    foot: u8,
    volume: u8,
    sustain: u8,
    /// Controller 65's last value since the start, or none.
    portamento: Option<u8>,
    /// The registered parameter number selected, two bytes.
    registered: [u8; 2],
}

impl TrackedPart {
    const fn new(voice: Patch) -> Self {
        Self {
            program: 0,
            voice,
            edited: false,
            operators_on: ALL_OPERATORS_ON,
            functions: Functions::DEFAULT,
            bend: PITCH_BEND_CENTRE,
            pressure: 0,
            wheel: 0,
            breath: 0,
            foot: 0,
            volume: VOLUME_FULL,
            sustain: 0,
            portamento: None,
            registered: [DATA_MAX, DATA_MAX],
        }
    }

    fn rpn_zero(&self) -> bool {
        let [coarse, fine] = self.registered;
        let selected = u16::from(coarse) << 7 | u16::from(fine);
        selected != NULL_PARAMETER && selected == RPN_PITCH_BEND_SENSITIVITY
    }

    fn set_function(&mut self, number: u16, value: u8) {
        // A value out of range is not tracked, as synth7 does not take it.
        let _changed = self.functions.set(number, value);
    }

    fn control(&mut self, number: u8, value: u8) {
        let bend_range = self.functions.bend_range();
        match number {
            controller::MODULATION => self.wheel = value,
            BREATH => self.breath = value,
            FOOT => self.foot = value,
            PORTAMENTO_TIME => self.set_function(number::PORTAMENTO_TIME, portamento_time(value)),
            controller::VOLUME => self.volume = value,
            controller::SUSTAIN => self.sustain = value,
            controller::PORTAMENTO => self.portamento = Some(value),
            controller::RPN_COARSE => {
                let [_, fine] = self.registered;
                self.registered = [value, fine];
            }
            controller::RPN_FINE => {
                let [coarse, _] = self.registered;
                self.registered = [coarse, value];
            }
            controller::DATA_ENTRY if self.rpn_zero() => {
                self.set_function(number::PITCH_BEND_RANGE, value.min(MAX_BEND_SEMITONES));
            }
            controller::DATA_INCREMENT if self.rpn_zero() => {
                self.set_function(number::PITCH_BEND_RANGE, bend_range.saturating_add(1).min(MAX_BEND_SEMITONES));
            }
            controller::DATA_DECREMENT if self.rpn_zero() => {
                self.set_function(number::PITCH_BEND_RANGE, bend_range.saturating_sub(1));
            }
            controller::RESET_ALL_CONTROLLERS => {
                self.wheel = 0;
                self.breath = 0;
                self.foot = 0;
                self.pressure = 0;
                self.bend = PITCH_BEND_CENTRE;
                self.sustain = 0;
                self.portamento = Some(0);
                self.registered = [DATA_MAX, DATA_MAX];
            }
            _ => {}
        }
    }
}

/// it. Its size is fixed: sixteen parts of one voice each.
#[derive(Clone, Debug)]
pub struct Tracker {
    parts: [TrackedPart; CHANNELS],
}

impl Tracker {
    /// Every part as a sound starts it (S7-54): program 0 of bank index 0,
    /// or the default voice.
    #[must_use]
    pub fn new(banks: &Banks<'_>) -> Self {
        let (voice, _) = program_voice(banks, 0);
        Self { parts: [TrackedPart::new(voice); CHANNELS] }
    }

    /// Takes one message the server wrote into the sound, with the sound's
    /// banks. A message synth7 does not take changes nothing.
    pub fn take(&mut self, message: &Message<'_>, banks: &Banks<'_>) {
        match message {
            Message::Channel(message) => self.channel_message(*message, banks),
            Message::SystemExclusive(after_start) => self.system_exclusive(after_start),
            // A system real-time message changes no part's state.
            Message::RealTime(_) => {}
        }
    }

    fn channel_message(&mut self, message: ChannelMessage, banks: &Banks<'_>) {
        if message.data1 > DATA_MAX || message.data2 > DATA_MAX {
            return;
        }
        let Some(part) = self.parts.get_mut(usize::from(message.channel())) else { return };
        match message.kind() {
            status::PROGRAM_CHANGE => {
                part.program = message.data1;
                part.voice = program_voice(banks, message.data1).0;
                part.edited = false;
                part.operators_on = ALL_OPERATORS_ON;
            }
            status::CHANNEL_PRESSURE => part.pressure = message.data1,
            status::PITCH_BEND => part.bend = message.bend(),
            status::CONTROL_CHANGE => part.control(message.data1, message.data2),
            _ => {}
        }
    }

    fn system_exclusive(&mut self, after_start: &[u8]) {
        match sysex::classify_event(after_start).0 {
            Kind::VoiceDump => {
                if let Ok((channel, voice)) = check_voice_event(after_start)
                    && let Some(part) = self.parts.get_mut(usize::from(channel))
                {
                    part.voice = voice;
                    part.edited = true;
                    part.operators_on = ALL_OPERATORS_ON;
                }
            }
            Kind::ParameterChange => {
                let Ok(ParameterChange { channel, parameter, value }) = sysex::read_parameter_change_event(after_start)
                else {
                    return;
                };
                let Some(part) = self.parts.get_mut(usize::from(channel)) else { return };
                match parameter {
                    Parameter::Voice(OPERATOR_SWITCH_PARAMETER) => part.operators_on = value,
                    Parameter::Voice(number) => {
                        if let Ok(voice) = part.voice.with_parameter(number, value)
                            && voice != part.voice
                        {
                            part.voice = voice;
                            part.edited = true;
                        }
                    }
                    Parameter::Function(number) => part.set_function(number, value),
                }
            }
            Kind::BankDump | Kind::Other => {}
        }
    }

    /// Part `channel`'s current voice and whether it differs from its
    /// program's (0 to 15).
    #[must_use]
    pub fn voice(&self, channel: u8) -> Option<(&Patch, bool)> {
        self.parts.get(usize::from(channel & CHANNEL_MASK)).map(|part| (&part.voice, part.edited))
    }

    /// Part `channel`'s operator switch, voice parameter 155, as the last
    /// parameter change of it left it: bit 5 is operator 1 (S7-28).
    #[must_use]
    pub fn operator_switch(&self, channel: u8) -> Option<u8> {
        self.parts.get(usize::from(channel & CHANNEL_MASK)).map(|part| part.operators_on)
    }

    /// Part `channel`'s function parameters.
    #[must_use]
    pub fn functions(&self, channel: u8) -> Option<&Functions> {
        self.parts.get(usize::from(channel & CHANNEL_MASK)).map(|part| &part.functions)
    }

    /// Gives part `channel`'s restatement to `out`, in S7-49 item 4's
    /// order, every message on the part's channel: (a) its program change,
    /// or one single-voice dump of its current voice where that differs
    /// from its program's; (b) a parameter change of voice parameter 155
    /// where the operator switch is not all on; (c) a parameter change of
    /// every function parameter that differs from S7-35, in ascending
    /// order; (d) pitch bend, channel pressure, then controllers 1, 2, 4, 7,
    /// 64 and 65 where each is not at its value at a sound's start or
    /// after reset all controllers (controller 65 whenever it has been
    /// sent or reset). At most 332 bytes as a block's events (S7-49); the
    /// server writes it whole at one tick (MIDI-98).
    pub fn restate(&self, channel: u8, out: &mut dyn FnMut(Message<'_>)) {
        let channel = channel & CHANNEL_MASK;
        let Some(part) = self.parts.get(usize::from(channel)) else { return };
        let cc = |out: &mut dyn FnMut(Message<'_>), number: u8, value: u8| {
            out(Message::Channel(ChannelMessage::new(status::CONTROL_CHANGE, channel, number, value)));
        };
        if part.edited {
            let dump = voice_dump(&part.voice, channel);
            if let Some((_, after_start)) = dump.split_first() {
                out(Message::SystemExclusive(after_start));
            }
        } else {
            out(Message::Channel(ChannelMessage::new(status::PROGRAM_CHANGE, channel, part.program, 0)));
        }
        let parameter = |out: &mut dyn FnMut(Message<'_>), parameter: Parameter, value: u8| {
            if let Some(bytes) = sysex::parameter_change(ParameterChange { channel, parameter, value })
                && let Some((_, after_start)) = bytes.split_first()
            {
                out(Message::SystemExclusive(after_start));
            }
        };
        if part.operators_on != ALL_OPERATORS_ON {
            parameter(out, Parameter::Voice(OPERATOR_SWITCH_PARAMETER), part.operators_on);
        }
        let numbers = FIRST_FUNCTION_PARAMETER..=LAST_FUNCTION_PARAMETER;
        for ((number, &value), &default) in numbers.zip(part.functions.values()).zip(&FUNCTION_DEFAULTS) {
            if value != default {
                parameter(out, Parameter::Function(number), value);
            }
        }
        if part.bend != PITCH_BEND_CENTRE {
            let seven = u16::from(DATA_MAX);
            let low = u8::try_from(part.bend & seven).unwrap_or(0);
            let high = u8::try_from((part.bend >> 7) & seven).unwrap_or(0);
            out(Message::Channel(ChannelMessage::new(status::PITCH_BEND, channel, low, high)));
        }
        if part.pressure != 0 {
            out(Message::Channel(ChannelMessage::new(status::CHANNEL_PRESSURE, channel, part.pressure, 0)));
        }
        for (number, value, rest) in [
            (controller::MODULATION, part.wheel, 0),
            (BREATH, part.breath, 0),
            (FOOT, part.foot, 0),
            (controller::VOLUME, part.volume, VOLUME_FULL),
        ] {
            if value != rest {
                cc(out, number, value);
            }
        }
        if part.sustain >= PEDAL_DOWN {
            cc(out, controller::SUSTAIN, part.sustain);
        }
        if let Some(value) = part.portamento {
            cc(out, controller::PORTAMENTO, value);
        }
    }
}

/// The present value of field `number` of part `part`, 0 to 15 (RULE-29):
/// the part's voice, operator switch or function as the tracker keeps
/// them. `None` for a part past the sixteen or a number past the table.
#[must_use]
pub fn read_parameter(tracker: &Tracker, part: u8, number: u16) -> Option<i32> {
    parameter(tracker.voice(part)?.0, tracker.functions(part)?, tracker.operator_switch(part)?, number)
}
