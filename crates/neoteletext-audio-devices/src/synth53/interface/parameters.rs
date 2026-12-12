//! The synth53 family's settings: the program parameters a program
//! change, a dump or a non-registered parameter number sets (S53-21,
//! S53-23), every one but parameter 20, which the family does not name, so
//! settings 0 to 19 are program parameters 0 to 19, settings 20 to 63
//! program parameters 21 to 64, and the last two program parameters 86 and
//! 87. A number is never reused or reordered, and new settings are added at
//! the end.

use super::{PROGRAM_RANGES, Program};
use crate::midi::{
    DATA_MAX, Linear, MOST_SETTING_CHANNEL_MESSAGES, PatchField, SettingError, SettingMessages, Unit, control_change,
    controller,
};

/// How many settings: every program parameter but parameter 20.
pub const PARAMETER_COUNT: usize = PROGRAM_RANGES.len() - 1;
const _: () = assert!(PARAMETER_COUNT == 66);

/// The 2020 instrument's panel section of the first oscillator (User's
/// Guide 1.3, page 17, the panel drawing; the operation manual, section 2-3).
const OSCILLATOR_A: &str = "OSCILLATOR A";
/// The second oscillator's section (User's Guide, page 17; operation
/// manual, section 2-4).
const OSCILLATOR_B: &str = "OSCILLATOR B";
/// The mixer's section (User's Guide, page 21).
const MIXER: &str = "MIXER";
/// The filter's section, its envelope's four knobs inside it (User's Guide,
/// page 23, the panel drawing); the velocity switch's filter half is a
/// "Filter Envelope Control" (page 26).
const FILTER: &str = "FILTER";
/// The amplifier's envelope section (User's Guide, page 28); the velocity
/// switch's amplifier half is one of its controls (page 30).
const AMPLIFIER: &str = "AMPLIFIER";
/// The low-frequency oscillator's section (User's Guide, page 31).
const LFO: &str = "LFO";
/// The modulation wheel's routing section (User's Guide, page 31).
const WHEEL_MOD: &str = "WHEEL-MOD";
/// The polyphonic modulation section (User's Guide, page 34).
const POLY_MOD: &str = "POLY-MOD";
/// The release switch, unison and glide, which the operation manual of the
/// instrument modelled (CM1000D, section 2-8) groups under this heading;
/// unison's voice count, detune, chord and key priority are set through
/// the UNISON switch on the 2020 instrument (User's Guide, pages 40, 41
/// and 45).
const MISCELLANEOUS: &str = "MISCELLANEOUS";
/// The VINTAGE knob, a control of its own (User's Guide, page 36).
const VINTAGE: &str = "VINTAGE";
/// The AFTERTOUCH switch, a control of its own (User's Guide, page 38).
const AFTERTOUCH: &str = "AFTERTOUCH";
/// The wheels, whose range is set per program (operation manual, section
/// 1-4; User's Guide, page 37).
const WHEELS: &str = "PITCH AND MOD WHEELS";

/// The greatest unison count value that adds a voice: 4, five voices,
/// all synth5x has (S53-42 item 1).
const UNISON_MOST_VALUE: i32 = 4;
/// The cents each detune step spreads the voices either way (S53-42 item
/// 2).
const UNISON_DETUNE_CENTS: i32 = 3;

/// FILTER KEYBOARD TRACK, "OFF/HALF/FULL", values 0 to 2 in that order
/// (S53-27's table, section 6.3, parameter 19).
const KEYBOARD_TRACKS: [&str; 3] = ["off", "half", "full"];
/// RETRIGGER AND UNISON, unison's key priority: "Low note priority (LO)",
/// "Low note retrigger (`LOr`)", "Last note priority (LAS)", "Last note
/// priority retrigger (`LAr`)", values 0 to 3 in that order (S53-27's table,
/// parameter 87; S53-42).
const KEY_PRIORITIES: [&str; 4] = ["low_note", "low_note_retrigger", "last_note", "last_note_retrigger"];

