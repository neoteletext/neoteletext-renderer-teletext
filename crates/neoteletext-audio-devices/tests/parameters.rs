//! Every family's table of settings (rdm REQ-6527), and each setting read
//! back from a patch after it is set: through the family's
//! `set_parameter` and `parameter`, or for synth7 through the voice and the
//! function parameters a parameter change names, and for the synth6581
//! family through the register each setting writes.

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
    reason = "a test reports a failure by panicking, on data it built to a known size"
)]

#[path = "families_support.rs"]
mod support;

use neoteletext_audio_devices::midi::{PatchField, SettingError};
use neoteletext_audio_devices::{synth7, synth8, synth53, synth80, synth106, synth303, synth808, synth6581, synthd};
use support::{Family, KINDS, Kind, fields, synth106_model};

/// The values a setting is set to: its least, its greatest, and one between.
fn values(field: &PatchField) -> Vec<i32> {
    let mut values = vec![field.least, field.greatest, field.least + (field.greatest - field.least) / 3];
    values.dedup();
    values
}

/// A patch of one of the families whose settings are set on a patch.
#[allow(non_camel_case_types, reason = "DEC-8236: a device's name is always lower case")]
enum Settable {
    synth106(synth106::Model, synth106::Patch, synth106::interface::Live),
    synthd([u8; synthd::interface::PATCH_BYTES]),
    synth53(synth53::interface::Program),
    synth8(synth8::Patch, synth8::interface::Live),
    synth80(synth80::Patch),
    synth303(synth303::Patch),
    synth808(synth808::Patch),
}

impl Settable {
    /// The default patch of `kind`; `None` for synth7 and the synth6581
    /// family, whose settings are not set on a patch here.
    fn of(kind: Kind) -> Option<Self> {
        Some(match kind.family {
            Family::synth6581 | Family::synth7 => return None,
            Family::synth106 => {
                Self::synth106(synth106_model(kind), synth106::Patch::DEFAULT, synth106::interface::Live::DEFAULT)
            }
            Family::synthd => Self::synthd(synthd::interface::DEFAULT_PATCH),
            Family::synth53 => Self::synth53(synth53::interface::Program::default_for(
                synth53::interface::Variant::from_tag(kind.variant).unwrap(),
            )),
            Family::synth8 => Self::synth8(synth8::Patch::DEFAULT, synth8::interface::Live::DEFAULT),
            Family::synth80 => Self::synth80(synth80::Patch::DEFAULT),
            Family::synth303 => Self::synth303(synth303::Patch::DEFAULT),
            Family::synth808 => Self::synth808(synth808::Patch::DEFAULT),
        })
    }

    fn get(&self, number: u16) -> Option<i32> {
        match self {
            Self::synth106(model, patch, live) => synth106::interface::parameter(*model, patch, number)
                .or_else(|| synth106::interface::live_parameter(*model, live, number)),
            Self::synthd(patch) => synthd::interface::parameter(patch, number),
            Self::synth53(program) => synth53::interface::parameter(program, number),
            Self::synth8(patch, live) => {
                synth8::interface::parameter(patch, number).or_else(|| synth8::interface::live_parameter(live, number))
            }
            Self::synth80(patch) => synth80::interface::parameter(patch, number),
            Self::synth303(patch) => synth303::interface::parameter(patch, number),
            Self::synth808(patch) => synth808::interface::parameter(patch, number),
        }
    }

    fn set(&mut self, number: u16, value: i32) -> Result<(), SettingError> {
        match self {
            Self::synth106(model, patch, live) => {
                if synth106::interface::is_live(*model, number) {
                    synth106::interface::set_live_parameter(*model, live, number, value)
                } else {
                    synth106::interface::set_parameter(*model, patch, number, value)
                }
            }
            Self::synthd(patch) => synthd::interface::set_parameter(patch, number, value),
            Self::synth53(program) => synth53::interface::set_parameter(program, number, value),
            Self::synth8(patch, live) => match synth8::interface::live_controller(number) {
                Some(_) => synth8::interface::set_live_parameter(live, number, value),
                None => synth8::interface::set_parameter(patch, number, value),
            },
            Self::synth80(patch) => synth80::interface::set_parameter(patch, number, value),
            Self::synth303(patch) => synth303::interface::set_parameter(patch, number, value),
            Self::synth808(patch) => synth808::interface::set_parameter(patch, number, value),
        }
    }
}

// Verifies REQ-6527: each family publishes one table, of the counts its
// document gives, every name once, every range a least and a greatest, and
// an enumeration read as its values' ordinals. synth808.md S808-21.
#[test]
fn each_family_publishes_one_table_of_named_ranges() {
    let counts = [28, 28, 170, 26, 30, 42, 66, 66, 66, 49, 85, 8, 22];
    for (kind, count) in KINDS.into_iter().zip(counts) {
        let table = fields(kind);
        assert_eq!(table.len(), count, "{}", kind.name);
        for (number, field) in table.iter().enumerate() {
            assert!(field.least <= field.greatest, "{} setting {number}", kind.name);
            assert!(
                !field.name.is_empty()
                    && field
                        .name
                        .bytes()
                        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
            );
            assert_eq!(
                table.iter().filter(|other| other.name == field.name).count(),
                1,
                "{} names {} once",
                kind.name,
                field.name
            );
            if !field.values.is_empty() {
                assert_eq!(
                    (field.least, field.greatest),
                    (0, i32::try_from(field.values.len()).unwrap() - 1),
                    "{}",
                    field.name
                );
            }
        }
    }
    // The variants of a family that differ have tables that differ.
    assert_eq!(fields(KINDS[3])[19].values, ["off", "one", "two"]);
    assert_eq!(fields(KINDS[4])[19].values, ["off", "one", "two", "both"]);
    assert_eq!(fields(KINDS[4])[24].name, "sub_switch");
}

