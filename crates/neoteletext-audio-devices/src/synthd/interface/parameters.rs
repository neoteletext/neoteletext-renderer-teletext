//! synthd's settings. Each is one control of the panel: a pair of
//! controllers, its 14-bit number, coarse x 128 + fine (SD-18), or a single
//! controller's value. A number is never reused or reordered, and new
//! settings are added at the end.

use super::{LAYOUT, PAIR_MAX, PATCH_BYTES, Role, byte, pair, pair_bytes};
use crate::midi::{
    Bands, DATA_MAX, Linear, MOST_SETTING_CHANNEL_MESSAGES, PatchField, SettingError, SettingMessages, Unit,
    control_change,
};

// The panel sections are those printed on the front panel and headed in
// the owner's manual ("A guide to the operation of the Mini Moog Model D"), cited by printed page.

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

/// A pair's greatest number, 16,383, as the laws' arithmetic reads it.
const PAIR_MOST: i32 = PAIR_MAX as i32;
/// Half a pair's greatest number, rounded down: SD-18's rounding term.
const PAIR_HALF: i32 = PAIR_MOST / 2;
/// The middle number of a pair, 8,192: coarse 64, fine 0.
const PAIR_MIDDLE: i32 = PAIR_HALF + 1;
/// One controller's greatest value, 127, as SD-19's law reads it.
const SINGLE_MOST: i32 = DATA_MAX as i32;
/// The tenths of a division a dial of 0 to 10 has: 100.
const DIAL_TENTHS: i32 = 100;
/// Tenths: a division's tenths are the amount the dials' fields hold.
const TENTHS: i32 = 10;
/// Hundredths: CUTOFF FREQUENCY's field holds hundredths of a division.
const HUNDREDTHS: i32 = 100;

/// SD-18 item 1's law of a pair, the field in `1 ÷ fraction` of `unit`:
/// `field = lowest + floor((number × span + 8,191) ÷ 16,383)`.
const fn pair_law(unit: Unit, fraction: i32, lowest: i32, span: i32) -> Linear {
    Linear::new(unit, lowest.saturating_mul(PAIR_MOST).saturating_add(PAIR_HALF), span, PAIR_MOST).in_parts(fraction)
}

/// SD-18 item 1's law for a dial of 0 to 10, in tenths of a division.
const DIAL: Linear = pair_law(Unit::Divisions, TENTHS, 0, DIAL_TENTHS);
/// SD-18 item 1's law for an ATTACK or DECAY TIME: 0 to 10,000 ms.
const TIME: Linear = pair_law(Unit::Milliseconds, 1, 0, 10_000);
/// SD-18 item 1's law for a FREQUENCY knob: −700 to +700 cents.
const FREQUENCY: Linear = pair_law(Unit::Cents, 1, -700, 1_400);
/// SD-19's law of a knob in one controller: `floor((value × 100 + 63) ÷
/// 127)` tenths of a division.
const SINGLE_DIAL: Linear = Linear::new(Unit::Divisions, SINGLE_MOST / 2, DIAL_TENTHS, SINGLE_MOST).in_parts(TENTHS);
/// SD-18 item 2's law for AMOUNT OF CONTOUR: 0 below the middle, and from
/// it `floor(((number − 8,192) × 100 + 4,095) ÷ 8,191)` tenths of a
/// division.
const CONTOUR: Linear = Linear::new(
    Unit::Divisions,
    (PAIR_HALF / 2).saturating_sub(PAIR_MIDDLE.saturating_mul(DIAL_TENTHS)),
    DIAL_TENTHS,
    PAIR_HALF,
)
.in_parts(TENTHS)
.held(PAIR_MIDDLE, PAIR_MOST);

/// Oscillators 1 and 2's WAVEFORM positions, from the left: "triangular,
/// sawtooth-triangular, sawtooth, square, wide rectangular, and narrow
/// rectangular" (owner's manual, page 4; synthd.md SD-17 table D).
const WAVEFORMS: [&str; 6] =
    ["triangular", "sawtooth_triangular", "sawtooth", "square", "wide_rectangular", "narrow_rectangular"];
/// Oscillator 3's: "Oscillator 3 substitutes a reverse sawtooth for the
/// sawtooth-triangular" (owner's manual, page 4; SD-17 table D).
const OSCILLATOR_3_WAVEFORMS: [&str; 6] =
    ["triangular", "reverse_sawtooth", "sawtooth", "square", "wide_rectangular", "narrow_rectangular"];