/// The settings.
///
/// Every knob is `Unit::Position`: a value is a dial step, 120 the dial's
/// 10, and the family's law turns the step into hertz, seconds or a level
/// along its curve (S53-35, S53-36; `law.rs`). Every 0 to 1 setting is a
/// switch the panel lights, off at 0 and on at 1 (S53-37: a switch is on
/// for any value but 0). The stepped settings below the knobs (unison's
/// count, detune and notes, the pitch wheel's range) are `Unit::Position`
/// too: each is a value the family reads through a law (count v + 1, ±3d
/// cents, v + 1 semitones), never the amount itself (S53-8, S53-41,
/// S53-42); the key priority and the filter's keyboard tracking are
/// choices named as the User's Guide names their values.
pub const PARAMETERS: [PatchField; PARAMETER_COUNT] = [
    PatchField::range("osc_a_frequency", 0, 120).group(OSCILLATOR_A),
    PatchField::range("osc_b_frequency", 0, 120).group(OSCILLATOR_B),
    PatchField::range("osc_b_fine_tune", 0, 127).group(OSCILLATOR_B),
    PatchField::range("osc_a_saw", 0, 1).unit(Unit::Switch).group(OSCILLATOR_A),
    PatchField::range("osc_a_square", 0, 1).unit(Unit::Switch).group(OSCILLATOR_A),
    PatchField::range("osc_b_saw", 0, 1).unit(Unit::Switch).group(OSCILLATOR_B),
    PatchField::range("osc_b_tri", 0, 1).unit(Unit::Switch).group(OSCILLATOR_B),
    PatchField::range("osc_b_square", 0, 1).unit(Unit::Switch).group(OSCILLATOR_B),
    PatchField::range("osc_a_pulse_width", 0, 120).group(OSCILLATOR_A),
    PatchField::range("osc_b_pulse_width", 0, 120).group(OSCILLATOR_B),
    PatchField::range("osc_sync", 0, 1).unit(Unit::Switch).group(OSCILLATOR_A),
    PatchField::range("osc_b_low_freq", 0, 1).unit(Unit::Switch).group(OSCILLATOR_B),
    PatchField::range("osc_b_keyboard", 0, 1).unit(Unit::Switch).group(OSCILLATOR_B),
    PatchField::range("glide_rate", 0, 120).group(MISCELLANEOUS),
    PatchField::range("osc_a_level", 0, 120).group(MIXER),
    PatchField::range("osc_b_level", 0, 120).group(MIXER),
    PatchField::range("noise_level", 0, 120).group(MIXER),
    PatchField::range("cutoff", 0, 120).group(FILTER).main(),
    PatchField::range("resonance", 0, 120).group(FILTER).main(),
    PatchField::choice("filter_keyboard_track", &KEYBOARD_TRACKS).group(FILTER),
    PatchField::range("lfo_frequency", 0, 120).group(LFO),
    PatchField::range("lfo_initial_amount", 0, 120).group(LFO),
    PatchField::range("lfo_saw", 0, 1).unit(Unit::Switch).group(LFO),
    PatchField::range("lfo_tri", 0, 1).unit(Unit::Switch).group(LFO),
    PatchField::range("lfo_square", 0, 1).unit(Unit::Switch).group(LFO),
    PatchField::range("lfo_source_mix", 0, 120).group(WHEEL_MOD),
    PatchField::range("lfo_freq_a", 0, 1).unit(Unit::Switch).group(WHEEL_MOD),
    PatchField::range("lfo_freq_b", 0, 1).unit(Unit::Switch).group(WHEEL_MOD),
    PatchField::range("lfo_freq_pw_a", 0, 1).unit(Unit::Switch).group(WHEEL_MOD),
    PatchField::range("lfo_freq_pw_b", 0, 1).unit(Unit::Switch).group(WHEEL_MOD),
    PatchField::range("lfo_filter", 0, 1).unit(Unit::Switch).group(WHEEL_MOD),
    PatchField::range("poly_mod_filt_env_amount", 0, 127).group(POLY_MOD).main(),
    PatchField::range("poly_mod_osc_b_amount", 0, 120).group(POLY_MOD),
    PatchField::range("poly_mod_freq_a", 0, 1).unit(Unit::Switch).group(POLY_MOD),
    PatchField::range("poly_mod_pw", 0, 1).unit(Unit::Switch).group(POLY_MOD),
    PatchField::range("poly_mod_filter", 0, 1).unit(Unit::Switch).group(POLY_MOD),
    PatchField::range("vintage", 0, 127).group(VINTAGE),
    PatchField::range("aftertouch_to_filter", 0, 1).unit(Unit::Switch).group(AFTERTOUCH),
    PatchField::range("aftertouch_to_lfo", 0, 1).unit(Unit::Switch).group(AFTERTOUCH),
    PatchField::range("env_filter_amount", 0, 120).group(FILTER).main(),
    PatchField::range("velocity_to_filter", 0, 1).unit(Unit::Switch).group(FILTER),
    PatchField::range("velocity_to_amp", 0, 1).unit(Unit::Switch).group(AMPLIFIER),
    PatchField::range("attack_filter", 0, 120).group(FILTER),
    PatchField::range("attack_vca", 0, 120).group(AMPLIFIER),
    PatchField::range("decay_filter", 0, 120).group(FILTER).main(),
    PatchField::range("decay_vca", 0, 120).group(AMPLIFIER),
    PatchField::range("sustain_filter", 0, 120).group(FILTER),
    PatchField::range("sustain_vca", 0, 120).group(AMPLIFIER),
    PatchField::range("release_filter", 0, 120).group(FILTER),
    PatchField::range("release_vca", 0, 120).group(AMPLIFIER),
    PatchField::range("release_switch", 0, 1).unit(Unit::Switch).group(MISCELLANEOUS),
    PatchField::range("unison", 0, 1).unit(Unit::Switch).group(MISCELLANEOUS),
    // v + 1 voices, values 5 to 10 all five (S53-42 item 1).
    PatchField::range("unison_voice_count", 0, 10)
        .group(MISCELLANEOUS)
        .law(Linear::new(Unit::Count, 1, 1, 1).held(0, UNISON_MOST_VALUE)),
    // The voices spread evenly over ±3d cents: the law is the spread
    // either way (S53-42 item 2).
    PatchField::range("unison_detune", 0, 7).group(MISCELLANEOUS).law(Linear::new(
        Unit::Cents,
        0,
        UNISON_DETUNE_CENTS,
        1,
    )),
    PatchField::range("unison_note_1", 0, 10).group(MISCELLANEOUS),
    PatchField::range("unison_note_2", 0, 10).group(MISCELLANEOUS),
    PatchField::range("unison_note_3", 0, 10).group(MISCELLANEOUS),
    PatchField::range("unison_note_4", 0, 10).group(MISCELLANEOUS),
    PatchField::range("unison_note_5", 0, 10).group(MISCELLANEOUS),
    PatchField::range("unison_note_6", 0, 10).group(MISCELLANEOUS),
    PatchField::range("unison_note_7", 0, 10).group(MISCELLANEOUS),
    PatchField::range("unison_note_8", 0, 10).group(MISCELLANEOUS),
    PatchField::range("unison_note_9", 0, 10).group(MISCELLANEOUS),
    PatchField::range("unison_note_10", 0, 10).group(MISCELLANEOUS),
    // v + 1 semitones (S53-8).
    PatchField::range("pitch_wheel_range", 0, 11).group(WHEELS).law(Linear::new(Unit::Semitones, 1, 1, 1)),
    PatchField::choice("retrigger_and_unison", &KEY_PRIORITIES).group(MISCELLANEOUS),
];

