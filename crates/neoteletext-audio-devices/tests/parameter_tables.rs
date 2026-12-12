//! Every family's table of settings describes each setting fully: a panel
//! section of the real device, a unit that agrees with the setting's
//! values, a default inside its range, read from the family's default
//! patch, whether it is settable while playing and whether it is inert,
//! its priority, and its law where the family's document states one in
//! integers (DEC-7904).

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

use neoteletext_audio_devices::effects::interface as effects;
use neoteletext_audio_devices::midi::{Law, PatchField, Priority, Unit};
use neoteletext_audio_devices::{synth7, synth8, synth53, synth80, synth106, synth303, synth808, synth6581, synthd};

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
            kind.name(),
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

/// An on-off switch is a [`Unit::Switch`], not a choice whose positions are
/// named for off and on: the Juno tables gave their pulse, sawtooth,
/// sub-oscillator, portamento and arpeggio switches as choices of "false"
/// and "true" (TODO-7979 item 6), which scripts then had to name as text.
#[test]
fn no_choice_names_its_positions_off_and_on() {
    const OFF_ON: [[&str; 2]; 3] = [["false", "true"], ["off", "on"], ["no", "yes"]];
    for (family, table, _) in tables() {
        for field in table {
            assert!(
                !OFF_ON.iter().any(|names| field.values == names.as_slice()),
                "{family}'s {} is an on-off switch given as a choice of {:?}",
                field.name,
                field.values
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

/// The names of the settings of every table that `pick` picks, as
/// `family name` pairs.
fn picked(pick: impl Fn(&PatchField) -> bool) -> Vec<(&'static str, &'static str)> {
    let mut found: Vec<_> = tables()
        .into_iter()
        .flat_map(|(family, table, _)| table.iter().filter(|field| pick(field)).map(move |field| (family, field.name)))
        .collect();
    found.dedup();
    found
}

// Verifies DEC-7904 (the descriptions' `inert`) and HR-5: the hall
// reverb's size is the one setting accepted that changes no sample.
#[test]
fn the_hall_reverbs_size_alone_is_inert() {
    assert_eq!(picked(|field| field.inert.is_some()), [("hallreverb", "size")]);
}

// Verifies HR-5 and script-api.md section 3.5.4 (gap M3): an inert
// setting publishes why it changes nothing, in HR-5's own words, not a
// bare yes or no, so a page can tell the viewer why the knob is dead.
#[test]
fn an_inert_setting_says_why_in_its_documents_words() {
    let size = effects::HALLREVERB_PARAMETERS.iter().find(|field| field.name == "size");
    assert_eq!(size.and_then(|field| field.inert), Some("accepted and changes nothing: the size is fixed at 0.80"));
    assert_eq!(effects::SIZE_INERT, "accepted and changes nothing: the size is fixed at 0.80");
}

// Verifies DEC-7904 (the descriptions' `settable`), TE-3 and TE-10: the
// tape echo's tape length alone is read only at the start, and the
// effects' table of controllers says the same of every setting.
#[test]
fn the_tape_length_alone_is_set_only_at_the_start() {
    assert_eq!(picked(|field| !field.settable), [("tapeecho", "tape_length")]);
    for kind in effects::KINDS {
        for (field, setting) in effects::parameters(kind).iter().zip(effects::settings(kind)) {
            assert_eq!(field.settable, setting.settable_after_start(), "{} {}", kind.name(), field.name);
        }
    }
}

// Verifies DEC-7904 (the descriptions' `priority`): every table names a
// few main controls, never all, and the rest are ordinary; the TB-303's
// are the five the review names.
#[test]
fn every_family_names_a_few_main_controls() {
    /// The most main controls a family names: a small panel's worth.
    const MOST_MAIN: usize = 8;
    for (family, table, _) in tables() {
        let main = table.iter().filter(|field| field.priority == Priority::Main).count();
        assert!((1..=MOST_MAIN).contains(&main) && main < table.len(), "{family} names {main} main controls");
    }
    let synth303: Vec<_> = synth303::interface::PARAMETERS
        .iter()
        .filter(|field| field.priority == Priority::Main)
        .map(|field| field.name)
        .collect();
    assert_eq!(synth303, ["cutoff", "resonance", "env_mod", "decay", "accent_level"]);
    assert!(Priority::Main < Priority::Ordinary, "the main controls sort first");
}

/// The whole amounts a unit's laws may give, least and greatest: the
/// physical span of any control of these devices.
fn sensible(unit: Unit) -> (i64, i64) {
    match unit {
        Unit::Milliseconds => (0, 20_000),
        Unit::Percent => (0, 120),
        Unit::Decibels => (-120, 0),
        Unit::Cents => (-1_200, 1_200),
        Unit::Octaves => (-5, 5),
        Unit::Semitones => (-24, 24),
        Unit::Count => (1, 32),
        Unit::Divisions => (0, 10),
        Unit::Samples => (0, 32),
        other => panic!("no law is published in {other:?}"),
    }
}

// Verifies DEC-7904 (the descriptions' `law`): every published law has a
// unit with a physical span, a fraction and a denominator of at least 1,
// gives an amount inside that span at the setting's least and greatest
// values and every value between that is on, rises with the value, and
// gives none below the value it turns on at; and every setting whose unit
// is a physical amount publishes its law.
#[test]
fn every_law_stays_inside_its_units_span() {
    for (family, table, _) in tables() {
        for field in table {
            let Law::Linear(law) = field.law else {
                assert!(
                    !matches!(field.unit, Unit::Milliseconds | Unit::Percent | Unit::Semitones | Unit::Cents),
                    "{family} {} is in {:?} and has no law",
                    field.name,
                    field.unit
                );
                continue;
            };
            assert!(law.fraction >= 1 && law.denominator >= 1, "{family} {}", field.name);
            let (least, greatest) = sensible(law.unit);
            let mut before = None;
            for value in field.least..=field.greatest {
                let amount = field.law.amount(value);
                if value < law.on_from {
                    assert_eq!(amount, None, "{family} {} = {value} is off", field.name);
                    continue;
                }
                let amount = amount.unwrap_or_else(|| panic!("{family} {} = {value}", field.name));
                let fraction = i64::from(law.fraction);
                assert!(
                    (least * fraction..=greatest * fraction).contains(&amount),
                    "{family} {} = {value}: {amount} ÷ {fraction} {:?}",
                    field.name,
                    law.unit
                );
                assert!(before.is_none_or(|before| amount >= before), "{family} {} falls at {value}", field.name);
                before = Some(amount);
            }
        }
    }
}

/// The law of the setting `name` in `table`.
fn law(table: &[PatchField], name: &str) -> Law {
    table.iter().find(|field| field.name == name).unwrap_or_else(|| panic!("{name}")).law
}

// Verifies the laws against the figures the documents give: TE-3's
// feedback held at 120 %, its tape of 4.0 s at 7 and its hiss of −90
// dBFS at 1; BV-3's gate of −84 dBFS at 24, its detune of 5.9 cents at
// 25 and its formant shift of an octave up at 128; SD-18's middle and
// ends and its AMOUNT OF CONTOUR; SD-19's 50 at 64; S7-8's transpose; and
// S53-42's unison count and detune.
#[test]
fn the_laws_give_the_documents_figures() {
    use effects::Kind;
    let echo = effects::parameters(Kind::TapeEcho);
    assert_eq!(law(echo, "feedback").amount(127), Some(120));
    assert_eq!(law(echo, "tape_length").amount(7), Some(4_000));
    assert_eq!(law(echo, "time").amount(5), Some(20), "held to 20 ms");
    assert_eq!((law(echo, "hiss").amount(0), law(echo, "hiss").amount(1)), (None, Some(-900)));
    let vocoder = effects::parameters(Kind::BandVocoder);
    assert_eq!(law(vocoder, "gate").amount(24), Some(-168), "−84 dB in halves");
    assert_eq!(law(vocoder, "detune").amount(25), Some(59), "5.9 cents in tenths");
    assert_eq!(
        (law(vocoder, "formant_shift").amount(64), law(vocoder, "formant_shift").amount(127)),
        (Some(0), Some(63))
    );
    let pairs = &synthd::interface::PARAMETERS;
    assert_eq!(law(pairs, "cutoff_frequency").amount(8_192), Some(0));
    assert_eq!((law(pairs, "tune").amount(0), law(pairs, "tune").amount(16_383)), (Some(-242), Some(242)));
    let contour = law(pairs, "amount_of_contour");
    assert_eq!(
        [contour.amount(0), contour.amount(8_191), contour.amount(8_192), contour.amount(16_383)],
        [Some(0), Some(0), Some(0), Some(100)]
    );
    assert_eq!(law(pairs, "modulation_mix").amount(64), Some(50));
    assert_eq!(law(pairs, "loudness_attack_time").amount(16_383), Some(10_000));
    let fm = &synth7::interface::PARAMETERS;
    assert_eq!([0, 24, 48].map(|value| law(fm, "transpose").amount(value)), [Some(-24), Some(0), Some(24)]);
    let synth53 = &synth53::interface::PARAMETERS;
    assert_eq!([0, 4, 10].map(|value| law(synth53, "unison_voice_count").amount(value)), [Some(1), Some(5), Some(5)]);
    assert_eq!(law(synth53, "unison_detune").amount(7), Some(21));
    // A curve the documents state in no integer law publishes none.
    assert_eq!(law(effects::parameters(Kind::HallReverb), "decay"), Law::None);
    assert_eq!(law(&synth303::interface::PARAMETERS, "cutoff"), Law::None);
}

// Verifies BV-3 and script-api.md section 3.5.7: the vocoder's band count
// is a choice whose positions are named by the counts, as every other
// setting a script chooses by name is a choice, so that `set("bands",
// "20")` means 20 bands; each position is sent as the first value of its
// range of controller 104, so that the kernel plays the count the position
// names; and the start, BV-3's 74, is 20 bands. It was a position of 0 to
// 127 (DEC-8003 item 7), which a script setting the count 20 heard as 8.
#[test]
fn the_vocoders_band_count_is_a_choice_of_its_counts() {
    use neoteletext_audio_devices::effects::Kernel;
    use neoteletext_audio_devices::effects::bandvocoder::{self, BandVocoder};
    use neoteletext_audio_devices::midi::Outcome;
    let kind = effects::Kind::BandVocoder;
    let (number, _) = effects::setting(kind, "bands").unwrap_or_else(|| panic!("the vocoder has a band count"));
    let field = effects::parameters(kind).get(usize::from(number)).unwrap_or_else(|| panic!("bands"));
    assert_eq!(field.unit, Unit::Choice);
    assert_eq!(field.values, ["8", "12", "16", "20", "24", "32"]);
    assert_eq!(field.values, effects::BAND_COUNTS);
    assert_eq!(effects::default_value(kind, number), Some(3), "BV-3: 74, 20 bands");
    let mut sent = Vec::new();
    for (position, name) in (0..).zip(field.values) {
        let (messages, count) = effects::set_messages(kind, number, position).unwrap_or_else(|| panic!("{name}"));
        assert_eq!(count, 1, "{name}");
        let message = messages.first().copied().unwrap_or_else(|| panic!("{name}"));
        assert_eq!(message.data1, bandvocoder::BANDS, "{name}");
        sent.push(message.data2);
        let mut vocoder = BandVocoder::<[i16; 0], [i32; 0]>::new(&(), [], [])
            .unwrap_or_else(|| panic!("the vocoder takes no storage"));
        assert_eq!(vocoder.control(message.data1, message.data2), Outcome::Applied, "{name}");
        assert_eq!(vocoder.band_count().to_string(), *name, "the kernel plays the count {name} names");
    }
    assert_eq!(sent, effects::BAND_RANGES_FROM, "each count is sent as its range's first value");
    assert_eq!(sent, [0, 22, 43, 64, 85, 106]);
    assert_eq!(effects::set_messages(kind, number, 6), None, "six counts");
}
