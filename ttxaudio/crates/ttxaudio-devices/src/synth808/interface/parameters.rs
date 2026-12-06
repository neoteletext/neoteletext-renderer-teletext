//! synth808's settings: the 22 knobs of a patch in the patch's byte order,
//! each its byte, 0 to 127. A number is never reused or reordered, and new
//! settings are added at the end.

use super::{PATCH_BYTES, Patch};
use crate::midi::{DATA_MAX, PatchField, SettingError};

/// The greatest value of a knob.
const KNOB_MOST: i32 = DATA_MAX as i32;

/// The settings, in the patch's byte order.
pub const PARAMETERS: [PatchField; PATCH_BYTES] = [
    PatchField::range("bd_level", 0, KNOB_MOST),
    PatchField::range("bd_tone", 0, KNOB_MOST),
    PatchField::range("bd_decay", 0, KNOB_MOST),
    PatchField::range("sd_level", 0, KNOB_MOST),
    PatchField::range("sd_tone", 0, KNOB_MOST),
    PatchField::range("sd_snappy", 0, KNOB_MOST),
    PatchField::range("lt_level", 0, KNOB_MOST),
    PatchField::range("lt_tuning", 0, KNOB_MOST),
    PatchField::range("mt_level", 0, KNOB_MOST),
    PatchField::range("mt_tuning", 0, KNOB_MOST),
    PatchField::range("ht_level", 0, KNOB_MOST),
    PatchField::range("ht_tuning", 0, KNOB_MOST),
    PatchField::range("rs_level", 0, KNOB_MOST),
    PatchField::range("cp_level", 0, KNOB_MOST),
    PatchField::range("cb_level", 0, KNOB_MOST),
    PatchField::range("cy_level", 0, KNOB_MOST),
    PatchField::range("cy_tone", 0, KNOB_MOST),
    PatchField::range("cy_decay", 0, KNOB_MOST),
    PatchField::range("oh_level", 0, KNOB_MOST),
    PatchField::range("oh_decay", 0, KNOB_MOST),
    PatchField::range("ch_level", 0, KNOB_MOST),
    PatchField::range("accent", 0, KNOB_MOST),
];

/// The value of setting `number` in `patch`; `None` past the table.
#[must_use]
pub fn parameter(patch: &Patch, number: u16) -> Option<i32> {
    let place = usize::from(number);
    let field = PARAMETERS.get(place)?;
    let byte = patch.to_bytes().get(place).copied()?;
    Some(field.hold(i32::from(byte)))
}

/// Sets setting `number` of `patch` to `value`.
///
/// # Errors
/// [`SettingError::NoSuchSetting`] past the table;
/// [`SettingError::OutOfRange`] for a value outside the setting's range.
pub fn set_parameter(patch: &mut Patch, number: u16, value: i32) -> Result<(), SettingError> {
    let place = usize::from(number);
    let field = PARAMETERS.get(place).ok_or(SettingError::NoSuchSetting)?;
    let byte = u8::try_from(field.check(value)?).map_err(|_| SettingError::OutOfRange)?;
    let mut bytes = patch.to_bytes();
    *bytes.get_mut(place).ok_or(SettingError::NoSuchSetting)? = byte;
    *patch = Patch::from_bytes(&bytes).map_err(|_| SettingError::OutOfRange)?;
    Ok(())
}
