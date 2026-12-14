//! Every setting of every family set by name through the library's own
//! messages (DEC-7904, "every setting by name through one `set`"): each
//! family's `setting_messages` gives the message its document names for
//! the control, the instrument takes it, and the setting then reads back,
//! through the family's `parameter`, the value it was given.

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
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test reports a failure by panicking, on data it built to a known size"
)]

#[path = "families_support.rs"]
mod support;

use neoteletext_audio_devices::midi::{
    Banks, Instrument, MOST_SETTING_CHANNEL_MESSAGES, MOST_SETTING_EXCLUSIVE_BYTES, Message, Outcome, PatchField,
    SettingError,
};
use neoteletext_audio_devices::{synth7, synth8, synth53, synth80, synth106, synth303, synth808, synth6581, synthd};
use support::{Family, KINDS, Kind, fields, setting_messages, synth106_model};

/// The parts each family is set on: synth7's first, a middle and its last
/// (S7-43's channel), synth8's two halves (S8-2), the one part of every
/// other.
fn parts(kind: Kind) -> &'static [u8] {
    match kind.family {
        Family::synth7 => &[0, 9, 15],
        Family::synth8 => &[0, 1],
        _ => &[0],
    }
}

/// The values a setting is set to: its least, its greatest, and one between.
fn values(field: &PatchField) -> Vec<i32> {
    let mut values = vec![field.least, field.greatest, field.least + (field.greatest - field.least) / 3];
    values.dedup();
    values
}

/// An instrument of each family whose settings can be read back from it.
#[allow(non_camel_case_types, reason = "DEC-8236: a device's name is always lower case")]
enum Played {
    synth7(Box<synth7::midi::Midi>),
    synth106(synth106::Model, Box<synth106::midi::Midi>),
    synthd(Box<synthd::midi::Midi>),
    synth53(Box<synth53::midi::Midi>),
    synth8(Box<synth8::midi::Midi>),
    synth80(Box<synth80::midi::Midi>),
    synth303(Box<synth303::midi::Midi>),
    synth808(Box<synth808::midi::Midi>),
}

impl Played {
    /// A new instrument of `kind`, started; `None` for the synth6581
    /// family, whose chip's registers cannot be read back.
    fn of(kind: Kind) -> Option<Self> {
        let mut played = match kind.family {
            Family::synth6581 => return None,
            Family::synth7 => Self::synth7(Box::new(synth7::midi::Midi::new())),
            Family::synth106 => {
                let model = synth106_model(kind);
                Self::synth106(model, Box::new(synth106::midi::Midi::new(synth106::synth106::new(model))))
            }
            Family::synthd => Self::synthd(Box::new(synthd::midi::Midi::new(synthd::synthd::new()))),
            Family::synth53 => {
                let model = synth53::Model::of(synth53::interface::Variant::from_tag(kind.variant).unwrap());
                Self::synth53(Box::new(synth53::midi::Midi::new(synth53::synth53::new(model))))
            }
            Family::synth8 => Self::synth8(Box::new(synth8::midi::Midi::new(synth8::synth8::new()))),
            Family::synth80 => Self::synth80(Box::new(synth80::midi::Midi::new(synth80::synth80::new()))),
            Family::synth303 => Self::synth303(Box::new(synth303::midi::Midi::new(synth303::synth303::new()))),
            Family::synth808 => Self::synth808(Box::new(synth808::midi::Midi::new(synth808::synth808::new()))),
        };
        played.instrument().start(&Banks::none());
        Some(played)
    }

    fn instrument(&mut self) -> &mut dyn Instrument {
        match self {
            Self::synth7(midi) => midi.as_mut(),
            Self::synth106(_, midi) => midi.as_mut(),
            Self::synthd(midi) => midi.as_mut(),
            Self::synth53(midi) => midi.as_mut(),
            Self::synth8(midi) => midi.as_mut(),
            Self::synth80(midi) => midi.as_mut(),
            Self::synth303(midi) => midi.as_mut(),
            Self::synth808(midi) => midi.as_mut(),
        }
    }

    /// Setting `number` of part `part` as the instrument now holds it, read
    /// by the family's `parameter`.
    fn read(&self, part: u8, number: u16) -> Option<i32> {
        match self {
            Self::synth7(midi) => {
                let voice = midi.rack().voice(part)?;
                let operators_on = voice.parameter(synth7::patch::OPERATOR_SWITCH_PARAMETER)?;
                synth7::interface::parameter(voice, midi.rack().functions(part)?, operators_on, number)
            }
            Self::synth106(model, midi) => synth106::interface::parameter(*model, midi.panel(), number)
                .or_else(|| synth106::interface::live_parameter(*model, midi.tracker().live(), number)),
            Self::synthd(midi) => synthd::interface::parameter(midi.synthd().values(), number),
            Self::synth53(midi) => synth53::interface::parameter(midi.family().program(), number),
            Self::synth8(midi) => {
                let patch = if part == 0 { midi.synth().patch() } else { midi.synth().lower_patch() };
                synth8::interface::parameter(patch, number)
                    .or_else(|| synth8::interface::live_parameter(&midi.synth().live(), number))
            }
            Self::synth80(midi) => synth80::interface::parameter(midi.synth80().patch(), number),
            Self::synth303(midi) => synth303::interface::parameter(midi.synth303().patch(), number),
            Self::synth808(midi) => synth808::interface::parameter(midi.synth808().patch(), number),
        }
    }
}