/// The program parameter that is none of the named settings.
const LEFT_OUT: u8 = 20;

/// The program parameter number of setting `number`, which a non-registered
/// parameter number selects (S53-23); `None` for a number past the table.
#[must_use]
pub fn program_parameter(number: u16) -> Option<u8> {
    let index = usize::from(number);
    if index >= PARAMETER_COUNT {
        return None;
    }
    // The table of program parameters is in ascending order of number, with
    // parameter 20 in it: the fields are its entries without that one.
    let mut named = PROGRAM_RANGES.iter().map(|&(parameter, _)| parameter).filter(|&parameter| parameter != LEFT_OUT);
    named.nth(index)
}

/// The value of setting `number` in `program`; `None` past the table.
#[must_use]
pub fn parameter(program: &Program, number: u16) -> Option<i32> {
    let field = PARAMETERS.get(usize::from(number))?;
    Some(field.hold(i32::from(program.get(program_parameter(number)?))))
}

/// Sets setting `number` of `program` to `value`.
///
/// # Errors
/// [`SettingError::NoSuchSetting`] past the table;
/// [`SettingError::OutOfRange`] for a value outside the setting's range.
pub fn set_parameter(program: &mut Program, number: u16, value: i32) -> Result<(), SettingError> {
    let field = PARAMETERS.get(usize::from(number)).ok_or(SettingError::NoSuchSetting)?;
    let parameter = program_parameter(number).ok_or(SettingError::NoSuchSetting)?;
    let value = u8::try_from(field.check(value)?).map_err(|_| SettingError::OutOfRange)?;
    if program.set(parameter, value) { Ok(()) } else { Err(SettingError::NoSuchSetting) }
}

