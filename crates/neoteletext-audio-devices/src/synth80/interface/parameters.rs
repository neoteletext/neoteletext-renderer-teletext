//! synth80's settings: the 85 controls of a patch, each its controller's
//! value: the master controls first, bytes 52 to 84 of the patch, then
//! channel I's tone, bytes 0 to 25, then channel II's, bytes 26 to 51
//! (S80-33), the order of the family document's table. A number is never
//! reused or reordered, and new settings are added at the end.

use super::{PATCH_BYTES, Patch, controller_of};
use crate::midi::{Bands, PatchField, SettingError, SettingMessages, Unit, control_change};
use crate::synth80::patch::{GLIDE_BANDS, GLOBAL_BYTES, SELECTOR_BANDS, TONE_BYTES};

// The panel sections are the owner's manual's: the list of controls under
// the photograph inside its front cover, items [1] to [46], and the
// headings of its pages 7 to 23, cited by printed page.

/// FEET I-II: list item [5]; page 8, "[5] I-FEET-II".
const FEET_I_II: &str = "FEET I-II";
/// DETUNE CH II: list item [6]; page 8, "[6] DETUNE CH II".
const DETUNE_CH_II: &str = "DETUNE CH II";
/// MIX I-II: list item [4]; page 7, "[4] MIX I-II".
const MIX_I_II: &str = "MIX I-II";
/// The overall BRILLIANCE lever: list item [7]; page 8, "[7] BRILLIANCE".
const BRILLIANCE: &str = "BRILLIANCE";
/// The overall RESONANCE lever: list item [8]; page 8, "[8] RESONANCE".
const RESONANCE: &str = "RESONANCE";
/// KEYBOARD CONTROL: list items [9] and [10]; the panel plate on page 9.
const KEYBOARD_CONTROL: &str = "KEYBOARD CONTROL";
/// SUB OSCILLATOR: list item [11]; the panel plate on page 9.
const SUB_OSCILLATOR: &str = "SUB OSCILLATOR";
/// The master TOUCH RESPONSE levers: list item [12]; page 10, "[12] TOUCH
/// RESPONSE SECTION".
const TOUCH_RESPONSE: &str = "TOUCH RESPONSE";
/// RING MODULATOR: list item [16]; the panel plate on page 13.
const RING_MODULATOR: &str = "RING MODULATOR";
/// SUSTAIN: list item [13]; page 11, "[13] SUSTAIN SECTION".
const SUSTAIN: &str = "SUSTAIN";
/// PORTAMENTO/GLISSANDO: list item [14]; page 12, "[14]
/// PORTAMENTO/GLISSANDO SECTION".
const PORTAMENTO_GLISSANDO: &str = "PORTAMENTO/GLISSANDO";
/// TREMOLO/CHORUS: list item [15]; page 13, "[15] TREMOLO/CHORUS SECTION".
const TREMOLO_CHORUS: &str = "TREMOLO/CHORUS";

// A channel's tone is one of the two identical programmable panels,
// "PANEL I and PANEL II" (page 15), each in the four sections of Section
// III: "[20-25] The VCO" (page 15), "[26-34] VCF" (page 16), "[35-41] VCA"
// (page 18), which holds the sine wave lever ("even though it is part of
// the VCO electronics, is located in the VCA section", page 15) and VCF
// LEVEL, and "[42-45] TOUCH RESPONSE" (page 23).

/// Channel I's VCO.
const PANEL_I_VCO: &str = "PANEL I VCO";
/// Channel I's VCF.
const PANEL_I_VCF: &str = "PANEL I VCF";
/// Channel I's VCA.
const PANEL_I_VCA: &str = "PANEL I VCA";
/// Channel I's TOUCH RESPONSE.
const PANEL_I_TOUCH_RESPONSE: &str = "PANEL I TOUCH RESPONSE";
/// Channel II's VCO.
const PANEL_II_VCO: &str = "PANEL II VCO";
/// Channel II's VCF.
const PANEL_II_VCF: &str = "PANEL II VCF";
/// Channel II's VCA.
const PANEL_II_VCA: &str = "PANEL II VCA";
/// Channel II's TOUCH RESPONSE.
const PANEL_II_TOUCH_RESPONSE: &str = "PANEL II TOUCH RESPONSE";