// Verifies REQ-6527: for each family whose settings are set on a patch,
// every setting reads the value it was set to, none moves another, and a
// value outside the range and a number past the table are refused and
// change nothing.
#[test]
fn every_setting_reads_what_it_was_set_to() {
    for kind in KINDS {
        let Some(mut patch) = Settable::of(kind) else { continue };
        let table = fields(kind);
        for (number, field) in (0_u16..).zip(table) {
            for value in values(field) {
                assert_eq!(patch.set(number, value), Ok(()), "{} {} = {value}", kind.name, field.name);
                assert_eq!(patch.get(number), Some(value), "{} {}", kind.name, field.name);
            }
            let before = patch.get(number);
            if let Some(above) = field.greatest.checked_add(1) {
                assert_eq!(patch.set(number, above), Err(SettingError::OutOfRange), "{} {}", kind.name, field.name);
            }
            if let Some(below) = field.least.checked_sub(1) {
                assert_eq!(patch.set(number, below), Err(SettingError::OutOfRange), "{} {}", kind.name, field.name);
            }
            assert_eq!(patch.get(number), before, "{} {}: a refused value changes nothing", kind.name, field.name);
        }
        for (number, field) in (0_u16..).zip(table) {
            let last = *values(field).last().unwrap();
            assert_eq!(patch.get(number), Some(last), "{} {}", kind.name, field.name);
        }
        let past = u16::try_from(table.len()).unwrap();
        assert_eq!((patch.get(past), patch.set(past, 0)), (None, Err(SettingError::NoSuchSetting)), "{}", kind.name);
    }
}

// Verifies S7-28, S7-33 and S7-43: each of synth7's settings is the voice
// or function parameter a parameter change names, and reads what that
// parameter was set to; the operator switch is the part's own.
#[test]
fn synth7s_settings_are_its_voice_and_function_parameters() {
    let table = fields(KINDS[2]);
    let mut voice = synth7::Patch::DEFAULT;
    let mut functions = synth7::Functions::DEFAULT;
    for (number, field) in (0_u16..).zip(table) {
        for value in values(field) {
            let byte = u8::try_from(value).unwrap();
            let mut operators_on = 0b11_1111;
            match synth7::interface::parameter_of(number).unwrap() {
                synth7::sysex::Parameter::Voice(155) => operators_on = byte,
                synth7::sysex::Parameter::Voice(parameter) => voice = voice.with_parameter(parameter, byte).unwrap(),
                synth7::sysex::Parameter::Function(function) => {
                    functions.set(function, byte).unwrap();
                }
            }
            assert_eq!(
                synth7::interface::parameter(&voice, &functions, operators_on, number),
                Some(value),
                "{}",
                field.name
            );
        }
    }
    let past = u16::try_from(table.len()).unwrap();
    assert_eq!(synth7::interface::parameter(&voice, &functions, 0, past), None);
    // Operator 1's output level is setting 16 and voice parameter 121;
    // the algorithm is setting 134 and voice parameter 134.
    assert_eq!(synth7::interface::parameter_of(16), Some(synth7::sysex::Parameter::Voice(121)));
    assert_eq!(synth7::interface::parameter_of(134), Some(synth7::sysex::Parameter::Voice(134)));
}

// Verifies S6581-11: each of the synth6581 family's settings writes the
// register of its identifier, the three control registers last, and the
// last three settings are a second write to those control registers.
#[test]
fn the_synth6581_familys_settings_are_its_registers() {
    let table = fields(KINDS[0]);
    let registers: Vec<u8> = (0_u16..)
        .take(table.len())
        .map(|number| synth6581::interface::register_of_parameter(number).unwrap())
        .collect();
    assert_eq!(
        registers,
        [0, 1, 2, 3, 5, 6, 7, 8, 9, 10, 12, 13, 14, 15, 16, 17, 19, 20, 21, 22, 23, 24, 4, 11, 18, 4, 11, 18]
    );
    assert_eq!(synth6581::interface::register_of_parameter(u16::try_from(table.len()).unwrap()), None);
}

// Verifies S303-19: synth303's eight settings are its patch's bytes in
// order, the WAVEFORM switch the ordinal of its position.
#[test]
fn synth303s_settings_are_its_patch_bytes() {
    use synth303::interface::{Patch, Waveform};
    let names: Vec<&str> = fields(KINDS[11]).iter().map(|field| field.name).collect();
    assert_eq!(names, ["tuning", "cutoff", "resonance", "env_mod", "decay", "accent_level", "waveform", "volume"]);
    let patch = Patch {
        tuning: 1,
        cutoff: 2,
        resonance: 3,
        env_mod: 4,
        decay: 5,
        accent: 6,
        waveform: Waveform::Square,
        volume: 7,
    };
    let read: Vec<i32> = (0..8).map(|number| synth303::interface::parameter(&patch, number).unwrap()).collect();
    assert_eq!(read, [1, 2, 3, 4, 5, 6, 1, 7]);
}

// Verifies DEC-7904 item 1g: synth303's ACCENT knob and synth808's
// ACCENT LEVEL knob are both `accent_level`, at the numbers they had, so
// that neither is taken for a step's accent flag; no setting is `accent`.
#[test]
fn dec_7904_the_accent_knobs_are_accent_level() {
    assert_eq!(fields(KINDS[11])[5].name, "accent_level");
    assert_eq!(fields(KINDS[12])[21].name, "accent_level");
    for kind in KINDS {
        assert!(fields(kind).iter().all(|field| field.name != "accent"), "{}", kind.name);
    }
}
