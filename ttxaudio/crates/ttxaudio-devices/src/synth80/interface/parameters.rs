//! synth80's settings: the 85 controls of a patch, each its controller's
//! value: the master controls first, bytes 52 to 84 of the patch, then
//! channel I's tone, bytes 0 to 25, then channel II's, bytes 26 to 51
//! (S80-33), the order of the family document's table. A number is never
//! reused or reordered, and new settings are added at the end.

use super::{PATCH_BYTES, Patch};
use crate::midi::{PatchField, SettingError};
use crate::synth80::patch::{GLOBAL_BYTES, TONE_BYTES};

/// The settings.
pub const PARAMETERS: [PatchField; PATCH_BYTES] = [
    PatchField::range("feet_1", 0, 127),
    PatchField::range("feet_2", 0, 127),
    PatchField::range("detune_channel_2", 0, 127),
    PatchField::range("mix", 0, 127),
    PatchField::range("brilliance", 0, 127),
    PatchField::range("resonance", 0, 127),
    PatchField::range("keyboard_brilliance_low", 0, 127),
    PatchField::range("keyboard_brilliance_high", 0, 127),
    PatchField::range("keyboard_level_low", 0, 127),
    PatchField::range("keyboard_level_high", 0, 127),
    PatchField::range("sub_oscillator_function", 0, 127),
    PatchField::range("sub_oscillator_speed", 0, 127),
    PatchField::range("sub_oscillator_vco", 0, 127),
    PatchField::range("sub_oscillator_vcf", 0, 127),
    PatchField::range("sub_oscillator_vca", 0, 127),
    PatchField::range("touch_pitch_bend", 0, 127),
    PatchField::range("touch_speed", 0, 127),
    PatchField::range("touch_vco", 0, 127),
    PatchField::range("touch_vcf", 0, 127),
    PatchField::range("ring_modulator_attack_time", 0, 127),
    PatchField::range("ring_modulator_decay_time", 0, 127),
    PatchField::range("ring_modulator_depth", 0, 127),
    PatchField::range("ring_modulator_speed", 0, 127),
    PatchField::range("ring_modulator_modulation", 0, 127),
    PatchField::range("sustain_mode", 0, 127),
    PatchField::range("sustain", 0, 127),
    PatchField::range("glide_mode", 0, 127),
    PatchField::range("glide_speed", 0, 127),
    PatchField::range("tremolo_chorus", 0, 127),
    PatchField::range("chorus", 0, 127),
    PatchField::range("tremolo", 0, 127),
    PatchField::range("tremolo_chorus_speed", 0, 127),
    PatchField::range("tremolo_chorus_depth", 0, 127),
    PatchField::range("channel_1_pwm_speed", 0, 127),
    PatchField::range("channel_1_pwm", 0, 127),
    PatchField::range("channel_1_pw", 0, 127),
    PatchField::range("channel_1_square", 0, 127),
    PatchField::range("channel_1_sawtooth", 0, 127),
    PatchField::range("channel_1_noise", 0, 127),
    PatchField::range("channel_1_hpf", 0, 127),
    PatchField::range("channel_1_hpf_resonance", 0, 127),
    PatchField::range("channel_1_lpf", 0, 127),
    PatchField::range("channel_1_lpf_resonance", 0, 127),
    PatchField::range("channel_1_filter_initial_level", 0, 127),
    PatchField::range("channel_1_filter_attack_level", 0, 127),
    PatchField::range("channel_1_filter_attack", 0, 127),
    PatchField::range("channel_1_filter_decay", 0, 127),
    PatchField::range("channel_1_filter_release", 0, 127),
    PatchField::range("channel_1_vcf_level", 0, 127),
    PatchField::range("channel_1_sine", 0, 127),
    PatchField::range("channel_1_amplifier_attack", 0, 127),
    PatchField::range("channel_1_amplifier_decay", 0, 127),
    PatchField::range("channel_1_amplifier_sustain", 0, 127),
    PatchField::range("channel_1_amplifier_release", 0, 127),
    PatchField::range("channel_1_level", 0, 127),
    PatchField::range("channel_1_initial_brilliance", 0, 127),
    PatchField::range("channel_1_initial_level", 0, 127),
    PatchField::range("channel_1_after_brilliance", 0, 127),
    PatchField::range("channel_1_after_level", 0, 127),
    PatchField::range("channel_2_pwm_speed", 0, 127),
    PatchField::range("channel_2_pwm", 0, 127),
    PatchField::range("channel_2_pw", 0, 127),
    PatchField::range("channel_2_square", 0, 127),
    PatchField::range("channel_2_sawtooth", 0, 127),
    PatchField::range("channel_2_noise", 0, 127),
    PatchField::range("channel_2_hpf", 0, 127),
    PatchField::range("channel_2_hpf_resonance", 0, 127),
    PatchField::range("channel_2_lpf", 0, 127),
    PatchField::range("channel_2_lpf_resonance", 0, 127),
    PatchField::range("channel_2_filter_initial_level", 0, 127),
    PatchField::range("channel_2_filter_attack_level", 0, 127),
    PatchField::range("channel_2_filter_attack", 0, 127),
    PatchField::range("channel_2_filter_decay", 0, 127),
    PatchField::range("channel_2_filter_release", 0, 127),
    PatchField::range("channel_2_vcf_level", 0, 127),
    PatchField::range("channel_2_sine", 0, 127),
    PatchField::range("channel_2_amplifier_attack", 0, 127),
    PatchField::range("channel_2_amplifier_decay", 0, 127),
    PatchField::range("channel_2_amplifier_sustain", 0, 127),
    PatchField::range("channel_2_amplifier_release", 0, 127),
    PatchField::range("channel_2_level", 0, 127),
    PatchField::range("channel_2_initial_brilliance", 0, 127),
    PatchField::range("channel_2_initial_level", 0, 127),
    PatchField::range("channel_2_after_brilliance", 0, 127),
    PatchField::range("channel_2_after_level", 0, 127),
];

