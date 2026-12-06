//! What the tests of every family share: the families and their variants,
//! a new instrument of each, its table of settings, and the control message
//! of each that sets a setting, as its family document gives it. Each test
//! file includes it as a module; by itself it tests nothing.

// Without every family there is nothing here to test.
#![cfg(all(
    feature = "synth6581",
    feature = "synth7",
    feature = "synth106",
    feature = "synthd",
    feature = "synth53",
    feature = "synth8",
    feature = "synth80",
    feature = "synth303",
    feature = "synth808"
))]
#![allow(
    dead_code,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::missing_panics_doc,
    clippy::panic,
    reason = "test support, of which each test file uses a part: a test reports a failure by panicking"
)]

use ttxaudio_devices::midi::{ChannelMessage, Instrument, Message, PatchField, controller, status};
use ttxaudio_devices::{synth7, synth8, synth53, synth80, synth106, synth303, synth808, synth6581, synthd};

/// A synthesizer family.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Family {
    /// synth6581 and synth8580.
    Synth6581,
    /// synth7.
    Synth7,
    /// synth106 and synth60.
    Synth106,
    /// synthD.
    SynthD,
    /// synth53, synth52 and synth51.
    Synth53,
    /// synth8.
    Synth8,
    /// synth80.
    Synth80,
    /// synth303.
    Synth303,
    /// synth808.
    Synth808,
}

/// A family and variant, with its name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Kind {
    /// The name in the documents.
    pub name: &'static str,
    /// The family.
    pub family: Family,
    /// The variant: 0, or 1 for synth8580, synth60 and synth52, 2 for
    /// synth51.
    pub variant: u8,
}

/// Every family and variant.
pub const KINDS: [Kind; 13] = [
    Kind { name: "synth6581", family: Family::Synth6581, variant: 0 },
    Kind { name: "synth8580", family: Family::Synth6581, variant: 1 },
    Kind { name: "synth7", family: Family::Synth7, variant: 0 },
    Kind { name: "synth106", family: Family::Synth106, variant: 0 },
    Kind { name: "synth60", family: Family::Synth106, variant: 1 },
    Kind { name: "synthd", family: Family::SynthD, variant: 0 },
    Kind { name: "synth53", family: Family::Synth53, variant: 0 },
    Kind { name: "synth52", family: Family::Synth53, variant: 1 },
    Kind { name: "synth51", family: Family::Synth53, variant: 2 },
    Kind { name: "synth8", family: Family::Synth8, variant: 0 },
    Kind { name: "synth80", family: Family::Synth80, variant: 0 },
    Kind { name: "synth303", family: Family::Synth303, variant: 0 },
    Kind { name: "synth808", family: Family::Synth808, variant: 0 },
];

/// The families that play notes on a keyboard and hold them, but synth808:
/// its notes strike drums on the General MIDI percussion keys, and a struck
/// drum has no sustain and dies away by itself whatever the key does
/// (DEC-7774 item 6), so the tests that hold chords of keys 48 to 76 cannot
/// play it.
pub fn note_kinds() -> impl Iterator<Item = Kind> {
    KINDS.into_iter().filter(|kind| kind.family != Family::Synth6581 && kind.family != Family::Synth808)
}

/// The synth106 family's model of `kind`.
#[must_use]
pub fn synth106_model(kind: Kind) -> synth106::Model {
    if kind.variant == 0 { synth106::Model::Synth106 } else { synth106::Model::Synth60 }
}

