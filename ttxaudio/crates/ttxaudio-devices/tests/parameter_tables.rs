//! Every family's table of settings describes each setting fully: a panel
//! section of the real device, a unit that agrees with the setting's
//! values, and a default inside its range, read from the family's default
//! patch.

// Every family's table is held here; each is built only with its feature.
#![cfg(all(
    feature = "synth6581",
    feature = "synth7",
    feature = "synth106",
    feature = "synthd",
    feature = "synth53",
    feature = "synth8",
    feature = "synth80",
    feature = "synth303",
    feature = "synth808",
    feature = "tapeecho",
    feature = "hallreverb",
    feature = "bandvocoder"
))]
#![allow(clippy::panic, reason = "a test fails by panicking")]

use ttxaudio_devices::effects::interface as effects;
use ttxaudio_devices::midi::{PatchField, Unit};
use ttxaudio_devices::{synth7, synth8, synth53, synth80, synth106, synth303, synth808, synth6581, synthd};

/// A family's name, its table, and its default reader.
type Table = (&'static str, &'static [PatchField], Box<dyn Fn(u16) -> Option<i32>>);

fn tables() -> Vec<Table> {
    let mut tables: Vec<Table> = vec![
        ("synth6581", &synth6581::interface::PARAMETERS, Box::new(synth6581::interface::default_value)),
        ("synth7", &synth7::interface::PARAMETERS, Box::new(synth7::interface::default_value)),
        ("synthd", &synthd::interface::PARAMETERS, Box::new(synthd::interface::default_value)),
        ("synth8", &synth8::interface::PARAMETERS, Box::new(synth8::interface::default_value)),
        ("synth80", &synth80::interface::PARAMETERS, Box::new(synth80::interface::default_value)),
        ("synth303", &synth303::interface::PARAMETERS, Box::new(synth303::interface::default_value)),
        ("synth808", &synth808::interface::PARAMETERS, Box::new(synth808::interface::default_value)),
    ];
    for model in [synth106::Model::Synth106, synth106::Model::Synth60] {
        tables.push((
            "synth106",
            synth106::interface::parameters(model),
            Box::new(move |number| synth106::interface::default_value(model, number)),
        ));
    }
    for variant in [synth53::interface::Variant::Synth53, synth53::interface::Variant::Synth52] {
        tables.push((
            "synth53",
            &synth53::interface::PARAMETERS,
            Box::new(move |number| synth53::interface::default_value(variant, number)),
        ));
    }
    for kind in effects::KINDS {
        tables.push((
            "effect",
            effects::parameters(kind),
            Box::new(move |number| effects::default_value(kind, number)),
        ));
    }
    tables
}

#[test]
fn every_setting_names_its_panel_section() {
    for (family, table, _) in tables() {
        for field in table {
            assert!(!field.group.is_empty(), "{family}'s {} names no panel section", field.name);
            assert!(field.group.trim() == field.group, "{family}'s {}: {:?}", field.name, field.group);
        }
    }
}

#[test]
fn a_setting_with_choices_is_a_choice_and_a_choice_has_choices() {
    for (family, table, _) in tables() {
        for field in table {
            assert_eq!(
                field.unit == Unit::Choice,
                !field.values.is_empty(),
                "{family}'s {}: unit {:?} with {} choices",
                field.name,
                field.unit,
                field.values.len()
            );
        }
    }
}

#[test]
fn every_default_is_inside_its_settings_range() {
    for (family, table, default) in tables() {
        for (number, field) in (0..).zip(table) {
            let value = default(number).unwrap_or_else(|| panic!("{family}'s {} has no default", field.name));
            assert!(field.check(value).is_ok(), "{family}'s {} defaults to {value}", field.name);
        }
        let past = u16::try_from(table.len()).unwrap_or(u16::MAX);
        assert_eq!(default(past), None, "{family} gives a default past its table");
    }
}