/// The bytes of the two tones, which stand before the master controls in
/// the patch (S80-33).
const TONES_BYTES: usize = 2 * TONE_BYTES;
const _: () = assert!(TONES_BYTES + GLOBAL_BYTES == PATCH_BYTES);

/// The byte of the patch, 0 to 84, that setting `number` is (S80-33);
/// `None` for a number past the table.
#[must_use]
pub fn place_of_parameter(number: u16) -> Option<usize> {
    let index = usize::from(number);
    if index >= PATCH_BYTES {
        return None;
    }
    match index.checked_sub(GLOBAL_BYTES) {
        // The master controls are the first fields and the last bytes.
        None => index.checked_add(TONES_BYTES),
        Some(tone) => Some(tone),
    }
}

/// The value of setting `number` in `patch`; `None` past the table.
#[must_use]
pub fn parameter(patch: &Patch, number: u16) -> Option<i32> {
    let field = PARAMETERS.get(usize::from(number))?;
    Some(field.hold(i32::from(patch.byte(place_of_parameter(number)?))))
}

/// Sets setting `number` of `patch` to `value`.
///
/// # Errors
/// [`SettingError::NoSuchSetting`] past the table;
/// [`SettingError::OutOfRange`] for a value outside the setting's range.
pub fn set_parameter(patch: &mut Patch, number: u16, value: i32) -> Result<(), SettingError> {
    let field = PARAMETERS.get(usize::from(number)).ok_or(SettingError::NoSuchSetting)?;
    let place = place_of_parameter(number).ok_or(SettingError::NoSuchSetting)?;
    let value = u8::try_from(field.check(value)?).map_err(|_| SettingError::OutOfRange)?;
    patch.set_byte(place, value);
    Ok(())
}
