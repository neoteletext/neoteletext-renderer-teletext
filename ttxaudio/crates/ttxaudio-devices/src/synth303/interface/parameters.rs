//! synth303's settings: the 8 controls of a patch in the patch's byte
//! order, each its byte, and the WAVEFORM switch the ordinal of its
//! position (S303-19). A number is never reused or reordered, and new
//! settings are added at the end.

use super::{PATCH_BYTES, Patch};
use crate::midi::{PatchField, SettingError};

/// The settings, in the patch's byte order.
pub const PARAMETERS: [PatchField; PATCH_BYTES] = [
    PatchField::range("tuning", 0, 127),
    PatchField::range("cutoff", 0, 127),
    PatchField::range("resonance", 0, 127),
    PatchField::range("env_mod", 0, 127),
    PatchField::range("decay", 0, 127),
    PatchField::range("accent", 0, 127),
    PatchField::choice("waveform", &["sawtooth", "square"]),
    PatchField::range("volume", 0, 127),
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
