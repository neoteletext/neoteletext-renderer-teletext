//! synthD's settings. Each is one control of the panel: a pair of
//! controllers, its 14-bit number, coarse x 128 + fine (SD-18), or a single
//! controller's value. A number is never reused or reordered, and new
//! settings are added at the end.

use super::{LAYOUT, PATCH_BYTES, Role, byte, pair, pair_bytes};
use crate::midi::{MOST_SETTING_CHANNEL_MESSAGES, PatchField, SettingError, SettingMessages, Unit, control_change};

// The panel sections are those printed on the front panel and headed in
// the owner's manual ("A guide to the operation of the Mini Moog Model
// D"), cited by printed page.

/// CONTROLLERS: TUNE, GLIDE, MODULATION MIX and the OSCILLATOR MODULATION
/// switch, and with them the GLIDE and DECAY switches of the panel left of
/// the keyboard, which section G covers ("the manual controls on the panel
/// to its left"): pages 6 to 8, figure 4.
const CONTROLLERS: &str = "CONTROLLERS";
/// OSCILLATOR BANK, which holds the OSC. 3 CONTROL switch (B): section F,
/// pages 4 and 5, figure 3.
const OSCILLATOR_BANK: &str = "OSCILLATOR BANK";
/// MIXER, which holds the noise's WHITE/PINK switch (H): section H, pages
/// 9 and 10, figure 5.
const MIXER: &str = "MIXER";
/// MODIFIERS: the filter, its switches J, K and L, and both contours:
/// section J, pages 10 to 12, figure 6.
const MODIFIERS: &str = "MODIFIERS";
/// OUTPUT: section E, page 3, figure 2.
const OUTPUT: &str = "OUTPUT";

/// How many settings synthD has.
pub const PARAMETER_COUNT: usize = 42;

/// The settings.
///
/// Every knob is a [`Unit::Position`]: a pair's number spreads the dial's
/// own span (cents about the centre, milliseconds, tenths of a division)
/// over 0 to 16,383 (SD-18), and a single controller's over 0 to 127
/// (SD-19), so a step is no whole amount. The RANGE octave controllers and
/// the WAVEFORM selectors are positions too: bands of 16 values and sixths
/// of 128 (SD-20 items 1 and 5). Every two-position switch, LO/HI among
/// them, is off below 64 and on from 64 (SD-20 items 2 and 4), as
/// [`Unit::Switch`] promises.
pub const PARAMETERS: [PatchField; PARAMETER_COUNT] = [
    PatchField::range("glide", 0, 16383).group(CONTROLLERS),
    PatchField::range("oscillator_2_frequency", 0, 16383).group(OSCILLATOR_BANK),
    PatchField::range("oscillator_3_frequency", 0, 16383).group(OSCILLATOR_BANK),
    PatchField::range("external_input_volume", 0, 16383).group(MIXER),
    PatchField::range("oscillator_1_volume", 0, 16383).group(MIXER),
    PatchField::range("oscillator_2_volume", 0, 16383).group(MIXER),
    PatchField::range("oscillator_3_volume", 0, 16383).group(MIXER),
    PatchField::range("noise_volume", 0, 16383).group(MIXER),
    PatchField::range("cutoff_frequency", 0, 16383).group(MODIFIERS),
    PatchField::range("emphasis", 0, 16383).group(MODIFIERS),
    PatchField::range("filter_attack_time", 0, 16383).group(MODIFIERS),
    PatchField::range("filter_decay_time", 0, 16383).group(MODIFIERS),
    PatchField::range("filter_sustain_level", 0, 16383).group(MODIFIERS),
    PatchField::range("amount_of_contour", 0, 16383).group(MODIFIERS),
    PatchField::range("loudness_attack_time", 0, 16383).group(MODIFIERS),
    PatchField::range("loudness_decay_time", 0, 16383).group(MODIFIERS),
    PatchField::range("loudness_sustain_level", 0, 16383).group(MODIFIERS),
    PatchField::range("glide_switch", 0, 127).unit(Unit::Switch).group(CONTROLLERS),
    PatchField::range("oscillator_1_range_octave", 0, 127).group(OSCILLATOR_BANK),
    PatchField::range("oscillator_2_range_octave", 0, 127).group(OSCILLATOR_BANK),
    PatchField::range("oscillator_3_range_octave", 0, 127).group(OSCILLATOR_BANK),
    PatchField::range("oscillator_3_control", 0, 127).unit(Unit::Switch).group(OSCILLATOR_BANK),
    PatchField::range("oscillator_3_range_lo_hi", 0, 127).unit(Unit::Switch).group(OSCILLATOR_BANK),
    PatchField::range("external_input_switch", 0, 127).unit(Unit::Switch).group(MIXER),
    PatchField::range("oscillator_1_switch", 0, 127).unit(Unit::Switch).group(MIXER),
    PatchField::range("oscillator_2_switch", 0, 127).unit(Unit::Switch).group(MIXER),
    PatchField::range("oscillator_3_switch", 0, 127).unit(Unit::Switch).group(MIXER),
    PatchField::range("noise_switch", 0, 127).unit(Unit::Switch).group(MIXER),
    PatchField::range("decay_switch", 0, 127).unit(Unit::Switch).group(CONTROLLERS),
    PatchField::range("tune", 0, 16383).group(CONTROLLERS),
    PatchField::range("modulation_mix", 0, 127).group(CONTROLLERS),
    PatchField::range("oscillator_1_range_lo_hi", 0, 127).unit(Unit::Switch).group(OSCILLATOR_BANK),
    PatchField::range("oscillator_1_waveform", 0, 127).group(OSCILLATOR_BANK),
    PatchField::range("oscillator_2_range_lo_hi", 0, 127).unit(Unit::Switch).group(OSCILLATOR_BANK),
    PatchField::range("oscillator_2_waveform", 0, 127).group(OSCILLATOR_BANK),
    PatchField::range("oscillator_3_waveform", 0, 127).group(OSCILLATOR_BANK),
    PatchField::range("main_output_volume", 0, 127).group(OUTPUT),
    PatchField::range("oscillator_modulation", 0, 127).unit(Unit::Switch).group(CONTROLLERS),
    PatchField::range("noise_colour", 0, 127).unit(Unit::Switch).group(MIXER),
    PatchField::range("filter_modulation", 0, 127).unit(Unit::Switch).group(MODIFIERS),
    PatchField::range("keyboard_control_1", 0, 127).unit(Unit::Switch).group(MODIFIERS),
    PatchField::range("keyboard_control_2", 0, 127).unit(Unit::Switch).group(MODIFIERS),
];

