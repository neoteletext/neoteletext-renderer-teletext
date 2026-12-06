//! Every family's patch both ways through its interface alone (DEC-7904,
//! "patches built from named settings and read back to them"): a patch
//! built from named settings on the default patch, packed into the
//! family's own patch bytes, checked back by the family's own check, reads
//! every setting back as it was set. synth80's preset tones are reachable
//! the same way.

// Only the interface is used: what a program that plays nothing has.
#![cfg(feature = "interface")]
#![allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test reports a failure by panicking, on data it built to a known size"
)]

use neoteletext_audio_devices::midi::{PatchField, SettingError};
use neoteletext_audio_devices::{synth7, synth8, synth80, synth106, synth303, synth808, synth6581};

/// The named settings a round trip sets: every setting of `table` that
/// `takes` takes, by name, at a value that is not its default (its
/// greatest, or its least where the greatest is the default), and then at
/// a third of its way, so that a setting packed into the wrong place reads
/// back wrong.
fn named(table: &'static [PatchField], default: impl Fn(u16) -> Option<i32>) -> [Vec<(&'static str, i32)>; 2] {
    let far = (0_u16..)
        .zip(table)
        .map(|(number, field)| {
            let value = if default(number) == Some(field.greatest) { field.least } else { field.greatest };
            (field.name, value)
        })
        .collect();
    let between = table.iter().map(|field| (field.name, field.least + (field.greatest - field.least) / 3)).collect();
    [far, between]
}

