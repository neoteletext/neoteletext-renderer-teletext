//! synth303's settings: the 8 controls of a patch in the patch's byte
//! order, each its byte, and the WAVEFORM switch the ordinal of its
//! position (S303-19). A number is never reused or reordered, and new
//! settings are added at the end.

use super::{CONTROLLERS, PATCH_BYTES, Patch, canonical};
use crate::midi::{PatchField, SettingError, SettingMessages, control_change};

// The panel sections are the owner's manual's "CONTROLS AND SELECTORS"
// (specifications, printed page 89) and the labels over the controls on
// the panel (page 8).

/// TONE CONTROL SECTION: CUTOFF FREQUENCY, RESONANCE, ENVELOPE MODULATION,
/// DECAY, ACCENT and WAVEFORM (page 89; pages 6 and 7 call it the TONE
/// CONTROLS).
const TONE_CONTROL_SECTION: &str = "TONE CONTROL SECTION";
/// TUNING, a control of its own: "TUNING Control" (page 89), printed
/// TUNING on the panel (page 8).
const TUNING: &str = "TUNING";
/// VOLUME, the "POWER SWITCH/VOLUME Control" (page 89), printed VOLUME on
/// the panel (page 8).
const VOLUME: &str = "VOLUME";

/// The settings, in the patch's byte order. The main controls are the
/// five that shape the line's sound, the TONE CONTROL SECTION's knobs.
///
/// Every knob is a [`crate::midi::Unit::Position`]: each is a pot of taper
/// A or B whose law `law.rs` follows (S303-15), and TUNING's 64 is its
/// centre, 700 cents from either end (S303-5), so no step is a whole
/// amount.
pub const PARAMETERS: [PatchField; PATCH_BYTES] = [
    PatchField::range("tuning", 0, 127).group(TUNING),
    PatchField::range("cutoff", 0, 127).group(TONE_CONTROL_SECTION).main(),
    PatchField::range("resonance", 0, 127).group(TONE_CONTROL_SECTION).main(),
    PatchField::range("env_mod", 0, 127).group(TONE_CONTROL_SECTION).main(),
    PatchField::range("decay", 0, 127).group(TONE_CONTROL_SECTION).main(),
    // ACCENT is `accent_level`, so that the knob is never taken for a
    // step's accent flag (DEC-7904 item 1g); its number is unchanged.
    PatchField::range("accent_level", 0, 127).group(TONE_CONTROL_SECTION).main(),
    PatchField::choice("waveform", &["sawtooth", "square"]).group(TONE_CONTROL_SECTION),
    PatchField::range("volume", 0, 127).group(VOLUME),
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

/// The value setting `number` takes when nothing sets it: its value in the
/// default patch, which is the one place the default is defined; `None`
/// past the table.
#[must_use]
pub fn default_value(number: u16) -> Option<i32> {
    parameter(&Patch::default(), number)
}

/// The message that sets setting `number` to `value` on part `part`, the
/// MIDI channel 0 to 15: the control's control change (S303-15), the
/// WAVEFORM switch at its canonical value, 0 for the sawtooth and 127 for
/// the square wave (S303-17).
///
/// # Errors
/// [`SettingError::NoSuchSetting`] past the table;
/// [`SettingError::OutOfRange`] for a value outside the setting's range;
/// [`SettingError::NoSuchPart`] for a part above 15.
pub fn setting_messages(part: u8, number: u16, value: i32) -> Result<SettingMessages, SettingError> {
    let place = usize::from(number);
    let field = PARAMETERS.get(place).ok_or(SettingError::NoSuchSetting)?;
    let byte = u8::try_from(field.check(value)?).map_err(|_| SettingError::OutOfRange)?;
    let controller = *CONTROLLERS.get(place).ok_or(SettingError::NoSuchSetting)?;
    let message = control_change(part, controller, canonical(place, byte))?;
    SettingMessages::channel(&[message]).ok_or(SettingError::NoSuchSetting)
}