/// FEET I's and FEET II's stops, from the top of the panel, 16′ to 2′
/// (S80-15; owner's manual, page 8, item [5]).
const FEET: [&str; 6] = ["feet_16", "feet_8", "feet_5_1_3", "feet_4", "feet_2_2_3", "feet_2"];
/// SUB OSCILLATOR FUNCTION's waveforms, from the top of the panel: sine,
/// sawtooth, inverted sawtooth, square, NOISE and EXT (S80-15; owner's
/// manual, page 9, item [11] A).
const FUNCTIONS: [&str; 6] = ["sine", "sawtooth", "inverted_sawtooth", "square", "noise", "external"];
/// The PORTAMENTO/GLISSANDO selector's positions, left to right:
/// PORTAMENTO, off and GLISSANDO (S80-27).
const GLIDE_MODES: [&str; 3] = ["portamento", "off", "glissando"];
const _: () = assert!(
    FEET.len() == SELECTOR_BANDS.len()
        && FUNCTIONS.len() == SELECTOR_BANDS.len()
        && GLIDE_MODES.len() == GLIDE_BANDS.len()
);

/// The bands `field` is read in, if it is a selector read in bands: FEET,
/// SUB OSCILLATOR FUNCTION (S80-15) and GLIDE MODE (S80-27). Such a
/// setting is a [`Unit::Choice`] of its positions, read as the position
/// its byte's band selects and sent as the lowest value of that band.
fn bands_of(field: &PatchField) -> Option<Bands> {
    match field.name {
        "feet_1" | "feet_2" | "sub_oscillator_function" => Some(Bands::each(&SELECTOR_BANDS)),
        "glide_mode" => Some(Bands::each(&GLIDE_BANDS)),
        _ => None,
    }
}

/// The value of setting `number` whose byte is `byte`, in the setting's
/// own scale: a selector read in bands is the position its band selects,
/// any other the byte held to the setting's range. `None` past the table.
#[must_use]
pub fn byte_value(number: u16, byte: u8) -> Option<i32> {
    let field = PARAMETERS.get(usize::from(number))?;
    Some(bands_of(field).map_or(field.hold(i32::from(byte)), |bands| i32::from(bands.position(byte))))
}

/// The byte setting `field` is given for `value`: the value checked
/// against the field's range, and a selector read in bands its position's
/// canonical value.
fn value_byte(field: &PatchField, value: i32) -> Result<u8, SettingError> {
    let value = field.check(value)?;
    match bands_of(field) {
        Some(bands) => usize::try_from(value).ok().and_then(|place| bands.value(place)).ok_or(SettingError::OutOfRange),
        None => u8::try_from(value).map_err(|_| SettingError::OutOfRange),
    }
}