/// The canonical value of each WAVEFORM position, the lowest of its band:
/// values 0 to 21 position 0, 22 to 42 position 1, 43 to 63 position 2,
/// 64 to 85 position 3, 86 to 106 position 4 and 107 to 127 position 5
/// (SD-20 item 5).
pub const WAVEFORM_VALUES: [u8; 6] = [0, 22, 43, 64, 86, 107];
/// The WAVEFORM selectors' bands: position `floor(value × 6 ÷ 128)`, each
/// sent as the lowest value of its band (SD-20 item 5).
const WAVEFORM_BANDS: Bands = Bands::each(&WAVEFORM_VALUES);
const _: () =
    assert!(WAVEFORMS.len() == WAVEFORM_VALUES.len() && OSCILLATOR_3_WAVEFORMS.len() == WAVEFORM_VALUES.len());

/// The RANGE switch's footages that an octave controller selects, 32′ to
/// 2′ (owner's manual, page 4; SD-17 table C); LO is the LO/HI switch's.
const FOOTAGES: [&str; 5] = ["feet_32", "feet_16", "feet_8", "feet_4", "feet_2"];
/// The canonical value of each footage, the lowest of its band: 0 to 15
/// 32′, 16 to 31 16′, 32 to 47 8′, 48 to 63 4′, 64 to 127 2′, the adopted map's
/// 1′ band from 80 folded to 2′ (SD-20 item 1).
pub const OCTAVE_VALUES: [u8; 5] = [0, 16, 32, 48, 64];
/// The octave controllers' bands, each footage sent as the lowest value of
/// its band (SD-20 item 1).
const OCTAVE_BANDS: Bands = Bands::each(&OCTAVE_VALUES);
const _: () = assert!(FOOTAGES.len() == OCTAVE_VALUES.len());

/// The selector read in bands that byte `place` of the patch carries, if
/// it carries one: the three octave controllers of the RANGE switches
/// (SD-20 item 1) and the three WAVEFORM selectors (item 5). Such a
/// setting is a [`Unit::Choice`] of its positions, read as the position
/// its byte's band selects and sent as the position's canonical value.
const fn bands_at(place: usize) -> Option<Bands> {
    match place {
        byte::OSCILLATOR_1_WAVEFORM | byte::OSCILLATOR_2_WAVEFORM | byte::OSCILLATOR_3_WAVEFORM => Some(WAVEFORM_BANDS),
        byte::OSCILLATOR_1_RANGE_OCTAVE | byte::OSCILLATOR_2_RANGE_OCTAVE | byte::OSCILLATOR_3_RANGE_OCTAVE => {
            Some(OCTAVE_BANDS)
        }
        _ => None,
    }
}

/// The value of a single control's byte at `place` in its setting's own
/// scale: a selector read in bands is the position its band selects.
fn single_value(place: usize, byte: u8) -> i32 {
    bands_at(place).map_or(i32::from(byte), |bands| i32::from(bands.position(byte)))
}

/// The byte a single control at `place` is given for its setting's
/// `value`, already checked against the setting's range: a selector read
/// in bands sends its position's canonical value.
fn single_byte(place: usize, value: u16) -> Result<u8, SettingError> {
    match bands_at(place) {
        Some(bands) => bands.value(usize::from(value)).ok_or(SettingError::OutOfRange),
        None => u8::try_from(value).map_err(|_| SettingError::OutOfRange),
    }
}

/// How many settings synthd has.
pub const PARAMETER_COUNT: usize = 42;