/// A new instrument of `kind`, the synth6581 family on the PAL clock.
#[must_use]
pub fn instrument(kind: Kind) -> Box<dyn Instrument> {
    match kind.family {
        Family::Synth6581 => Box::new(synth6581::midi::Midi::new(
            synth6581::Variant::from_code(kind.variant).unwrap(),
            synth6581::ChipClock::Pal,
        )),
        Family::Synth7 => Box::new(synth7::midi::Midi::new()),
        Family::Synth106 => Box::new(synth106::midi::Midi::new(synth106::Synth106::new(synth106_model(kind)))),
        Family::SynthD => Box::new(synthd::midi::Midi::new(synthd::SynthD::new())),
        Family::Synth53 => {
            let model = synth53::Model::of(synth53::interface::Variant::from_tag(kind.variant).unwrap());
            Box::new(synth53::midi::Midi::new(synth53::Synth53::new(model)))
        }
        Family::Synth8 => Box::new(synth8::midi::Midi::new(synth8::Synth8::new())),
        Family::Synth80 => Box::new(synth80::midi::Midi::new(synth80::Synth80::new())),
        Family::Synth303 => Box::new(synth303::midi::Midi::new(synth303::Synth303::new())),
        Family::Synth808 => Box::new(synth808::midi::Midi::new(synth808::Synth808::new())),
    }
}

/// The table of settings of `kind`.
#[must_use]
pub fn fields(kind: Kind) -> &'static [PatchField] {
    match kind.family {
        Family::Synth6581 => &synth6581::interface::PARAMETERS,
        Family::Synth7 => &synth7::interface::PARAMETERS,
        Family::Synth106 => synth106::interface::parameters(synth106_model(kind)),
        Family::SynthD => &synthd::interface::PARAMETERS,
        Family::Synth53 => &synth53::interface::PARAMETERS,
        Family::Synth8 => &synth8::interface::PARAMETERS,
        Family::Synth80 => &synth80::interface::PARAMETERS,
        Family::Synth303 => &synth303::interface::PARAMETERS,
        Family::Synth808 => &synth808::interface::PARAMETERS,
    }
}

/// The number of the setting of `kind` named `name`.
#[must_use]
pub fn field(kind: Kind, name: &str) -> u16 {
    u16::try_from(fields(kind).iter().position(|field| field.name == name).unwrap()).unwrap()
}

/// One message as a test holds it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Sent {
    /// A channel message.
    Channel(ChannelMessage),
    /// A system exclusive message, every byte after its `0xF0`.
    Exclusive(Vec<u8>),
}

impl Sent {
    /// The message, to give an instrument.
    #[must_use]
    pub fn message(&self) -> Message<'_> {
        match self {
            Self::Channel(message) => Message::Channel(*message),
            Self::Exclusive(bytes) => Message::SystemExclusive(bytes),
        }
    }
}

/// A control change on `channel`.
#[must_use]
pub fn control(channel: u8, number: u8, value: u8) -> Sent {
    Sent::Channel(ChannelMessage::new(status::CONTROL_CHANGE, channel, number, value))
}

/// A note on of `key` on `channel`.
#[must_use]
pub fn note_on(channel: u8, key: u8, velocity: u8) -> Sent {
    Sent::Channel(ChannelMessage::new(status::NOTE_ON, channel, key, velocity))
}

/// A note off of `key` on `channel`.
#[must_use]
pub fn note_off(channel: u8, key: u8) -> Sent {
    Sent::Channel(ChannelMessage::new(status::NOTE_OFF, channel, key, 0))
}

/// The synth106 family's switches, in the order of their settings after
/// the sliders.
const SYNTH106_SWITCHES: [synth106::interface::Switch; 9] = {
    use synth106::interface::Switch;
    [
        Switch::Range,
        Switch::Pulse,
        Switch::Sawtooth,
        Switch::Chorus,
        Switch::PwmSource,
        Switch::Polarity,
        Switch::Vca,
        Switch::Hpf,
        Switch::Sub,
    ]
};

