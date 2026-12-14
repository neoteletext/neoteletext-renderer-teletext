//! What the tests of the page rule table's readings share
//! (`neoteletext-common/docs/page-rules.md`, RULE-28 to RULE-31, RULE-60):
//! the families, and the control message of each that sets a readable patch
//! field, as its family document gives it. Each test file includes it as a
//! module; by itself it tests nothing.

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

use neoteletext_audio_instruments::midi::{ChannelMessage, Message, SettingMessages, controller, family, status};
use neoteletext_audio_instruments::{
    synth7, synth8, synth53, synth80, synth106, synth303, synth808, synth6581, synthd,
};

/// A family and variant a rule can name (RULE-28), with its name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Kind {
    /// The name in the documents.
    pub name: &'static str,
    /// The family's codec code.
    pub code: u8,
    /// The variant.
    pub variant: u8,
}

/// Every family and variant with readable fields, in appendix A's order.
pub const KINDS: [Kind; 13] = [
    Kind { name: "synth6581", code: family::synth6581, variant: 0 },
    Kind { name: "synth8580", code: family::synth6581, variant: 1 },
    Kind { name: "synth7", code: family::synth7, variant: 0 },
    Kind { name: "synth106", code: family::synth106, variant: 0 },
    Kind { name: "synth60", code: family::synth106, variant: 1 },
    Kind { name: "synthd", code: family::synthd, variant: 0 },
    Kind { name: "synth53", code: family::synth53, variant: 0 },
    Kind { name: "synth52", code: family::synth53, variant: 1 },
    Kind { name: "synth51", code: family::synth53, variant: 2 },
    Kind { name: "synth8", code: family::synth8, variant: 0 },
    Kind { name: "synth80", code: family::synth80, variant: 0 },
    Kind { name: "synth303", code: family::synth303, variant: 0 },
    Kind { name: "synth808", code: family::synth808, variant: 0 },
];