/// Where each setting stands in the patch's 60 bytes: its one byte, or the
/// coarse byte of its pair ([`LAYOUT`]).
pub const PLACES: [usize; PARAMETER_COUNT] = [
    byte::GLIDE,
    byte::OSCILLATOR_2_FREQUENCY,
    byte::OSCILLATOR_3_FREQUENCY,
    byte::EXTERNAL_INPUT_VOLUME,
    byte::OSCILLATOR_1_VOLUME,
    byte::OSCILLATOR_2_VOLUME,
    byte::OSCILLATOR_3_VOLUME,
    byte::NOISE_VOLUME,
    byte::CUTOFF_FREQUENCY,
    byte::EMPHASIS,
    byte::FILTER_ATTACK_TIME,
    byte::FILTER_DECAY_TIME,
    byte::FILTER_SUSTAIN_LEVEL,
    byte::AMOUNT_OF_CONTOUR,
    byte::LOUDNESS_ATTACK_TIME,
    byte::LOUDNESS_DECAY_TIME,
    byte::LOUDNESS_SUSTAIN_LEVEL,
    byte::GLIDE_SWITCH,
    byte::OSCILLATOR_1_RANGE_OCTAVE,
    byte::OSCILLATOR_2_RANGE_OCTAVE,
    byte::OSCILLATOR_3_RANGE_OCTAVE,
    byte::OSCILLATOR_3_CONTROL,
    byte::OSCILLATOR_3_RANGE_LO_HI,
    byte::EXTERNAL_INPUT_SWITCH,
    byte::OSCILLATOR_1_SWITCH,
    byte::OSCILLATOR_2_SWITCH,
    byte::OSCILLATOR_3_SWITCH,
    byte::NOISE_SWITCH,
    byte::DECAY_SWITCH,
    byte::TUNE,
    byte::MODULATION_MIX,
    byte::OSCILLATOR_1_RANGE_LO_HI,
    byte::OSCILLATOR_1_WAVEFORM,
    byte::OSCILLATOR_2_RANGE_LO_HI,
    byte::OSCILLATOR_2_WAVEFORM,
    byte::OSCILLATOR_3_WAVEFORM,
    byte::MAIN_OUTPUT_VOLUME,
    byte::OSCILLATOR_MODULATION,
    byte::NOISE_COLOUR,
    byte::FILTER_MODULATION,
    byte::KEYBOARD_CONTROL_1,
    byte::KEYBOARD_CONTROL_2,
];