// Verifies DEC-7904 ("every setting by name through one `set`"), and for
// each family the clause of its control's message: S7-43, S106-23 to
// S106-25, SD-18, S53-22 and S53-23, S8-2 and S8-16, S80-33, S303-15 and
// S303-17, S808-12. Every setting of every family, at its least, its
// greatest and a value between, on each part, is set by the family's own
// messages, which the instrument applies, and reads back what it was set
// to; at the end every setting still reads its last value, so that no
// setting's messages moved another's.
#[test]
fn every_setting_reads_back_what_its_messages_set() {
    let banks = Banks::none();
    for kind in KINDS {
        let Some(mut played) = Played::of(kind) else { continue };
        let table = fields(kind);
        for &part in parts(kind) {
            for (number, field) in (0_u16..).zip(table) {
                for value in values(field) {
                    let messages = setting_messages(kind, part, number, value).unwrap();
                    assert!(!messages.is_empty() && messages.len() <= MOST_SETTING_CHANNEL_MESSAGES);
                    for message in messages.iter() {
                        assert_eq!(
                            played.instrument().midi(&message, &banks),
                            Outcome::Applied,
                            "{} part {part} {} = {value}: {message:?}",
                            kind.name,
                            field.name
                        );
                    }
                    assert_eq!(
                        played.read(part, number),
                        Some(value),
                        "{} part {part} {} = {value}",
                        kind.name,
                        field.name
                    );
                }
            }
            for (number, field) in (0_u16..).zip(table) {
                let last = *values(field).last().unwrap();
                assert_eq!(played.read(part, number), Some(last), "{} part {part} {}", kind.name, field.name);
            }
        }
    }
}

// Verifies S6581-10 and S6581-11: each of the synth6581 family's settings
// is one register data message carrying the setting's identifier and the
// value, which the family's reader reads as that one write and the chip
// applies; the chip's registers are write-only, so the reader stands in
// for reading them back.
#[test]
fn every_synth6581_setting_is_one_register_write() {
    let banks = Banks::none();
    for kind in KINDS.into_iter().filter(|kind| kind.family == Family::synth6581) {
        let mut chip = support::instrument(kind);
        chip.start(&banks);
        for (number, field) in (0_u16..).zip(fields(kind)) {
            for value in values(field) {
                let messages = setting_messages(kind, 0, number, value).unwrap();
                assert_eq!(messages.len(), 1);
                let Some(Message::SystemExclusive(bytes)) = messages.get(0) else { panic!("{}", field.name) };
                assert!(bytes.len() <= MOST_SETTING_EXCLUSIVE_BYTES);
                let Ok(synth6581::interface::Asid::RegisterData(data)) = synth6581::interface::read(bytes) else {
                    panic!("{} = {value}: not register data", field.name)
                };
                let id = u8::try_from(number).unwrap();
                assert_eq!((data.count(), data.get(id)), (1, Some(u8::try_from(value).unwrap())), "{}", field.name);
                assert_eq!(chip.midi(&Message::SystemExclusive(bytes), &banks), Outcome::Applied, "{}", field.name);
            }
        }
    }
}

// Verifies DEC-7904's errors not panics: a value outside a setting's
// range, a setting past the table and a part the family does not have are
// each refused with their error, by every family.
#[test]
fn a_value_out_of_range_an_unknown_setting_and_a_missing_part_are_refused() {
    for kind in KINDS {
        let table = fields(kind);
        for (number, field) in (0_u16..).zip(table) {
            for outside in [field.least.checked_sub(1), field.greatest.checked_add(1), Some(i32::MAX), Some(i32::MIN)] {
                let outside = outside.unwrap();
                assert_eq!(
                    setting_messages(kind, 0, number, outside),
                    Err(SettingError::OutOfRange),
                    "{} {} = {outside}",
                    kind.name,
                    field.name
                );
            }
        }
        let past = u16::try_from(table.len()).unwrap();
        assert_eq!(setting_messages(kind, 0, past, 0), Err(SettingError::NoSuchSetting), "{}", kind.name);
        assert_eq!(setting_messages(kind, 0, u16::MAX, 0), Err(SettingError::NoSuchSetting), "{}", kind.name);
        // The synth6581 family has one part and its messages no channel.
        let missing = match kind.family {
            Family::synth6581 => continue,
            Family::synth8 => synth8::interface::PARTS,
            _ => 16,
        };
        let least = table[0].least;
        assert_eq!(setting_messages(kind, missing, 0, least), Err(SettingError::NoSuchPart), "{}", kind.name);
        assert_eq!(setting_messages(kind, u8::MAX, 0, least), Err(SettingError::NoSuchPart), "{}", kind.name);
    }
}

// Verifies S303-17 and S106-24: a switch is sent at its canonical value,
// synth303's square wave at 127 and synth106's chorus II at 64, the
// lowest of its band; and SD-18: a pair is its coarse controller with the
// seven high bits, then its fine with the low seven.
#[test]
fn switches_are_sent_at_their_canonical_values_and_pairs_coarse_then_fine() {
    let first = |messages: neoteletext_audio_devices::midi::SettingMessages, index| match messages.get(index) {
        Some(Message::Channel(message)) => (message.data1, message.data2),
        other => panic!("{other:?}"),
    };
    let square = synth303::interface::setting_messages(0, 6, 1).unwrap();
    assert_eq!(first(square, 0), (19, 127));
    let chorus = synth106::interface::setting_messages(synth106::Model::synth106, 0, 19, 2).unwrap();
    assert_eq!(first(chorus, 0), (93, 64));
    // synthd's cutoff, setting 8, is controllers 19 and 51 (SD-17 table
    // A): 10,000 is 78 × 128 + 16.
    let cutoff = synthd::interface::setting_messages(0, 8, 10_000).unwrap();
    assert_eq!((cutoff.len(), first(cutoff, 0), first(cutoff, 1)), (2, (19, 78), (51, 16)));
}
