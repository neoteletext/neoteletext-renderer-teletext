//! synth8's settings: the 42 controls of a patch, in the patch's byte
//! order (S8-23), each its controller's value. A number is never reused or
//! reordered, and new settings are added at the end.

use super::{BANK_INDEX, MOST_PATCHES, PATCH_BYTES, Param, Patch};
use crate::midi::{Banks, PatchField, SettingError};

/// The settings.
pub const PARAMETERS: [PatchField; PATCH_BYTES] = [
    PatchField::range("lfo_rate", 0, 127),
    PatchField::range("lfo_delay_time", 0, 127),
    PatchField::range("lfo_waveform", 0, 127),
    PatchField::range("vco_lfo_mod", 0, 127),
    PatchField::range("vco_env_mod", 0, 127),
    PatchField::range("vco_modulator", 0, 127),
    PatchField::range("pulse_width_mod", 0, 127),
    PatchField::range("pulse_width_mod_source", 0, 127),
    PatchField::range("cross_mod", 0, 127),
    PatchField::range("vco1_range", 0, 127),
    PatchField::range("vco1_waveform", 0, 127),
    PatchField::range("vco2_sync", 0, 127),
    PatchField::range("vco2_low_freq", 0, 127),
    PatchField::range("vco2_range", 0, 127),
    PatchField::range("vco2_fine_tune", 0, 127),
    PatchField::range("vco2_waveform", 0, 127),
    PatchField::range("vco1_level", 0, 127),
    PatchField::range("vco2_level", 0, 127),
    PatchField::range("hpf_cutoff", 0, 127),
    PatchField::range("vcf_cutoff", 0, 127),
    PatchField::range("vcf_resonance", 0, 127),
    PatchField::range("vcf_slope", 0, 127),
    PatchField::range("vcf_env_mod", 0, 127),
    PatchField::range("vcf_envelope_select", 0, 127),
    PatchField::range("vcf_lfo_mod", 0, 127),
    PatchField::range("vcf_key_follow", 0, 127),
    PatchField::range("vca_level", 0, 127),
    PatchField::range("vca_lfo_mod", 0, 127),
    PatchField::range("env1_attack", 0, 127),
    PatchField::range("env1_decay", 0, 127),
    PatchField::range("env1_sustain", 0, 127),
    PatchField::range("env1_release", 0, 127),
    PatchField::range("env1_polarity", 0, 127),
    PatchField::range("env2_attack", 0, 127),
    PatchField::range("env2_decay", 0, 127),
    PatchField::range("env2_sustain", 0, 127),
    PatchField::range("env2_release", 0, 127),
    PatchField::range("assign_mode", 0, 127),
    PatchField::range("env1_key_follow", 0, 127),
    PatchField::range("env2_key_follow", 0, 127),
    PatchField::range("vco1_bend", 0, 127),
    PatchField::range("vco2_bend", 0, 127),
];

/// The control that field `number` is; `None` for a number past the table.
#[must_use]
pub fn param_of(number: u16) -> Option<Param> {
    Param::ALL.get(usize::from(number)).copied()
}

/// The patch a program change to `program` sets (S8-12, S8-29): that
/// patch of bank index 0, or the default where the bank holds none there
/// or holds a faulty one (MIDI-59, MIDI-63).
#[must_use]
pub fn program_patch(banks: &Banks<'_>, program: u8) -> Patch {
    if usize::from(program) >= MOST_PATCHES {
        return Patch::DEFAULT;
    }
    banks
        .fixed_patch(BANK_INDEX, usize::from(program), PATCH_BYTES)
        .and_then(|bytes| Patch::from_slice(bytes).ok())
        .unwrap_or(Patch::DEFAULT)
}

/// The value of setting `number` in `patch`; `None` past the table.
#[must_use]
pub fn parameter(patch: &Patch, number: u16) -> Option<i32> {
    let field = PARAMETERS.get(usize::from(number))?;
    Some(field.hold(i32::from(patch.get(param_of(number)?))))
}

/// Sets setting `number` of `patch` to `value`.
///
/// # Errors
/// [`SettingError::NoSuchSetting`] past the table;
/// [`SettingError::OutOfRange`] for a value outside the setting's range.
pub fn set_parameter(patch: &mut Patch, number: u16, value: i32) -> Result<(), SettingError> {
    let field = PARAMETERS.get(usize::from(number)).ok_or(SettingError::NoSuchSetting)?;
    let param = param_of(number).ok_or(SettingError::NoSuchSetting)?;
    let value = u8::try_from(field.check(value)?).map_err(|_| SettingError::OutOfRange)?;
    patch.set(param, value);
    Ok(())
}
