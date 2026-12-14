//! The synth6581 family's settings: its registers by name. A setting's
//! number is the register's ASID identifier, 0 to 27 (S6581-11), and its
//! value the register's byte. Identifiers 25 to 27 are a second write to
//! the control registers of identifiers 22 to 24 (S6581-11). A number is
//! never reused or reordered, and new settings are added at the end.

use super::{ADDRESS_OF_ID, FRAME_BYTES, MOST_MESSAGE_BYTES, Patch, REGISTER_DATA_FIXED, REGISTER_IDS, RegisterData};
use crate::midi::{MOST_SETTING_EXCLUSIVE_BYTES, PatchField, SettingError, SettingMessages, Unit};

// The sections are the data sheet's, as its register description heads
// them: "VOICE 1", "VOICE 2", "VOICE 3" and "FILTER"
// (MOS 6581 data sheet, appendix O of the Commodore 64 Programmer's Reference Guide, 1982, page 462 on).
// Table 1, the register map (page 461), groups the
// same registers under the same names; the mode and volume register,
// $18, is the last of its filter group.

/// VOICE 1: registers $00 to $06.
const VOICE_1: &str = "VOICE 1";
/// VOICE 2: registers $07 to $0D.
const VOICE_2: &str = "VOICE 2";
/// VOICE 3: registers $0E to $14.
const VOICE_3: &str = "VOICE 3";
/// FILTER: registers $15 to $18, the cutoff, the resonance with the
/// routing, and the mode with the volume.
const FILTER: &str = "FILTER";

/// The settings, by ASID register identifier. The main controls are the
/// filter's: its cutoff's high byte, its resonance and routing, and its
/// mode with the volume.
///
/// Every setting is a [`Unit::Register`]: its value is the byte written to
/// the register, whose bits are the data sheet's fields (Table 1), so one
/// byte may hold two numbers (attack and decay) or a set of switches (a
/// control register). A second write to a control register stands in its
/// voice's section.
pub const PARAMETERS: [PatchField; REGISTER_IDS] = [
    PatchField::range("voice1_frequency_low", 0, 255).unit(Unit::Register).group(VOICE_1),
    PatchField::range("voice1_frequency_high", 0, 255).unit(Unit::Register).group(VOICE_1),
    PatchField::range("voice1_pulse_width_low", 0, 255).unit(Unit::Register).group(VOICE_1),
    PatchField::range("voice1_pulse_width_high", 0, 255).unit(Unit::Register).group(VOICE_1),
    PatchField::range("voice1_attack_decay", 0, 255).unit(Unit::Register).group(VOICE_1),
    PatchField::range("voice1_sustain_release", 0, 255).unit(Unit::Register).group(VOICE_1),
    PatchField::range("voice2_frequency_low", 0, 255).unit(Unit::Register).group(VOICE_2),
    PatchField::range("voice2_frequency_high", 0, 255).unit(Unit::Register).group(VOICE_2),
    PatchField::range("voice2_pulse_width_low", 0, 255).unit(Unit::Register).group(VOICE_2),
    PatchField::range("voice2_pulse_width_high", 0, 255).unit(Unit::Register).group(VOICE_2),
    PatchField::range("voice2_attack_decay", 0, 255).unit(Unit::Register).group(VOICE_2),
    PatchField::range("voice2_sustain_release", 0, 255).unit(Unit::Register).group(VOICE_2),
    PatchField::range("voice3_frequency_low", 0, 255).unit(Unit::Register).group(VOICE_3),
    PatchField::range("voice3_frequency_high", 0, 255).unit(Unit::Register).group(VOICE_3),
    PatchField::range("voice3_pulse_width_low", 0, 255).unit(Unit::Register).group(VOICE_3),
    PatchField::range("voice3_pulse_width_high", 0, 255).unit(Unit::Register).group(VOICE_3),
    PatchField::range("voice3_attack_decay", 0, 255).unit(Unit::Register).group(VOICE_3),
    PatchField::range("voice3_sustain_release", 0, 255).unit(Unit::Register).group(VOICE_3),
    PatchField::range("filter_cutoff_low", 0, 255).unit(Unit::Register).group(FILTER),
    PatchField::range("filter_cutoff_high", 0, 255).unit(Unit::Register).group(FILTER).main(),
    PatchField::range("filter_resonance_routing", 0, 255).unit(Unit::Register).group(FILTER).main(),
    PatchField::range("filter_mode_volume", 0, 255).unit(Unit::Register).group(FILTER).main(),
    PatchField::range("voice1_control", 0, 255).unit(Unit::Register).group(VOICE_1),
    PatchField::range("voice2_control", 0, 255).unit(Unit::Register).group(VOICE_2),
    PatchField::range("voice3_control", 0, 255).unit(Unit::Register).group(VOICE_3),
    PatchField::range("voice1_control_second", 0, 255).unit(Unit::Register).group(VOICE_1),
    PatchField::range("voice2_control_second", 0, 255).unit(Unit::Register).group(VOICE_2),
    PatchField::range("voice3_control_second", 0, 255).unit(Unit::Register).group(VOICE_3),
];