/// The settings. The main controls are the master levers a player rides:
/// BRILLIANCE, RESONANCE, MIX I-II and DETUNE CH II.
///
/// Every lever is a [`Unit::Position`]: `law.rs` carries each along its
/// own curve, in octaves to the volt (S80-13). The switches are 0 to 64
/// off and 65 to 127 on (S80-14, `patch::SWITCH_ON_FROM`). FEET, the sub
/// oscillator's FUNCTION and GLIDE MODE are selectors read in bands of
/// the controller's travel (S80-15, S80-27), so they are choices of their
/// positions, each sent as the lowest value of its band.
pub const PARAMETERS: [PatchField; PATCH_BYTES] = [
    PatchField::choice("feet_1", &FEET).group(FEET_I_II),
    PatchField::choice("feet_2", &FEET).group(FEET_I_II),
    PatchField::range("detune_channel_2", 0, 127).group(DETUNE_CH_II).main(),
    PatchField::range("mix", 0, 127).group(MIX_I_II).main(),
    PatchField::range("brilliance", 0, 127).group(BRILLIANCE).main(),
    PatchField::range("resonance", 0, 127).group(RESONANCE).main(),
    PatchField::range("keyboard_brilliance_low", 0, 127).group(KEYBOARD_CONTROL),
    PatchField::range("keyboard_brilliance_high", 0, 127).group(KEYBOARD_CONTROL),
    PatchField::range("keyboard_level_low", 0, 127).group(KEYBOARD_CONTROL),
    PatchField::range("keyboard_level_high", 0, 127).group(KEYBOARD_CONTROL),
    PatchField::choice("sub_oscillator_function", &FUNCTIONS).group(SUB_OSCILLATOR),
    PatchField::range("sub_oscillator_speed", 0, 127).group(SUB_OSCILLATOR),
    PatchField::range("sub_oscillator_vco", 0, 127).group(SUB_OSCILLATOR),
    PatchField::range("sub_oscillator_vcf", 0, 127).group(SUB_OSCILLATOR),
    PatchField::range("sub_oscillator_vca", 0, 127).group(SUB_OSCILLATOR),
    PatchField::range("touch_pitch_bend", 0, 127).group(TOUCH_RESPONSE),
    PatchField::range("touch_speed", 0, 127).group(TOUCH_RESPONSE),
    PatchField::range("touch_vco", 0, 127).group(TOUCH_RESPONSE),
    PatchField::range("touch_vcf", 0, 127).group(TOUCH_RESPONSE),
    PatchField::range("ring_modulator_attack_time", 0, 127).group(RING_MODULATOR),
    PatchField::range("ring_modulator_decay_time", 0, 127).group(RING_MODULATOR),
    PatchField::range("ring_modulator_depth", 0, 127).group(RING_MODULATOR),
    PatchField::range("ring_modulator_speed", 0, 127).group(RING_MODULATOR),
    PatchField::range("ring_modulator_modulation", 0, 127).group(RING_MODULATOR),
    PatchField::range("sustain_mode", 0, 127).unit(Unit::Switch).group(SUSTAIN),
    PatchField::range("sustain", 0, 127).group(SUSTAIN),
    PatchField::choice("glide_mode", &GLIDE_MODES).group(PORTAMENTO_GLISSANDO),
    PatchField::range("glide_speed", 0, 127).group(PORTAMENTO_GLISSANDO),
    PatchField::range("tremolo_chorus", 0, 127).unit(Unit::Switch).group(TREMOLO_CHORUS),
    PatchField::range("chorus", 0, 127).unit(Unit::Switch).group(TREMOLO_CHORUS),
    PatchField::range("tremolo", 0, 127).unit(Unit::Switch).group(TREMOLO_CHORUS),
    PatchField::range("tremolo_chorus_speed", 0, 127).group(TREMOLO_CHORUS),
    PatchField::range("tremolo_chorus_depth", 0, 127).group(TREMOLO_CHORUS),
    PatchField::range("channel_1_pwm_speed", 0, 127).group(PANEL_I_VCO),
    PatchField::range("channel_1_pwm", 0, 127).group(PANEL_I_VCO),
    PatchField::range("channel_1_pw", 0, 127).group(PANEL_I_VCO),
    PatchField::range("channel_1_square", 0, 127).unit(Unit::Switch).group(PANEL_I_VCO),
    PatchField::range("channel_1_sawtooth", 0, 127).unit(Unit::Switch).group(PANEL_I_VCO),
    PatchField::range("channel_1_noise", 0, 127).group(PANEL_I_VCO),
    PatchField::range("channel_1_hpf", 0, 127).group(PANEL_I_VCF),
    PatchField::range("channel_1_hpf_resonance", 0, 127).group(PANEL_I_VCF),
    PatchField::range("channel_1_lpf", 0, 127).group(PANEL_I_VCF),
    PatchField::range("channel_1_lpf_resonance", 0, 127).group(PANEL_I_VCF),
    PatchField::range("channel_1_filter_initial_level", 0, 127).group(PANEL_I_VCF),
    PatchField::range("channel_1_filter_attack_level", 0, 127).group(PANEL_I_VCF),
    PatchField::range("channel_1_filter_attack", 0, 127).group(PANEL_I_VCF),
    PatchField::range("channel_1_filter_decay", 0, 127).group(PANEL_I_VCF),
    PatchField::range("channel_1_filter_release", 0, 127).group(PANEL_I_VCF),
    PatchField::range("channel_1_vcf_level", 0, 127).group(PANEL_I_VCA),
    PatchField::range("channel_1_sine", 0, 127).group(PANEL_I_VCA),
    PatchField::range("channel_1_amplifier_attack", 0, 127).group(PANEL_I_VCA),
    PatchField::range("channel_1_amplifier_decay", 0, 127).group(PANEL_I_VCA),
    PatchField::range("channel_1_amplifier_sustain", 0, 127).group(PANEL_I_VCA),
    PatchField::range("channel_1_amplifier_release", 0, 127).group(PANEL_I_VCA),
    PatchField::range("channel_1_level", 0, 127).group(PANEL_I_VCA),
    PatchField::range("channel_1_initial_brilliance", 0, 127).group(PANEL_I_TOUCH_RESPONSE),
    PatchField::range("channel_1_initial_level", 0, 127).group(PANEL_I_TOUCH_RESPONSE),
    PatchField::range("channel_1_after_brilliance", 0, 127).group(PANEL_I_TOUCH_RESPONSE),
    PatchField::range("channel_1_after_level", 0, 127).group(PANEL_I_TOUCH_RESPONSE),
    PatchField::range("channel_2_pwm_speed", 0, 127).group(PANEL_II_VCO),
    PatchField::range("channel_2_pwm", 0, 127).group(PANEL_II_VCO),
    PatchField::range("channel_2_pw", 0, 127).group(PANEL_II_VCO),
    PatchField::range("channel_2_square", 0, 127).unit(Unit::Switch).group(PANEL_II_VCO),
    PatchField::range("channel_2_sawtooth", 0, 127).unit(Unit::Switch).group(PANEL_II_VCO),
    PatchField::range("channel_2_noise", 0, 127).group(PANEL_II_VCO),
    PatchField::range("channel_2_hpf", 0, 127).group(PANEL_II_VCF),
    PatchField::range("channel_2_hpf_resonance", 0, 127).group(PANEL_II_VCF),
    PatchField::range("channel_2_lpf", 0, 127).group(PANEL_II_VCF),
    PatchField::range("channel_2_lpf_resonance", 0, 127).group(PANEL_II_VCF),
    PatchField::range("channel_2_filter_initial_level", 0, 127).group(PANEL_II_VCF),
    PatchField::range("channel_2_filter_attack_level", 0, 127).group(PANEL_II_VCF),
    PatchField::range("channel_2_filter_attack", 0, 127).group(PANEL_II_VCF),
    PatchField::range("channel_2_filter_decay", 0, 127).group(PANEL_II_VCF),
    PatchField::range("channel_2_filter_release", 0, 127).group(PANEL_II_VCF),
    PatchField::range("channel_2_vcf_level", 0, 127).group(PANEL_II_VCA),
    PatchField::range("channel_2_sine", 0, 127).group(PANEL_II_VCA),
    PatchField::range("channel_2_amplifier_attack", 0, 127).group(PANEL_II_VCA),
    PatchField::range("channel_2_amplifier_decay", 0, 127).group(PANEL_II_VCA),
    PatchField::range("channel_2_amplifier_sustain", 0, 127).group(PANEL_II_VCA),
    PatchField::range("channel_2_amplifier_release", 0, 127).group(PANEL_II_VCA),
    PatchField::range("channel_2_level", 0, 127).group(PANEL_II_VCA),
    PatchField::range("channel_2_initial_brilliance", 0, 127).group(PANEL_II_TOUCH_RESPONSE),
    PatchField::range("channel_2_initial_level", 0, 127).group(PANEL_II_TOUCH_RESPONSE),
    PatchField::range("channel_2_after_brilliance", 0, 127).group(PANEL_II_TOUCH_RESPONSE),
    PatchField::range("channel_2_after_level", 0, 127).group(PANEL_II_TOUCH_RESPONSE),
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
    byte_value(number, patch.byte(place_of_parameter(number)?))
}