/// The settings.
///
/// Every knob is a [`Unit::Position`]: a pair's number spreads the dial's
/// own span (cents about the centre, milliseconds, tenths of a division)
/// over 0 to 16,383 (SD-18), and a single controller's over 0 to 127
/// (SD-19), so a step is no whole amount; the law of each, linear in the
/// dial's own units, is published (SD-17's tables A and B for the units
/// and spans). Oscillator 3's FREQUENCY reads 2.75 octaves either way
/// with OSC. 3 CONTROL off, which its law, of the field in cents, does
/// not say. The RANGE octave controllers are choices of the footages 32′
/// to 2′, each sent as the lowest value of its band of 16 (SD-20 item 1);
/// the WAVEFORM selectors are choices of their six waveforms, named as the
/// owner's manual names them (page 4), each sent as the lowest value of its
/// sixth of 128 (SD-20 item 5). Every two-position switch, LO/HI among
/// them, is off below 64 and on from 64 (SD-20 items 2 and 4), as
/// [`Unit::Switch`] promises.
pub const PARAMETERS: [PatchField; PARAMETER_COUNT] = [
    PatchField::range("glide", 0, 16383).group(CONTROLLERS).main().law(DIAL),
    PatchField::range("oscillator_2_frequency", 0, 16383).group(OSCILLATOR_BANK).law(FREQUENCY),
    PatchField::range("oscillator_3_frequency", 0, 16383).group(OSCILLATOR_BANK).law(FREQUENCY),
    PatchField::range("external_input_volume", 0, 16383).group(MIXER).law(DIAL),
    PatchField::range("oscillator_1_volume", 0, 16383).group(MIXER).law(DIAL),
    PatchField::range("oscillator_2_volume", 0, 16383).group(MIXER).law(DIAL),
    PatchField::range("oscillator_3_volume", 0, 16383).group(MIXER).law(DIAL),
    PatchField::range("noise_volume", 0, 16383).group(MIXER).law(DIAL),
    PatchField::range("cutoff_frequency", 0, 16383).group(MODIFIERS).main().law(pair_law(
        Unit::Octaves,
        HUNDREDTHS,
        -500,
        1_000,
    )),
    PatchField::range("emphasis", 0, 16383).group(MODIFIERS).main().law(DIAL),
    PatchField::range("filter_attack_time", 0, 16383).group(MODIFIERS).law(TIME),
    PatchField::range("filter_decay_time", 0, 16383).group(MODIFIERS).main().law(TIME),
    PatchField::range("filter_sustain_level", 0, 16383).group(MODIFIERS).law(DIAL),
    PatchField::range("amount_of_contour", 0, 16383).group(MODIFIERS).main().law(CONTOUR),
    PatchField::range("loudness_attack_time", 0, 16383).group(MODIFIERS).law(TIME),
    PatchField::range("loudness_decay_time", 0, 16383).group(MODIFIERS).law(TIME),
    PatchField::range("loudness_sustain_level", 0, 16383).group(MODIFIERS).law(DIAL),
    PatchField::range("glide_switch", 0, 127).unit(Unit::Switch).group(CONTROLLERS),
    PatchField::choice("oscillator_1_range_octave", &FOOTAGES).group(OSCILLATOR_BANK),
    PatchField::choice("oscillator_2_range_octave", &FOOTAGES).group(OSCILLATOR_BANK),
    PatchField::choice("oscillator_3_range_octave", &FOOTAGES).group(OSCILLATOR_BANK),
    PatchField::range("oscillator_3_control", 0, 127).unit(Unit::Switch).group(OSCILLATOR_BANK),
    PatchField::range("oscillator_3_range_lo_hi", 0, 127).unit(Unit::Switch).group(OSCILLATOR_BANK),
    PatchField::range("external_input_switch", 0, 127).unit(Unit::Switch).group(MIXER),
    PatchField::range("oscillator_1_switch", 0, 127).unit(Unit::Switch).group(MIXER),
    PatchField::range("oscillator_2_switch", 0, 127).unit(Unit::Switch).group(MIXER),
    PatchField::range("oscillator_3_switch", 0, 127).unit(Unit::Switch).group(MIXER),
    PatchField::range("noise_switch", 0, 127).unit(Unit::Switch).group(MIXER),
    PatchField::range("decay_switch", 0, 127).unit(Unit::Switch).group(CONTROLLERS),
    PatchField::range("tune", 0, 16383).group(CONTROLLERS).law(pair_law(Unit::Cents, 1, -242, 484)),
    PatchField::range("modulation_mix", 0, 127).group(CONTROLLERS).law(SINGLE_DIAL),
    PatchField::range("oscillator_1_range_lo_hi", 0, 127).unit(Unit::Switch).group(OSCILLATOR_BANK),
    PatchField::choice("oscillator_1_waveform", &WAVEFORMS).group(OSCILLATOR_BANK),
    PatchField::range("oscillator_2_range_lo_hi", 0, 127).unit(Unit::Switch).group(OSCILLATOR_BANK),
    PatchField::choice("oscillator_2_waveform", &WAVEFORMS).group(OSCILLATOR_BANK),
    PatchField::choice("oscillator_3_waveform", &OSCILLATOR_3_WAVEFORMS).group(OSCILLATOR_BANK),
    PatchField::range("main_output_volume", 0, 127).group(OUTPUT).law(SINGLE_DIAL),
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
        (_, Role::Single | Role::Fine) => single_value(place, *values.get(place)?),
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
            *values.get_mut(place).ok_or(SettingError::NoSuchSetting)? = single_byte(place, value)?;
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
/// its one controller with the value (SD-19, SD-20), a WAVEFORM selector's
/// the canonical value of its position (SD-20 item 5).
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
            let byte = single_byte(place, value)?;
            return SettingMessages::channel(&[control_change(part, single, byte)?]).ok_or(SettingError::NoSuchSetting);
        }
    };
    SettingMessages::channel(&messages).ok_or(SettingError::NoSuchSetting)
}