/// The messages that set setting `number` of `kind` to `value` on part
/// `part`, as the family's document gives its control: the family's own
/// control message, never a patch.
#[must_use]
pub fn set_field(kind: Kind, part: u8, number: u16, value: i32) -> Vec<Sent> {
    // Every field's value fits a byte but synthD's pairs, which are split
    // into two below.
    let byte = u8::try_from(value).unwrap_or(u8::MAX);
    match kind.family {
        // S6581-10: a register data message carrying the one identifier.
        Family::Synth6581 => {
            let mut data = synth6581::interface::RegisterData::empty();
            data.set(u8::try_from(number).unwrap(), byte);
            let mut bytes = [0; synth6581::interface::MOST_MESSAGE_BYTES];
            let length = data.write_midi(&mut bytes);
            vec![Sent::Exclusive(bytes[1..length].to_vec())]
        }
        // S7-43: a parameter change.
        Family::Synth7 => {
            let parameter = synth7::interface::parameter_of(number).unwrap();
            let change = synth7::sysex::ParameterChange { channel: part, parameter, value: byte };
            let bytes = synth7::sysex::parameter_change(change).expect("a value within the parameter's range");
            vec![Sent::Exclusive(bytes[1..].to_vec())]
        }
        // S106-23 to S106-25: a JU-06A controller, a slider's value
        // unchanged and a switch's the lowest of its position's band.
        Family::Synth106 => {
            use synth106::interface::{Control, canonical, panel_control};
            let switch = usize::from(number).checked_sub(synth106::patch::SLIDERS).map(|at| SYNTH106_SWITCHES[at]);
            let moves = |control: Control| match (control, switch) {
                (Control::Slider(slider), None) => u16::from(slider as u8) == number,
                (Control::Switch(moved), Some(switch)) => moved == switch,
                _ => false,
            };
            let number = (0..=127).find(|&number| panel_control(number).is_some_and(moves)).unwrap();
            let value = switch.map_or(byte, |switch| canonical(byte, switch.positions()));
            vec![control(part, number, value)]
        }
        // SD-18: a single controller, or a pair, coarse then fine.
        Family::SynthD => {
            use synthd::interface::{LAYOUT, PLACES, Role, pair_bytes};
            let place = PLACES[usize::from(number)];
            match LAYOUT[place] {
                (coarse, Role::Coarse) => {
                    let [high, low] = pair_bytes(u16::try_from(value).unwrap());
                    vec![control(part, coarse, high), control(part, LAYOUT[place + 1].0, low)]
                }
                (single, _) => vec![control(part, single, u8::try_from(value).unwrap())],
            }
        }
        // S53-23: the program parameter's non-registered parameter number,
        // then its value by data entry, coarse and fine.
        Family::Synth53 => {
            let parameter = synth53::interface::program_parameter(number).unwrap();
            vec![
                control(part, controller::NRPN_COARSE, parameter >> 7),
                control(part, controller::NRPN_FINE, parameter & 0x7F),
                control(part, controller::DATA_ENTRY, byte >> 7),
                control(part, controller::DATA_ENTRY_FINE, byte & 0x7F),
            ]
        }
        // S8-16: the control's controller, on the half's channel.
        Family::Synth8 => {
            let param = synth8::interface::param_of(number).unwrap();
            vec![control(part, param.controller(), byte)]
        }
        // S80-33: the control's controller.
        Family::Synth80 => {
            let place = synth80::interface::place_of_parameter(number).unwrap();
            vec![control(part, synth80::interface::controller_of(place).unwrap(), byte)]
        }
        // S303-15 and S303-17: the control's controller; the WAVEFORM
        // switch at the lowest value of its position's band, 0 or 64.
        Family::Synth303 => {
            use synth303::interface::{CONTROLLERS, SWITCH_ON};
            let place = usize::from(number);
            let value = if place == synth303::patch::byte::WAVEFORM { byte * SWITCH_ON } else { byte };
            vec![control(part, CONTROLLERS[place], value)]
        }
        // synth808's 22 knobs, each its controller and its byte (DEC-7774
        // item 6).
        Family::Synth808 => {
            vec![control(part, synth808::patch::CONTROLLERS[usize::from(number)], byte)]
        }
    }
}
