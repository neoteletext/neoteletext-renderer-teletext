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

use neoteletext_audio_devices::midi::{
    ChannelMessage, Instrument, Message, PatchField, SettingError, SettingMessages, status,
};
use neoteletext_audio_devices::{synth7, synth8, synth53, synth80, synth106, synth303, synth808, synth6581, synthd};

/// A synthesizer family.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[allow(non_camel_case_types, reason = "DEC-8236: a device's name is always lower case")]
pub enum Family {
    /// synth6581 and synth8580.
    synth6581,
    /// synth7.
    synth7,
    /// synth106 and synth60.
    synth106,
    /// synthd.
    synthd,
    /// synth53, synth52 and synth51.
    synth53,
    /// synth8.
    synth8,
    /// synth80.
    synth80,
    /// synth303.
    synth303,
    /// synth808.
    synth808,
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
    Kind { name: "synth6581", family: Family::synth6581, variant: 0 },
    Kind { name: "synth8580", family: Family::synth6581, variant: 1 },
    Kind { name: "synth7", family: Family::synth7, variant: 0 },
    Kind { name: "synth106", family: Family::synth106, variant: 0 },
    Kind { name: "synth60", family: Family::synth106, variant: 1 },
    Kind { name: "synthd", family: Family::synthd, variant: 0 },
    Kind { name: "synth53", family: Family::synth53, variant: 0 },
    Kind { name: "synth52", family: Family::synth53, variant: 1 },
    Kind { name: "synth51", family: Family::synth53, variant: 2 },
    Kind { name: "synth8", family: Family::synth8, variant: 0 },
    Kind { name: "synth80", family: Family::synth80, variant: 0 },
    Kind { name: "synth303", family: Family::synth303, variant: 0 },
    Kind { name: "synth808", family: Family::synth808, variant: 0 },
];

/// The families that play notes on a keyboard and hold them, but synth808:
/// its notes strike drums on the General MIDI percussion keys, and a struck
/// drum has no sustain and dies away by itself whatever the key does
/// (DEC-7774 item 6), so the tests that hold chords of keys 48 to 76 cannot
/// play it.
pub fn note_kinds() -> impl Iterator<Item = Kind> {
    KINDS.into_iter().filter(|kind| kind.family != Family::synth6581 && kind.family != Family::synth808)
}

/// The synth106 family's model of `kind`.
#[must_use]
pub fn synth106_model(kind: Kind) -> synth106::Model {
    if kind.variant == 0 { synth106::Model::synth106 } else { synth106::Model::synth60 }
}

/// A new instrument of `kind`, the synth6581 family on the PAL clock.
#[must_use]
pub fn instrument(kind: Kind) -> Box<dyn Instrument> {
    match kind.family {
        Family::synth6581 => Box::new(synth6581::midi::Midi::new(
            synth6581::Variant::from_code(kind.variant).unwrap(),
            synth6581::ChipClock::Pal,
        )),
        Family::synth7 => Box::new(synth7::midi::Midi::new()),
        Family::synth106 => Box::new(synth106::midi::Midi::new(synth106::synth106::new(synth106_model(kind)))),
        Family::synthd => Box::new(synthd::midi::Midi::new(synthd::synthd::new())),
        Family::synth53 => {
            let model = synth53::Model::of(synth53::interface::Variant::from_tag(kind.variant).unwrap());
            Box::new(synth53::midi::Midi::new(synth53::synth53::new(model)))
        }
        Family::synth8 => Box::new(synth8::midi::Midi::new(synth8::synth8::new())),
        Family::synth80 => Box::new(synth80::midi::Midi::new(synth80::synth80::new())),
        Family::synth303 => Box::new(synth303::midi::Midi::new(synth303::synth303::new())),
        Family::synth808 => Box::new(synth808::midi::Midi::new(synth808::synth808::new())),
    }
}

/// The table of settings of `kind`.
#[must_use]
pub fn fields(kind: Kind) -> &'static [PatchField] {
    match kind.family {
        Family::synth6581 => &synth6581::interface::PARAMETERS,
        Family::synth7 => &synth7::interface::PARAMETERS,
        Family::synth106 => synth106::interface::parameters(synth106_model(kind)),
        Family::synthd => &synthd::interface::PARAMETERS,
        Family::synth53 => &synth53::interface::PARAMETERS,
        Family::synth8 => &synth8::interface::PARAMETERS,
        Family::synth80 => &synth80::interface::PARAMETERS,
        Family::synth303 => &synth303::interface::PARAMETERS,
        Family::synth808 => &synth808::interface::PARAMETERS,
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

/// The messages that set setting `number` of `kind` to `value` on part
/// `part`, as the family's document gives its control: each family's own
/// `setting_messages`.
///
/// # Errors
/// The family's refusal.
pub fn setting_messages(kind: Kind, part: u8, number: u16, value: i32) -> Result<SettingMessages, SettingError> {
    match kind.family {
        Family::synth6581 => synth6581::interface::setting_messages(number, value),
        Family::synth7 => synth7::interface::setting_messages(part, number, value),
        Family::synth106 => synth106::interface::setting_messages(synth106_model(kind), part, number, value),
        Family::synthd => synthd::interface::setting_messages(part, number, value),
        Family::synth53 => synth53::interface::setting_messages(part, number, value),
        Family::synth8 => synth8::interface::setting_messages(part, number, value),
        Family::synth80 => synth80::interface::setting_messages(part, number, value),
        Family::synth303 => synth303::interface::setting_messages(part, number, value),
        Family::synth808 => synth808::interface::setting_messages(part, number, value),
    }
}

/// [`setting_messages`] as the tests hold messages, for a setting and a
/// value the family takes.
#[must_use]
pub fn set_field(kind: Kind, part: u8, number: u16, value: i32) -> Vec<Sent> {
    let messages = setting_messages(kind, part, number, value)
        .unwrap_or_else(|error| panic!("{} setting {number} = {value}: {error:?}", kind.name));
    messages
        .iter()
        .map(|message| match message {
            Message::Channel(message) => Sent::Channel(message),
            Message::SystemExclusive(bytes) => Sent::Exclusive(bytes.to_vec()),
            Message::RealTime(byte) => {
                panic!("{} setting {number}: no setting is a real-time message, {byte:#04x}", kind.name)
            }
        })
        .collect()
}
