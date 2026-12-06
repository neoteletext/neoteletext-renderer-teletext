//! synth808's settings: the 22 knobs of a patch in the patch's byte order,
//! each its byte, 0 to 127. A number is never reused or reordered, and new
//! settings are added at the end.

use super::{CONTROLLERS, PATCH_BYTES, Patch};
use crate::midi::{DATA_MAX, PatchField, SettingError, SettingMessages, control_change};

/// The greatest value of a knob.
const KNOB_MOST: i32 = DATA_MAX as i32;

// The panel sections are the instruments, each with its own knobs, as the
// owner's manual lists them under "The Instruments and Controls"
// (specifications, printed page 22) and describes them under "Voice
// Selectors" (page 4). A tom's knobs serve its conga too, the rim shot's
// the claves and the hand clap's the maracas, by the voice selector's
// switch; the section is named by the tom, the rim shot and the hand clap.

/// BASS DRUM: LEVEL, TONE, DECAY (page 22).
const BASS_DRUM: &str = "BASS DRUM";
/// SNARE DRUM: LEVEL, TONE, SNAPPY (page 22).
const SNARE_DRUM: &str = "SNARE DRUM";
/// LOW TOM TOM, or LOW CONGA: LEVEL, TUNING (page 22).
const LOW_TOM_TOM: &str = "LOW TOM TOM";
/// MID TOM TOM, or MID CONGA: LEVEL, TUNING (page 22).
const MID_TOM_TOM: &str = "MID TOM TOM";
/// HI TOM TOM, or HI CONGA: LEVEL, TUNING (page 22).
const HI_TOM_TOM: &str = "HI TOM TOM";
/// RIM SHOT, or CLAVES: LEVEL (page 22).
const RIM_SHOT: &str = "RIM SHOT";
/// HAND CLAP, or MARACAS: LEVEL (page 22).
const HAND_CLAP: &str = "HAND CLAP";
/// COW BELL: LEVEL (page 22).
const COW_BELL: &str = "COW BELL";
/// CYMBAL: LEVEL, TONE, DECAY (page 22).
const CYMBAL: &str = "CYMBAL";
/// OPEN HI HAT: LEVEL, DECAY (page 22).
const OPEN_HI_HAT: &str = "OPEN HI HAT";
/// CLOSED HI HAT: LEVEL (page 22).
const CLOSED_HI_HAT: &str = "CLOSED HI HAT";
/// ACCENT: LEVEL, at the extreme left of the voice selectors (pages 4 and
/// 22).
const ACCENT: &str = "ACCENT";

/// The settings, in the patch's byte order. The main controls are the
/// knobs that change a drum's character rather than its level: the bass
/// and snare drums' and the accent's.
///
/// Every knob is a [`crate::midi::Unit::Position`]: its value is the
/// knob's rotation, which `law.rs` turns into a level, a tone, a decay or
/// a tuning through the pot's taper (S808-12).
pub const PARAMETERS: [PatchField; PATCH_BYTES] = [
    PatchField::range("bd_level", 0, KNOB_MOST).group(BASS_DRUM),
    PatchField::range("bd_tone", 0, KNOB_MOST).group(BASS_DRUM).main(),
    PatchField::range("bd_decay", 0, KNOB_MOST).group(BASS_DRUM).main(),
    PatchField::range("sd_level", 0, KNOB_MOST).group(SNARE_DRUM),
    PatchField::range("sd_tone", 0, KNOB_MOST).group(SNARE_DRUM).main(),
    PatchField::range("sd_snappy", 0, KNOB_MOST).group(SNARE_DRUM).main(),
    PatchField::range("lt_level", 0, KNOB_MOST).group(LOW_TOM_TOM),
    PatchField::range("lt_tuning", 0, KNOB_MOST).group(LOW_TOM_TOM),
    PatchField::range("mt_level", 0, KNOB_MOST).group(MID_TOM_TOM),
    PatchField::range("mt_tuning", 0, KNOB_MOST).group(MID_TOM_TOM),
    PatchField::range("ht_level", 0, KNOB_MOST).group(HI_TOM_TOM),
    PatchField::range("ht_tuning", 0, KNOB_MOST).group(HI_TOM_TOM),
    PatchField::range("rs_level", 0, KNOB_MOST).group(RIM_SHOT),
    PatchField::range("cp_level", 0, KNOB_MOST).group(HAND_CLAP),
    PatchField::range("cb_level", 0, KNOB_MOST).group(COW_BELL),
    PatchField::range("cy_level", 0, KNOB_MOST).group(CYMBAL),
    PatchField::range("cy_tone", 0, KNOB_MOST).group(CYMBAL),
    PatchField::range("cy_decay", 0, KNOB_MOST).group(CYMBAL),
    PatchField::range("oh_level", 0, KNOB_MOST).group(OPEN_HI_HAT),
    PatchField::range("oh_decay", 0, KNOB_MOST).group(OPEN_HI_HAT),
    PatchField::range("ch_level", 0, KNOB_MOST).group(CLOSED_HI_HAT),
    // ACCENT LEVEL by its panel name, so that the knob is never taken
    // for a step's accent flag (DEC-7904 item 1g); its number is
    // unchanged.
    PatchField::range("accent_level", 0, KNOB_MOST).group(ACCENT).main(),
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
/// MIDI channel 0 to 15: the knob's control change, its value the knob's
/// byte (S808-12, S808-17).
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
    SettingMessages::channel(&[control_change(part, controller, byte)?]).ok_or(SettingError::NoSuchSetting)
}