/// The value of setting `number` in a patch's 60 values; `None` past the
/// table.
#[must_use]
pub fn parameter(values: &[u8; PATCH_BYTES], number: u16) -> Option<i32> {
    let field = PARAMETERS.get(usize::from(number))?;
    let place = *PLACES.get(usize::from(number))?;
    let value = match LAYOUT.get(place)? {
        (_, Role::Coarse) => i32::from(pair(values, place)),
        (_, Role::Single | Role::Fine) => i32::from(*values.get(place)?),
    };
    Some(field.hold(value))
}

/// Sets setting `number` of a patch's 60 values to `value`: both bytes of
/// a pair, or the one byte of a single control.
///
/// # Errors
/// [`SettingError::NoSuchSetting`] past the table;
/// [`SettingError::OutOfRange`] for a value outside the setting's range.
pub fn set_parameter(values: &mut [u8; PATCH_BYTES], number: u16, value: i32) -> Result<(), SettingError> {
    let field = PARAMETERS.get(usize::from(number)).ok_or(SettingError::NoSuchSetting)?;
    let place = *PLACES.get(usize::from(number)).ok_or(SettingError::NoSuchSetting)?;
    let value = u16::try_from(field.check(value)?).map_err(|_| SettingError::OutOfRange)?;
    match LAYOUT.get(place).ok_or(SettingError::NoSuchSetting)? {
        (_, Role::Coarse) => {
            let [coarse, fine] = pair_bytes(value);
            *values.get_mut(place).ok_or(SettingError::NoSuchSetting)? = coarse;
            *values.get_mut(place.saturating_add(1)).ok_or(SettingError::NoSuchSetting)? = fine;
        }
        (_, Role::Single | Role::Fine) => {
            *values.get_mut(place).ok_or(SettingError::NoSuchSetting)? =
                u8::try_from(value).map_err(|_| SettingError::OutOfRange)?;
        }
    }
    Ok(())
}

/// The value setting `number` takes when nothing sets it: its value in the
/// default patch, which is the one place the default is defined; `None`
/// past the table.
#[must_use]
pub fn default_value(number: u16) -> Option<i32> {
    parameter(&super::DEFAULT_PATCH, number)
}

/// The messages of a pair: its coarse and its fine controller (SD-18).
const PAIR_MESSAGES: usize = 2;
const _: () = assert!(PAIR_MESSAGES <= MOST_SETTING_CHANNEL_MESSAGES);

/// The messages that set setting `number` to `value` on part `part`, the
/// MIDI channel 0 to 15: for a control of a pair, its coarse controller
/// with the seven high bits, which also clears the fine part, and then its
/// fine controller with the seven low bits (SD-18); for any other control,
/// its one controller with the value (SD-19, SD-20).
///
/// # Errors
/// [`SettingError::NoSuchSetting`] past the table;
/// [`SettingError::OutOfRange`] for a value outside the setting's range;
/// [`SettingError::NoSuchPart`] for a part above 15.
pub fn setting_messages(part: u8, number: u16, value: i32) -> Result<SettingMessages, SettingError> {
    let field = PARAMETERS.get(usize::from(number)).ok_or(SettingError::NoSuchSetting)?;
    let value = u16::try_from(field.check(value)?).map_err(|_| SettingError::OutOfRange)?;
    let place = *PLACES.get(usize::from(number)).ok_or(SettingError::NoSuchSetting)?;
    let messages = match *LAYOUT.get(place).ok_or(SettingError::NoSuchSetting)? {
        (coarse, Role::Coarse) => {
            let (fine, _) = *LAYOUT.get(place.saturating_add(1)).ok_or(SettingError::NoSuchSetting)?;
            let [high, low] = pair_bytes(value);
            [control_change(part, coarse, high)?, control_change(part, fine, low)?]
        }
        (single, Role::Single | Role::Fine) => {
            let byte = u8::try_from(value).map_err(|_| SettingError::OutOfRange)?;
            return SettingMessages::channel(&[control_change(part, single, byte)?]).ok_or(SettingError::NoSuchSetting);
        }
    };
    SettingMessages::channel(&messages).ok_or(SettingError::NoSuchSetting)
}