/// The families that play notes on a keyboard and hold them, which alone
/// have a local sound (RULE-60), but synth808: its notes strike drums on
/// the General MIDI percussion keys, and a struck drum has no sustain and
/// dies away by itself whatever the key does (DEC-7774 item 6), so the
/// tests that hold chords of keys 48 to 76 cannot play it. Its local sound
/// is tested in `synth808_local.rs`.
pub fn note_kinds() -> impl Iterator<Item = Kind> {
    KINDS.into_iter().filter(|kind| kind.code != family::synth6581 && kind.code != family::synth808)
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
    /// The message, to give an instrument or a tracker.
    #[must_use]
    pub fn message(&self) -> Message<'_> {
        match self {
            Self::Channel(message) => Message::Channel(*message),
            Self::Exclusive(bytes) => Message::SystemExclusive(bytes),
        }
    }

    /// The message as a block's event at tick 0 (MIDI-23).
    #[must_use]
    pub fn event(&self) -> Vec<u8> {
        match self {
            Self::Channel(message) if message.kind() == status::PROGRAM_CHANGE => {
                vec![0, message.status, message.data1]
            }
            Self::Channel(message) => vec![0, message.status, message.data1, message.data2],
            Self::Exclusive(bytes) => {
                let mut event = vec![0, status::SYSTEM_EXCLUSIVE];
                // A variable-length quantity of one or two bytes (MIDI-24).
                if bytes.len() > 0x7F {
                    event.push(0x80 | (bytes.len() >> 7) as u8);
                }
                event.push((bytes.len() & 0x7F) as u8);
                event.extend_from_slice(bytes);
                event
            }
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

/// The synth106 family's switches, in the order of their fields after the
/// sliders (appendix A.3, A.4).
#[allow(non_upper_case_globals, reason = "DEC-8236: a device's name is always lower case")]
const synth106_SWITCHES: [synth106::interface::Switch; 9] = {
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

/// A family's messages for a setting, each a channel message.
fn channel_messages(messages: &SettingMessages) -> Vec<Sent> {
    messages
        .iter()
        .map(|message| match message {
            Message::Channel(message) => Sent::Channel(message),
            other => panic!("{other:?} is not a channel message"),
        })
        .collect()
}

/// The messages that set field `number` of `kind` to `value` on part
/// `part`, as the family's document gives its control: the family's own
/// control message, never a patch.
#[must_use]
pub fn set_field(kind: Kind, part: u8, number: u16, value: i32) -> Vec<Sent> {
    // Every field's value fits a byte but synthd's pairs, which are split
    // into two below.
    let byte = u8::try_from(value).unwrap_or(u8::MAX);
    match kind.code {
        // S6581-10: a register data message carrying the one identifier.
        family::synth6581 => {
            let mut data = synth6581::interface::RegisterData::empty();
            data.set(u8::try_from(number).unwrap(), byte);
            let mut bytes = [0; synth6581::interface::MOST_MESSAGE_BYTES];
            let length = data.write_midi(&mut bytes);
            vec![Sent::Exclusive(bytes[1..length].to_vec())]
        }
        // S7-43: a parameter change.
        family::synth7 => {
            let parameter = synth7::interface::parameter_of(number).unwrap();
            let change = synth7::sysex::ParameterChange { channel: part, parameter, value: byte };
            let bytes = synth7::sysex::parameter_change(change).expect("a value within the parameter's range");
            vec![Sent::Exclusive(bytes[1..].to_vec())]
        }
        // S106-23 to S106-25: a panel controller, a slider's value
        // unchanged and a switch's the lowest of its position's band.
        family::synth106 => {
            use synth106::interface::{Control, canonical, panel_control};
            let switch = usize::from(number).checked_sub(synth106::patch::SLIDERS).map(|at| synth106_SWITCHES[at]);
            let moves = |control: Control| match (control, switch) {
                (Control::Slider(slider), None) => u16::from(slider as u8) == number,
                (Control::Switch(moved), Some(switch)) => moved == switch,
                _ => false,
            };
            let number = (0..=127).find(|&number| panel_control(number).is_some_and(moves)).unwrap();
            let value = switch.map_or(byte, |switch| canonical(byte, switch.positions()));
            vec![control(part, number, value)]
        }
        // SD-18 to SD-20: a single controller, or a pair, coarse then
        // fine; a WAVEFORM selector at its position's canonical value.
        family::synthd => channel_messages(&synthd::interface::setting_messages(part, number, value).unwrap()),
        // S53-23: the program parameter's non-registered parameter number,
        // then its value by data entry, coarse and fine.
        family::synth53 => {
            let parameter = synth53::interface::program_parameter(number).unwrap();
            vec![
                control(part, controller::NRPN_COARSE, parameter >> 7),
                control(part, controller::NRPN_FINE, parameter & 0x7F),
                control(part, controller::DATA_ENTRY, byte >> 7),
                control(part, controller::DATA_ENTRY_FINE, byte & 0x7F),
            ]
        }
        // S8-16: the control's controller, on the half's channel; a
        // selector at its position's canonical value (S8-21 item 4).
        family::synth8 => channel_messages(&synth8::interface::setting_messages(part, number, value).unwrap()),
        // S80-33: the control's controller; a selector at the lowest value
        // of its position's band (S80-15, S80-27).
        family::synth80 => channel_messages(&synth80::interface::setting_messages(part, number, value).unwrap()),
        // S303-15 and S303-17: the control's controller; the WAVEFORM
        // switch at the lowest value of its position's band, 0 or 64.
        family::synth303 => {
            use synth303::interface::{CONTROLLERS, SWITCH_ON};
            let place = usize::from(number);
            let value = if place == synth303::patch::byte::WAVEFORM { byte * SWITCH_ON } else { byte };
            vec![control(part, CONTROLLERS[place], value)]
        }
        // synth808's 22 knobs, each its controller and its byte (DEC-7774
        // item 6).
        family::synth808 => {
            vec![control(part, synth808::patch::CONTROLLERS[usize::from(number)], byte)]
        }
        other => panic!("family {other} has no fields"),
    }
}
