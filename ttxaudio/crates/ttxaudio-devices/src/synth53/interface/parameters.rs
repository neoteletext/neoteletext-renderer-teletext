//! The synth53 family's settings: the program parameters a program
//! change, a dump or a non-registered parameter number sets (S53-21,
//! S53-23), every one but parameter 20, which the family does not name, so
//! settings 0 to 19 are program parameters 0 to 19, settings 20 to 63
//! program parameters 21 to 64, and the last two program parameters 86 and
//! 87. A number is never reused or reordered, and new settings are added at
//! the end.

use super::{PROGRAM_RANGES, Program};
use crate::midi::{PatchField, SettingError};

/// How many settings: every program parameter but parameter 20.
pub const PARAMETER_COUNT: usize = PROGRAM_RANGES.len() - 1;
const _: () = assert!(PARAMETER_COUNT == 66);

/// The settings.
pub const PARAMETERS: [PatchField; PARAMETER_COUNT] = [
    PatchField::range("osc_a_frequency", 0, 120),
    PatchField::range("osc_b_frequency", 0, 120),
    PatchField::range("osc_b_fine_tune", 0, 127),
    PatchField::range("osc_a_saw", 0, 1),
    PatchField::range("osc_a_square", 0, 1),
    PatchField::range("osc_b_saw", 0, 1),
    PatchField::range("osc_b_tri", 0, 1),
    PatchField::range("osc_b_square", 0, 1),
    PatchField::range("osc_a_pulse_width", 0, 120),
    PatchField::range("osc_b_pulse_width", 0, 120),
    PatchField::range("osc_sync", 0, 1),
    PatchField::range("osc_b_low_freq", 0, 1),
    PatchField::range("osc_b_keyboard", 0, 1),
    PatchField::range("glide_rate", 0, 120),
    PatchField::range("osc_a_level", 0, 120),
    PatchField::range("osc_b_level", 0, 120),
    PatchField::range("noise_level", 0, 120),
    PatchField::range("cutoff", 0, 120),
    PatchField::range("resonance", 0, 120),
    PatchField::range("filter_keyboard_track", 0, 2),
    PatchField::range("lfo_frequency", 0, 120),
    PatchField::range("lfo_initial_amount", 0, 120),
    PatchField::range("lfo_saw", 0, 1),
    PatchField::range("lfo_tri", 0, 1),
    PatchField::range("lfo_square", 0, 1),
    PatchField::range("lfo_source_mix", 0, 120),
    PatchField::range("lfo_freq_a", 0, 1),
    PatchField::range("lfo_freq_b", 0, 1),
    PatchField::range("lfo_freq_pw_a", 0, 1),
    PatchField::range("lfo_freq_pw_b", 0, 1),
    PatchField::range("lfo_filter", 0, 1),
    PatchField::range("poly_mod_filt_env_amount", 0, 127),
    PatchField::range("poly_mod_osc_b_amount", 0, 120),
    PatchField::range("poly_mod_freq_a", 0, 1),
    PatchField::range("poly_mod_pw", 0, 1),
    PatchField::range("poly_mod_filter", 0, 1),
    PatchField::range("vintage", 0, 127),
    PatchField::range("aftertouch_to_filter", 0, 1),
    PatchField::range("aftertouch_to_lfo", 0, 1),
    PatchField::range("env_filter_amount", 0, 120),
    PatchField::range("velocity_to_filter", 0, 1),
    PatchField::range("velocity_to_amp", 0, 1),
    PatchField::range("attack_filter", 0, 120),
    PatchField::range("attack_vca", 0, 120),
    PatchField::range("decay_filter", 0, 120),
    PatchField::range("decay_vca", 0, 120),
    PatchField::range("sustain_filter", 0, 120),
    PatchField::range("sustain_vca", 0, 120),
    PatchField::range("release_filter", 0, 120),
    PatchField::range("release_vca", 0, 120),
    PatchField::range("release_switch", 0, 1),
    PatchField::range("unison", 0, 1),
    PatchField::range("unison_voice_count", 0, 10),
    PatchField::range("unison_detune", 0, 7),
    PatchField::range("unison_note_1", 0, 10),
    PatchField::range("unison_note_2", 0, 10),
    PatchField::range("unison_note_3", 0, 10),
    PatchField::range("unison_note_4", 0, 10),
    PatchField::range("unison_note_5", 0, 10),
    PatchField::range("unison_note_6", 0, 10),
    PatchField::range("unison_note_7", 0, 10),
    PatchField::range("unison_note_8", 0, 10),
    PatchField::range("unison_note_9", 0, 10),
    PatchField::range("unison_note_10", 0, 10),
    PatchField::range("pitch_wheel_range", 0, 11),
    PatchField::range("retrigger_and_unison", 0, 3),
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