/// `settings` less those no patch holds, which `live` names by number:
/// synth8's key mode, split point and arpeggio, synth106's portamento and
/// synth60's arpeggio, set by their messages alone (DEC-7904 item 11).
fn held(
    settings: Vec<(&'static str, i32)>,
    table: &[PatchField],
    live: impl Fn(u16) -> bool,
) -> Vec<(&'static str, i32)> {
    settings.into_iter().filter(|&(name, _)| !live(number(table, name))).collect()
}

/// The number of the setting named `name` in `table`.
fn number(table: &[PatchField], name: &str) -> u16 {
    u16::try_from(table.iter().position(|field| field.name == name).unwrap()).unwrap()
}

/// Builds a patch from `settings` on `patch` with `set`, packs and checks
/// it with `through`, and checks that `get` reads every setting back.
fn round_trip<P>(
    family: &str,
    table: &[PatchField],
    mut patch: P,
    settings: &[(&str, i32)],
    set: impl Fn(&mut P, u16, i32) -> Result<(), SettingError>,
    through: impl Fn(&P) -> P,
    get: impl Fn(&P, u16) -> Option<i32>,
) {
    for &(name, value) in settings {
        set(&mut patch, number(table, name), value)
            .unwrap_or_else(|error| panic!("{family} {name} = {value}: {error:?}"));
    }
    let back = through(&patch);
    for &(name, value) in settings {
        assert_eq!(get(&back, number(table, name)), Some(value), "{family} {name} through its patch bytes");
    }
}

// Verifies DEC-7904 for synth303 (S303-19), synth808 (S808-16), synth8
// (S8-23) and synth80 (S80-33): each setting set by name survives the
// family's patch bytes.
#[test]
fn the_patches_of_one_byte_a_setting_go_both_ways() {
    use neoteletext_audio_devices::synth808::interface as s808;
    use neoteletext_audio_devices::{synth8::interface as s8, synth80::interface as s80, synth303::interface as s303};
    for settings in named(&s303::PARAMETERS, s303::default_value) {
        let through = |patch: &synth303::Patch| s303::check_patch(&s303::pack_patch(patch)).unwrap();
        let table = &s303::PARAMETERS;
        round_trip(
            "synth303",
            table,
            synth303::Patch::DEFAULT,
            &settings,
            s303::set_parameter,
            through,
            s303::parameter,
        );
    }
    for settings in named(&s808::PARAMETERS, s808::default_value) {
        let through = |patch: &synth808::Patch| s808::check_patch(&s808::pack_patch(patch)).unwrap();
        let table = &s808::PARAMETERS;
        round_trip(
            "synth808",
            table,
            synth808::Patch::DEFAULT,
            &settings,
            s808::set_parameter,
            through,
            s808::parameter,
        );
    }
    for settings in named(&s8::PARAMETERS, s8::default_value)
        .map(|settings| held(settings, &s8::PARAMETERS, |number| s8::live_controller(number).is_some()))
    {
        let through = |patch: &synth8::Patch| s8::check_patch(&s8::pack_patch(patch)).unwrap();
        round_trip(
            "synth8",
            &s8::PARAMETERS,
            synth8::Patch::DEFAULT,
            &settings,
            s8::set_parameter,
            through,
            s8::parameter,
        );
    }
    for settings in named(&s80::PARAMETERS, s80::default_value) {
        let through = |patch: &synth80::Patch| s80::check_patch(&s80::pack_patch(patch)).unwrap();
        let table = &s80::PARAMETERS;
        round_trip("synth80", table, synth80::Patch::DEFAULT, &settings, s80::set_parameter, through, s80::parameter);
    }
}

// Verifies DEC-7904 for synth106 and synth60 (their patch dumps, S106-18
// and S106-31), synthD (its 60 values, SD-22) and the synth53 family (its
// edit buffer dump, S53-47): each setting set by name survives the
// family's patch bytes.
#[test]
fn the_packed_patches_go_both_ways() {
    use neoteletext_audio_devices::{synth53::interface as s53, synth106::interface as s106, synthd::interface as sd};
    for model in [synth106::Model::Synth106, synth106::Model::Synth60] {
        let table = s106::parameters(model);
        for settings in named(table, |number| s106::default_value(model, number))
            .map(|settings| held(settings, table, |number| s106::is_live(model, number)))
        {
            let through = |patch: &synth106::Patch| {
                let mut out = [0; s106::MOST_PATCH_BYTES];
                let length = s106::pack_patch(model, patch, 0, 0, &mut out);
                s106::check_patch(model, &out[..length]).unwrap()
            };
            let set = |patch: &mut synth106::Patch, number, value| s106::set_parameter(model, patch, number, value);
            let get = |patch: &synth106::Patch, number| s106::parameter(model, patch, number);
            round_trip("synth106", table, synth106::Patch::default_for(model), &settings, set, through, get);
        }
    }
    for settings in named(&sd::PARAMETERS, sd::default_value) {
        let through = |values: &[u8; sd::PATCH_BYTES]| {
            sd::check_patch(values).unwrap();
            <[u8; sd::PATCH_BYTES]>::try_from(sd::pack_patch(&sd::check_patch(values).unwrap()).as_slice()).unwrap()
        };
        round_trip("synthd", &sd::PARAMETERS, sd::DEFAULT_PATCH, &settings, sd::set_parameter, through, sd::parameter);
    }
    for variant in [s53::Variant::Synth53, s53::Variant::Synth52, s53::Variant::Synth51] {
        for settings in named(&s53::PARAMETERS, |number| s53::default_value(variant, number)) {
            let through = |program: &s53::Program| s53::check_patch(&s53::edit_buffer_dump(program)).unwrap();
            let program = s53::Program::default_for(variant);
            round_trip("synth53", &s53::PARAMETERS, program, &settings, s53::set_parameter, through, s53::parameter);
        }
    }
}

// Verifies DEC-7904 for synth7 (S7-38, S7-43): every voice parameter set
// by name survives the single-voice dump; the operator switch and the
// function parameters, which no dump carries, are set and read back on
// the part's voice and functions.
#[test]
fn synth7s_voice_and_functions_go_both_ways() {
    use synth7::interface::{
        PARAMETERS, check_patch, default_value, pack_patch, parameter, parameter_of, set_parameter,
    };
    use synth7::sysex::Parameter;
    /// The operator switch, voice parameter 155 (S7-30).
    const OPERATOR_SWITCH: u16 = 155;
    for settings in named(&PARAMETERS, default_value) {
        let mut voice = synth7::Patch::DEFAULT;
        let mut functions = synth7::Functions::DEFAULT;
        for &(name, value) in &settings {
            set_parameter(&mut voice, &mut functions, number(&PARAMETERS, name), value).unwrap();
        }
        let back = check_patch(&pack_patch(&voice, 0)).unwrap();
        let operators_on = voice.parameter(OPERATOR_SWITCH).unwrap();
        for &(name, value) in &settings {
            let number = number(&PARAMETERS, name);
            let dumped = matches!(parameter_of(number), Some(Parameter::Voice(voice)) if voice != OPERATOR_SWITCH);
            let read = if dumped { &back } else { &voice };
            assert_eq!(parameter(read, &functions, operators_on, number), Some(value), "synth7 {name}");
        }
    }
}

// Verifies DEC-7904 for the synth6581 family (S6581-50): every register a
// patch holds, set by name, survives the full register update; a second
// write to a control register, which no patch holds, is refused and reads
// the register's first write.
#[test]
fn the_synth6581_familys_registers_go_both_ways() {
    use synth6581::interface::{PARAMETERS, Patch, check_patch, default_value, pack_patch, parameter, set_parameter};
    /// The identifiers a full register update holds, 0 to 24 (S6581-11).
    const IN_A_PATCH: usize = 25;
    for settings in named(&PARAMETERS, default_value) {
        let settings: Vec<_> = settings.into_iter().take(IN_A_PATCH).collect();
        let through = |patch: &Patch| check_patch(&pack_patch(patch)).unwrap();
        round_trip("synth6581", &PARAMETERS, Patch::default(), &settings, set_parameter, through, parameter);
    }
    let mut patch = Patch::default();
    let control = number(&PARAMETERS, "voice1_control");
    let second = number(&PARAMETERS, "voice1_control_second");
    set_parameter(&mut patch, control, 0x41).unwrap();
    assert_eq!(set_parameter(&mut patch, second, 0x40), Err(SettingError::NoSuchSetting));
    assert_eq!(parameter(&patch, second), Some(0x41));
}

// Verifies S80-42 and DEC-7904: synth80's 22 preset tones are reachable
// through the interface alone, each by its button's name; a patch of a
// preset's tone in both channels survives its bytes, and reads every
// lever of channel I as channel II's, the same tone.
#[test]
fn synth80s_presets_are_in_the_interface() {
    use synth80::interface::{PARAMETERS, PRESETS, check_patch, pack_patch, parameter, preset};
    /// The presets: eleven buttons for each channel.
    const PRESET_COUNT: usize = 22;
    assert_eq!(PRESETS.len(), PRESET_COUNT);
    let mut differ = 0;
    for (name, tone) in PRESETS {
        assert_eq!(preset(name), Some(tone), "{name}");
        let patch = synth80::Patch::with_tones(tone, tone);
        let back = check_patch(&pack_patch(&patch)).unwrap();
        assert_eq!(back, patch, "{name}");
        for field in PARAMETERS.iter().filter(|field| field.name.starts_with("channel_1_")) {
            let other = field.name.replacen("channel_1_", "channel_2_", 1);
            assert_eq!(
                parameter(&back, number(&PARAMETERS, field.name)),
                parameter(&back, number(&PARAMETERS, &other)),
                "{name} {}",
                field.name
            );
        }
        differ += usize::from(patch != synth80::Patch::DEFAULT);
    }
    assert_eq!(differ, PRESET_COUNT, "every preset is a tone of its own, not the default");
    assert_eq!(preset("NO SUCH BUTTON"), None);
}