/// The register address setting `number` writes; `None` past the table.
#[must_use]
pub fn register_of_parameter(number: u16) -> Option<u8> {
    ADDRESS_OF_ID.get(usize::from(number)).copied()
}

/// The value of setting `number` in `patch`: its register's value, which
/// the patch's full register update writes (S6581-50); `None` past the
/// table. A second write to a control register (identifiers 25 to 27) is
/// no part of a patch, and reads the register's first write.
#[must_use]
pub fn parameter(patch: &Patch, number: u16) -> Option<i32> {
    let address = register_of_parameter(number)?;
    let first = ADDRESS_OF_ID.iter().position(|&each| each == address)?;
    Some(i32::from(*patch.values.get(first)?))
}

/// Sets setting `number` of `patch` to `value`: the register's value in
/// the patch's full register update (S6581-50).
///
/// # Errors
/// [`SettingError::NoSuchSetting`] past the table, and for a second write
/// to a control register (identifiers 25 to 27), which a patch, one write
/// of each register, has no place for (S6581-11);
/// [`SettingError::OutOfRange`] for a value outside the setting's range.
pub fn set_parameter(patch: &mut Patch, number: u16, value: i32) -> Result<(), SettingError> {
    let field = PARAMETERS.get(usize::from(number)).ok_or(SettingError::NoSuchSetting)?;
    let value = u8::try_from(field.check(value)?).map_err(|_| SettingError::OutOfRange)?;
    *patch.values.get_mut(usize::from(number)).ok_or(SettingError::NoSuchSetting)? = value;
    Ok(())
}

/// The value setting `number` takes when nothing sets it: its register's
/// value in the default patch, which is the one place the default is
/// defined; `None` past the table.
#[must_use]
pub fn default_value(number: u16) -> Option<i32> {
    parameter(&Patch::default(), number)
}

/// A register data message carrying one register, every byte after its
/// `F0`: the frame but its `F0`, the mask and most-significant-bit bytes,
/// and one data byte (S6581-10).
const ONE_REGISTER_BYTES: usize = FRAME_BYTES - 1 + REGISTER_DATA_FIXED + 1;
// The longest of any family's one message: the bound of every setting's.
const _: () = assert!(ONE_REGISTER_BYTES == MOST_SETTING_EXCLUSIVE_BYTES);

/// The message that sets setting `number` to `value`: a register data
/// message carrying the one register identifier the setting is, every
/// byte after its `F0` (S6581-10, S6581-11). The family has one part, the
/// chip, and its messages no channel.
///
/// # Errors
/// [`SettingError::NoSuchSetting`] past the table;
/// [`SettingError::OutOfRange`] for a value outside the setting's range.
pub fn setting_messages(number: u16, value: i32) -> Result<SettingMessages, SettingError> {
    let field = PARAMETERS.get(usize::from(number)).ok_or(SettingError::NoSuchSetting)?;
    let value = u8::try_from(field.check(value)?).map_err(|_| SettingError::OutOfRange)?;
    let mut data = RegisterData::empty();
    data.set(u8::try_from(number).map_err(|_| SettingError::NoSuchSetting)?, value);
    let mut message = [0; MOST_MESSAGE_BYTES];
    let length = data.write_midi(&mut message);
    let after_start = message.get(1..length).ok_or(SettingError::NoSuchSetting)?;
    SettingMessages::exclusive(after_start).ok_or(SettingError::NoSuchSetting)
}