/// The value setting `number` takes when nothing sets it: its value in the
/// default patch, which is the one place the default is defined; `None`
/// past the table.
#[must_use]
pub fn default_value(variant: super::Variant, number: u16) -> Option<i32> {
    parameter(&Program::default_for(variant), number)
}

/// The bits of a data byte: a 14-bit number's coarse part is its value
/// shifted down by them, its fine part its value masked to them (MIDI 1.0
/// 4.2, Table III, PDF 102).
const DATA_BITS: u32 = 7;
/// The messages that set a program parameter: the non-registered number's
/// two parts and the value's two (S53-22, S53-23).
const PARAMETER_MESSAGES: usize = 4;
// The longest of any family's: the bound of every setting's messages.
const _: () = assert!(PARAMETER_MESSAGES == MOST_SETTING_CHANNEL_MESSAGES);

/// The messages that set setting `number` to `value` on part `part`, the
/// MIDI channel 0 to 15: controllers 99 and 98 select its program
/// parameter's non-registered number (S53-22), then controllers 6 and 38
/// carry the value, coarse then fine (S53-23). The coarse part is sent,
/// though every value fits the fine part, because controller 6 clears the
/// fine part and so leaves nothing of an earlier value behind (S53-23).
///
/// # Errors
/// [`SettingError::NoSuchSetting`] past the table;
/// [`SettingError::OutOfRange`] for a value outside the setting's range;
/// [`SettingError::NoSuchPart`] for a part above 15.
pub fn setting_messages(part: u8, number: u16, value: i32) -> Result<SettingMessages, SettingError> {
    let field = PARAMETERS.get(usize::from(number)).ok_or(SettingError::NoSuchSetting)?;
    let value = u16::try_from(field.check(value)?).map_err(|_| SettingError::OutOfRange)?;
    let parameter = u16::from(program_parameter(number).ok_or(SettingError::NoSuchSetting)?);
    let coarse = |number: u16| u8::try_from(number >> DATA_BITS).map_err(|_| SettingError::OutOfRange);
    let fine = |number: u16| u8::try_from(number & u16::from(DATA_MAX)).map_err(|_| SettingError::OutOfRange);
    let messages: [_; PARAMETER_MESSAGES] = [
        control_change(part, controller::NRPN_COARSE, coarse(parameter)?)?,
        control_change(part, controller::NRPN_FINE, fine(parameter)?)?,
        control_change(part, controller::DATA_ENTRY, coarse(value)?)?,
        control_change(part, controller::DATA_ENTRY_FINE, fine(value)?)?,
    ];
    SettingMessages::channel(&messages).ok_or(SettingError::NoSuchSetting)
}