/// Sets setting `number` of `patch` to `value`.
///
/// # Errors
/// [`SettingError::NoSuchSetting`] past the table;
/// [`SettingError::OutOfRange`] for a value outside the setting's range.
pub fn set_parameter(patch: &mut Patch, number: u16, value: i32) -> Result<(), SettingError> {
    let field = PARAMETERS.get(usize::from(number)).ok_or(SettingError::NoSuchSetting)?;
    let place = place_of_parameter(number).ok_or(SettingError::NoSuchSetting)?;
    patch.set_byte(place, value_byte(field, value)?);
    Ok(())
}

/// The value setting `number` takes when nothing sets it: its value in the
/// default patch, which is the one place the default is defined; `None`
/// past the table.
#[must_use]
pub fn default_value(number: u16) -> Option<i32> {
    parameter(&Patch::DEFAULT, number)
}

/// The message that sets setting `number` to `value` on part `part`, the
/// MIDI channel 0 to 15: the control change of the controller of the
/// setting's byte of the patch, its value the byte (S80-33), a selector's
/// the lowest value of its position's band (S80-15, S80-27).
///
/// # Errors
/// [`SettingError::NoSuchSetting`] past the table;
/// [`SettingError::OutOfRange`] for a value outside the setting's range;
/// [`SettingError::NoSuchPart`] for a part above 15.
pub fn setting_messages(part: u8, number: u16, value: i32) -> Result<SettingMessages, SettingError> {
    let field = PARAMETERS.get(usize::from(number)).ok_or(SettingError::NoSuchSetting)?;
    let byte = value_byte(field, value)?;
    let place = place_of_parameter(number).ok_or(SettingError::NoSuchSetting)?;
    let controller = controller_of(place).ok_or(SettingError::NoSuchSetting)?;
    SettingMessages::channel(&[control_change(part, controller, byte)?]).ok_or(SettingError::NoSuchSetting)
}
