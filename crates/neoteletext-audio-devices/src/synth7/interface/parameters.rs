//! synth7's settings. Numbers 0 to 125 are the six operators' settings,
//! operator 1 first, 21 each; 126 to 155 the voice's own, which are voice
//! parameters 126 to 155 (S7-28); 156 to 169 the function parameters 64 to
//! 77 (S7-33). The voice parameters count the operators from operator 6, so
//! operator `k`'s setting `j` is voice parameter `(6 - k) x 21 + j`. A
//! number is never reused or reordered, and new settings are added at the
//! end.

use crate::midi::{
    CHANNEL_MASK, Linear, MOST_SETTING_EXCLUSIVE_BYTES, PatchField, SettingError, SettingMessages, Unit,
};
use crate::synth7::Functions;
use crate::synth7::functions::{FIRST_FUNCTION_PARAMETER, FUNCTION_PARAMETERS};
use crate::synth7::patch::{OPERATOR_PARAMETERS, OPERATOR_SWITCH_PARAMETER, OPERATORS, Patch, VOICE_PARAMETERS};
use crate::synth7::sysex::{PARAMETER_CHANGE_BYTES, Parameter, ParameterChange, parameter_change};

/// The settings of the operators: the voice parameters before the
/// voice's own.
const OPERATOR_FIELDS: usize = OPERATORS * OPERATOR_PARAMETERS;
/// How many settings: the voice parameters 0 to 155 and the function
/// parameters.
pub const PARAMETER_COUNT: usize = VOICE_PARAMETERS + 1 + FUNCTION_PARAMETERS;
// S7-28: 6 operators of 21, then voice parameters 126 to 155, the operator
// switch the last; S7-33: 14 function parameters.
const _: () = assert!(OPERATOR_FIELDS == 126 && OPERATOR_SWITCH_PARAMETER as usize == VOICE_PARAMETERS);
const _: () = assert!(PARAMETER_COUNT == 170);

// The groups are synth7's, as the DX7 operating manual prints them over the
// keys of EDIT MODE (printed pages 12 to 17) and as headings of its VOICE
// DATA LIST (printed page 28), which also groups the function parameters.

/// "OPERATOR ON-OFF": DX7 manual, printed page 12 (EDIT MODE).
const OPERATOR_ON_OFF: &str = "OPERATOR ON-OFF";
/// "ALGORITHM": DX7 manual, printed page 12 (EDIT MODE), key 7.
const ALGORITHM: &str = "ALGORITHM";
/// "FEEDBACK": DX7 manual, printed page 13 (EDIT MODE), key 8.
const FEEDBACK: &str = "FEEDBACK";
/// "LFO": DX7 manual, printed page 13 (EDIT MODE), keys 9 to 14.
const LFO: &str = "LFO";
/// "MOD. SENSITIVITY": DX7 manual, printed page 14 (EDIT MODE), keys 15
/// (PITCH, the voice's) and 16 (AMPLITUDE, each operator's).
const MOD_SENSITIVITY: &str = "MOD. SENSITIVITY";
/// "OSCILLATOR": DX7 manual, printed page 14 (EDIT MODE), keys 17 to 20;
/// key 17 is "MODE/SYNC", so the voice's oscillator sync is here too.
const OSCILLATOR: &str = "OSCILLATOR";
/// "EG": DX7 manual, printed page 15 (EDIT MODE), keys 21 and 22.
const EG: &str = "EG";
/// "KEYBOARD LEVEL SCALING": DX7 manual, printed page 16 (EDIT MODE), keys
/// 23 to 25.
const KEYBOARD_LEVEL_SCALING: &str = "KEYBOARD LEVEL SCALING";
/// "KEYBOARD RATE SCALING": DX7 manual, printed page 16 (EDIT MODE), key 26.
const KEYBOARD_RATE_SCALING: &str = "KEYBOARD RATE SCALING";
/// "OPERATOR": DX7 manual, printed page 16 (EDIT MODE), keys 27 (OUTPUT
/// LEVEL) and 28 (KEY VELOCITY SENSITIVITY).
const OPERATOR: &str = "OPERATOR";
/// "PITCH EG": DX7 manual, printed page 17 (EDIT MODE), keys 29 and 30.
const PITCH_EG: &str = "PITCH EG";
/// "KEY TRANSPOSE": DX7 manual, printed page 17 (EDIT MODE), key 31.
const KEY_TRANSPOSE: &str = "KEY TRANSPOSE";
/// "VOICE NAME": DX7 manual, printed page 17 (EDIT MODE), key 32.
const VOICE_NAME: &str = "VOICE NAME";
/// "POLY/MONO": DX7 manual, printed page 28 (VOICE DATA LIST), key 2.
const POLY_MONO: &str = "POLY/MONO";
/// "PITCH BEND": DX7 manual, printed page 28 (VOICE DATA LIST), keys 3 and
/// 4.
const PITCH_BEND: &str = "PITCH BEND";
/// "PORTAMENTO": DX7 manual, printed page 28 (VOICE DATA LIST), keys 5 to 7.
const PORTAMENTO: &str = "PORTAMENTO";
/// "MODULATION WHEEL": DX7 manual, printed page 28 (VOICE DATA LIST), keys
/// 17 to 20.
const MODULATION_WHEEL: &str = "MODULATION WHEEL";
/// "FOOT CONTROL": DX7 manual, printed page 28 (VOICE DATA LIST), keys 21
/// to 24.
const FOOT_CONTROL: &str = "FOOT CONTROL";
/// "BREATH CONTROL": DX7 manual, printed page 28 (VOICE DATA LIST), keys 25
/// to 28.
const BREATH_CONTROL: &str = "BREATH CONTROL";
/// "AFTER TOUCH": DX7 manual, printed page 28 (VOICE DATA LIST), keys 29 to
/// 32.
const AFTER_TOUCH: &str = "AFTER TOUCH";

/// KEY TRANSPOSE's middle value, which transposes nothing (S7-8).
const TRANSPOSE_MIDDLE: i32 = 24;

/// The keyboard level scaling curves, 0 to 3: "0 −LIN, 1 −EXP, 2 +EXP,
/// 3 +LIN" (TX7 manual, printed page 39, note *2; the DX7 manual's figure
/// on page 16; S7-31).
const CURVES: [&str; 4] = ["minus_linear", "minus_exponential", "plus_exponential", "plus_linear"];
/// An operator's OSCILLATOR MODE: "“0” frequency ratio, “1” fixed
/// frequency" (TX7 manual, printed page 39, note *3; S7-31).
const OSCILLATOR_MODES: [&str; 2] = ["ratio", "fixed"];
/// LFO WAVE, 0 to 5: triangle, sawtooth down, sawtooth up, square, sine,
/// sample and hold (TX7 manual, printed page 39, note *6;
/// the DX7 manual's page 13; S7-31).
const LFO_WAVES: [&str; 6] = ["triangle", "sawtooth_down", "sawtooth_up", "square", "sine", "sample_and_hold"];
/// MONO/POLY MODE CHANGE: 0 poly, 1 mono (the DX7 manual's page 6; S7-33,
/// parameter 64).
const MONO_POLY: [&str; 2] = ["poly", "mono"];
/// PORTAMENTO MODE: 0 is SUS-KEY P RETAIN in poly mode and FINGERED PORTA
/// in mono mode, 1 is SUS-KEY P FOLLOW and FULL TIME PORTA
/// (the DX7 manual's page 6, where one key makes both of each; S7-27).
/// Each name says both, since which applies is the mode's.
const PORTAMENTO_MODES: [&str; 2] = ["retain_or_fingered", "follow_or_full_time"];

/// The settings. A static, not a const: with each field's inert reason a
/// string, the table is past Clippy's size for an array copied into every
/// use.
pub static PARAMETERS: [PatchField; PARAMETER_COUNT] = [
    // Each operator's settings are the numbers the instrument synth7 models works in (S7-28),
    // which its display shows as levels and rates 0 to 99, as detune -7 to +7,
    // as a break point A-1 to C8 and as a ratio or hertz for the frequency:
    // none is a physical amount in equal steps from zero. The curves (-LIN,
    // -EXP, +EXP, +LIN) and the oscillator mode (RATIO, FIXED) are choices
    // named by the numbers' meanings (S7-31), each position its number.
    PatchField::range("op1_eg_rate_1", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op1_eg_rate_2", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op1_eg_rate_3", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op1_eg_rate_4", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op1_eg_level_1", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op1_eg_level_2", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op1_eg_level_3", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op1_eg_level_4", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op1_break_point", 0, 99).unit(Unit::Shown).group(KEYBOARD_LEVEL_SCALING),
    PatchField::range("op1_left_depth", 0, 99).unit(Unit::Shown).group(KEYBOARD_LEVEL_SCALING),
    PatchField::range("op1_right_depth", 0, 99).unit(Unit::Shown).group(KEYBOARD_LEVEL_SCALING),
    PatchField::choice("op1_left_curve", &CURVES).group(KEYBOARD_LEVEL_SCALING),
    PatchField::choice("op1_right_curve", &CURVES).group(KEYBOARD_LEVEL_SCALING),
    PatchField::range("op1_rate_scaling", 0, 7).unit(Unit::Shown).group(KEYBOARD_RATE_SCALING),
    PatchField::range("op1_amplitude_sensitivity", 0, 3).unit(Unit::Shown).group(MOD_SENSITIVITY),
    PatchField::range("op1_velocity_sensitivity", 0, 7).unit(Unit::Shown).group(OPERATOR),
    PatchField::range("op1_output_level", 0, 99).unit(Unit::Shown).group(OPERATOR).main(),
    PatchField::choice("op1_oscillator_mode", &OSCILLATOR_MODES).group(OSCILLATOR),
    PatchField::range("op1_frequency_coarse", 0, 31).unit(Unit::Shown).group(OSCILLATOR),
    PatchField::range("op1_frequency_fine", 0, 99).unit(Unit::Shown).group(OSCILLATOR),
    PatchField::range("op1_detune", 0, 14).unit(Unit::Shown).group(OSCILLATOR),
    PatchField::range("op2_eg_rate_1", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op2_eg_rate_2", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op2_eg_rate_3", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op2_eg_rate_4", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op2_eg_level_1", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op2_eg_level_2", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op2_eg_level_3", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op2_eg_level_4", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op2_break_point", 0, 99).unit(Unit::Shown).group(KEYBOARD_LEVEL_SCALING),
    PatchField::range("op2_left_depth", 0, 99).unit(Unit::Shown).group(KEYBOARD_LEVEL_SCALING),
    PatchField::range("op2_right_depth", 0, 99).unit(Unit::Shown).group(KEYBOARD_LEVEL_SCALING),
    PatchField::choice("op2_left_curve", &CURVES).group(KEYBOARD_LEVEL_SCALING),
    PatchField::choice("op2_right_curve", &CURVES).group(KEYBOARD_LEVEL_SCALING),
    PatchField::range("op2_rate_scaling", 0, 7).unit(Unit::Shown).group(KEYBOARD_RATE_SCALING),
    PatchField::range("op2_amplitude_sensitivity", 0, 3).unit(Unit::Shown).group(MOD_SENSITIVITY),
    PatchField::range("op2_velocity_sensitivity", 0, 7).unit(Unit::Shown).group(OPERATOR),
    PatchField::range("op2_output_level", 0, 99).unit(Unit::Shown).group(OPERATOR).main(),
    PatchField::choice("op2_oscillator_mode", &OSCILLATOR_MODES).group(OSCILLATOR),
    PatchField::range("op2_frequency_coarse", 0, 31).unit(Unit::Shown).group(OSCILLATOR),
    PatchField::range("op2_frequency_fine", 0, 99).unit(Unit::Shown).group(OSCILLATOR),
    PatchField::range("op2_detune", 0, 14).unit(Unit::Shown).group(OSCILLATOR),
    PatchField::range("op3_eg_rate_1", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op3_eg_rate_2", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op3_eg_rate_3", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op3_eg_rate_4", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op3_eg_level_1", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op3_eg_level_2", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op3_eg_level_3", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op3_eg_level_4", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op3_break_point", 0, 99).unit(Unit::Shown).group(KEYBOARD_LEVEL_SCALING),
    PatchField::range("op3_left_depth", 0, 99).unit(Unit::Shown).group(KEYBOARD_LEVEL_SCALING),
    PatchField::range("op3_right_depth", 0, 99).unit(Unit::Shown).group(KEYBOARD_LEVEL_SCALING),
    PatchField::choice("op3_left_curve", &CURVES).group(KEYBOARD_LEVEL_SCALING),
    PatchField::choice("op3_right_curve", &CURVES).group(KEYBOARD_LEVEL_SCALING),
    PatchField::range("op3_rate_scaling", 0, 7).unit(Unit::Shown).group(KEYBOARD_RATE_SCALING),
    PatchField::range("op3_amplitude_sensitivity", 0, 3).unit(Unit::Shown).group(MOD_SENSITIVITY),
    PatchField::range("op3_velocity_sensitivity", 0, 7).unit(Unit::Shown).group(OPERATOR),
    PatchField::range("op3_output_level", 0, 99).unit(Unit::Shown).group(OPERATOR).main(),
    PatchField::choice("op3_oscillator_mode", &OSCILLATOR_MODES).group(OSCILLATOR),
    PatchField::range("op3_frequency_coarse", 0, 31).unit(Unit::Shown).group(OSCILLATOR),
    PatchField::range("op3_frequency_fine", 0, 99).unit(Unit::Shown).group(OSCILLATOR),
    PatchField::range("op3_detune", 0, 14).unit(Unit::Shown).group(OSCILLATOR),
    PatchField::range("op4_eg_rate_1", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op4_eg_rate_2", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op4_eg_rate_3", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op4_eg_rate_4", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op4_eg_level_1", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op4_eg_level_2", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op4_eg_level_3", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op4_eg_level_4", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op4_break_point", 0, 99).unit(Unit::Shown).group(KEYBOARD_LEVEL_SCALING),
    PatchField::range("op4_left_depth", 0, 99).unit(Unit::Shown).group(KEYBOARD_LEVEL_SCALING),
    PatchField::range("op4_right_depth", 0, 99).unit(Unit::Shown).group(KEYBOARD_LEVEL_SCALING),
    PatchField::choice("op4_left_curve", &CURVES).group(KEYBOARD_LEVEL_SCALING),
    PatchField::choice("op4_right_curve", &CURVES).group(KEYBOARD_LEVEL_SCALING),
    PatchField::range("op4_rate_scaling", 0, 7).unit(Unit::Shown).group(KEYBOARD_RATE_SCALING),
    PatchField::range("op4_amplitude_sensitivity", 0, 3).unit(Unit::Shown).group(MOD_SENSITIVITY),
    PatchField::range("op4_velocity_sensitivity", 0, 7).unit(Unit::Shown).group(OPERATOR),
    PatchField::range("op4_output_level", 0, 99).unit(Unit::Shown).group(OPERATOR).main(),
    PatchField::choice("op4_oscillator_mode", &OSCILLATOR_MODES).group(OSCILLATOR),
    PatchField::range("op4_frequency_coarse", 0, 31).unit(Unit::Shown).group(OSCILLATOR),
    PatchField::range("op4_frequency_fine", 0, 99).unit(Unit::Shown).group(OSCILLATOR),
    PatchField::range("op4_detune", 0, 14).unit(Unit::Shown).group(OSCILLATOR),
    PatchField::range("op5_eg_rate_1", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op5_eg_rate_2", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op5_eg_rate_3", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op5_eg_rate_4", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op5_eg_level_1", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op5_eg_level_2", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op5_eg_level_3", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op5_eg_level_4", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op5_break_point", 0, 99).unit(Unit::Shown).group(KEYBOARD_LEVEL_SCALING),
    PatchField::range("op5_left_depth", 0, 99).unit(Unit::Shown).group(KEYBOARD_LEVEL_SCALING),
    PatchField::range("op5_right_depth", 0, 99).unit(Unit::Shown).group(KEYBOARD_LEVEL_SCALING),
    PatchField::choice("op5_left_curve", &CURVES).group(KEYBOARD_LEVEL_SCALING),
    PatchField::choice("op5_right_curve", &CURVES).group(KEYBOARD_LEVEL_SCALING),
    PatchField::range("op5_rate_scaling", 0, 7).unit(Unit::Shown).group(KEYBOARD_RATE_SCALING),
    PatchField::range("op5_amplitude_sensitivity", 0, 3).unit(Unit::Shown).group(MOD_SENSITIVITY),
    PatchField::range("op5_velocity_sensitivity", 0, 7).unit(Unit::Shown).group(OPERATOR),
    PatchField::range("op5_output_level", 0, 99).unit(Unit::Shown).group(OPERATOR).main(),
    PatchField::choice("op5_oscillator_mode", &OSCILLATOR_MODES).group(OSCILLATOR),
    PatchField::range("op5_frequency_coarse", 0, 31).unit(Unit::Shown).group(OSCILLATOR),
    PatchField::range("op5_frequency_fine", 0, 99).unit(Unit::Shown).group(OSCILLATOR),
    PatchField::range("op5_detune", 0, 14).unit(Unit::Shown).group(OSCILLATOR),
    PatchField::range("op6_eg_rate_1", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op6_eg_rate_2", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op6_eg_rate_3", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op6_eg_rate_4", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op6_eg_level_1", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op6_eg_level_2", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op6_eg_level_3", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op6_eg_level_4", 0, 99).unit(Unit::Shown).group(EG),
    PatchField::range("op6_break_point", 0, 99).unit(Unit::Shown).group(KEYBOARD_LEVEL_SCALING),
    PatchField::range("op6_left_depth", 0, 99).unit(Unit::Shown).group(KEYBOARD_LEVEL_SCALING),
    PatchField::range("op6_right_depth", 0, 99).unit(Unit::Shown).group(KEYBOARD_LEVEL_SCALING),
    PatchField::choice("op6_left_curve", &CURVES).group(KEYBOARD_LEVEL_SCALING),
    PatchField::choice("op6_right_curve", &CURVES).group(KEYBOARD_LEVEL_SCALING),
    PatchField::range("op6_rate_scaling", 0, 7).unit(Unit::Shown).group(KEYBOARD_RATE_SCALING),
    PatchField::range("op6_amplitude_sensitivity", 0, 3).unit(Unit::Shown).group(MOD_SENSITIVITY),
    PatchField::range("op6_velocity_sensitivity", 0, 7).unit(Unit::Shown).group(OPERATOR),
    PatchField::range("op6_output_level", 0, 99).unit(Unit::Shown).group(OPERATOR).main(),
    PatchField::choice("op6_oscillator_mode", &OSCILLATOR_MODES).group(OSCILLATOR),
    PatchField::range("op6_frequency_coarse", 0, 31).unit(Unit::Shown).group(OSCILLATOR),
    PatchField::range("op6_frequency_fine", 0, 99).unit(Unit::Shown).group(OSCILLATOR),
    PatchField::range("op6_detune", 0, 14).unit(Unit::Shown).group(OSCILLATOR),
    // The voice's own are likewise the instrument's numbers (S7-28): the algorithm
    // it shows as 1 to 32 and the transpose as C1 to C5 (S7-31). The two key
    // syncs are 0 off and 1 on. The LFO wave codes six named waves (S7-31).
    PatchField::range("pitch_eg_rate_1", 0, 99).unit(Unit::Shown).group(PITCH_EG),
    PatchField::range("pitch_eg_rate_2", 0, 99).unit(Unit::Shown).group(PITCH_EG),
    PatchField::range("pitch_eg_rate_3", 0, 99).unit(Unit::Shown).group(PITCH_EG),
    PatchField::range("pitch_eg_rate_4", 0, 99).unit(Unit::Shown).group(PITCH_EG),
    PatchField::range("pitch_eg_level_1", 0, 99).unit(Unit::Shown).group(PITCH_EG),
    PatchField::range("pitch_eg_level_2", 0, 99).unit(Unit::Shown).group(PITCH_EG),
    PatchField::range("pitch_eg_level_3", 0, 99).unit(Unit::Shown).group(PITCH_EG),
    PatchField::range("pitch_eg_level_4", 0, 99).unit(Unit::Shown).group(PITCH_EG),
    PatchField::range("algorithm", 0, 31).unit(Unit::Shown).group(ALGORITHM).main(),
    PatchField::range("feedback", 0, 7).unit(Unit::Shown).group(FEEDBACK),
    PatchField::range("oscillator_sync", 0, 1).unit(Unit::Switch).group(OSCILLATOR),
    PatchField::range("lfo_speed", 0, 99).unit(Unit::Shown).group(LFO),
    PatchField::range("lfo_delay", 0, 99).unit(Unit::Shown).group(LFO),
    PatchField::range("lfo_pitch_depth", 0, 99).unit(Unit::Shown).group(LFO),
    PatchField::range("lfo_amplitude_depth", 0, 99).unit(Unit::Shown).group(LFO),
    PatchField::range("lfo_sync", 0, 1).unit(Unit::Switch).group(LFO),
    PatchField::choice("lfo_wave", &LFO_WAVES).group(LFO),
    PatchField::range("pitch_sensitivity", 0, 7).unit(Unit::Shown).group(MOD_SENSITIVITY),
    // 24 changes nothing, and each step is a semitone, from 24 down to 24
    // up (S7-8).
    PatchField::range("transpose", 0, 48).unit(Unit::Shown).group(KEY_TRANSPOSE).law(Linear::new(
        Unit::Semitones,
        -TRANSPOSE_MIDDLE,
        1,
        1,
    )),
    // A name byte is the character the display shows (S7-32): no unit fits
    // better than the instrument's own coding.
    PatchField::range("name_1", 0, 127).unit(Unit::Shown).group(VOICE_NAME),
    PatchField::range("name_2", 0, 127).unit(Unit::Shown).group(VOICE_NAME),
    PatchField::range("name_3", 0, 127).unit(Unit::Shown).group(VOICE_NAME),
    PatchField::range("name_4", 0, 127).unit(Unit::Shown).group(VOICE_NAME),
    PatchField::range("name_5", 0, 127).unit(Unit::Shown).group(VOICE_NAME),
    PatchField::range("name_6", 0, 127).unit(Unit::Shown).group(VOICE_NAME),
    PatchField::range("name_7", 0, 127).unit(Unit::Shown).group(VOICE_NAME),
    PatchField::range("name_8", 0, 127).unit(Unit::Shown).group(VOICE_NAME),
    PatchField::range("name_9", 0, 127).unit(Unit::Shown).group(VOICE_NAME),
    PatchField::range("name_10", 0, 127).unit(Unit::Shown).group(VOICE_NAME),
    // One bit an operator, bit 5 operator 1 (S7-30), as the display's six
    // digits read from the left.
    PatchField::range("operator_switch", 0, 63).unit(Unit::Bits).group(OPERATOR_ON_OFF),
    // The pitch bend range and step are whole semitones from 0, none or
    // smooth (S7-9); poly/mono and the portamento mode are choices named by
    // what their numbers code (S7-27, S7-33), glissando is 0 off and 1 on, and each controller's
    // assign is the bits PITCH, AMPLITUDE and EG BIAS (S7-34).
    PatchField::choice("mono_poly", &MONO_POLY).group(POLY_MONO),
    PatchField::range("pitch_bend_range", 0, 12).unit(Unit::Semitones).group(PITCH_BEND).law(Linear::new(
        Unit::Semitones,
        0,
        1,
        1,
    )),
    // A step of 0 bends smoothly, with no step (S7-9).
    PatchField::range("pitch_bend_step", 0, 12)
        .unit(Unit::Semitones)
        .group(PITCH_BEND)
        .law(Linear::new(Unit::Semitones, 0, 1, 1).on_from(1)),
    PatchField::choice("portamento_mode", &PORTAMENTO_MODES).group(PORTAMENTO),
    PatchField::range("glissando", 0, 1).unit(Unit::Switch).group(PORTAMENTO),
    PatchField::range("portamento_time", 0, 99).unit(Unit::Shown).group(PORTAMENTO),
    PatchField::range("modulation_wheel_range", 0, 99).unit(Unit::Shown).group(MODULATION_WHEEL),
    PatchField::range("modulation_wheel_assign", 0, 7).unit(Unit::Bits).group(MODULATION_WHEEL),
    PatchField::range("foot_controller_range", 0, 99).unit(Unit::Shown).group(FOOT_CONTROL),
    PatchField::range("foot_controller_assign", 0, 7).unit(Unit::Bits).group(FOOT_CONTROL),
    PatchField::range("breath_controller_range", 0, 99).unit(Unit::Shown).group(BREATH_CONTROL),
    PatchField::range("breath_controller_assign", 0, 7).unit(Unit::Bits).group(BREATH_CONTROL),
    PatchField::range("after_touch_range", 0, 99).unit(Unit::Shown).group(AFTER_TOUCH),
    PatchField::range("after_touch_assign", 0, 7).unit(Unit::Bits).group(AFTER_TOUCH),
];

/// The parameter of the interface that setting `number` is: a voice
/// parameter (S7-28) or a function parameter (S7-33), as a parameter change
/// names it (S7-43). `None` for a number past the table.
#[must_use]
pub fn parameter_of(number: u16) -> Option<Parameter> {
    let index = usize::from(number);
    if index < OPERATOR_FIELDS {
        // Operator 1's fields come first here and last among the voice
        // parameters.
        let operator = index.checked_div(OPERATOR_PARAMETERS)?;
        let field = index.checked_rem(OPERATOR_PARAMETERS)?;
        let first = OPERATORS.checked_sub(1)?.checked_sub(operator)?.checked_mul(OPERATOR_PARAMETERS)?;
        return u16::try_from(first.checked_add(field)?).ok().map(Parameter::Voice);
    }
    if index <= VOICE_PARAMETERS {
        return Some(Parameter::Voice(number));
    }
    let function = index.checked_sub(VOICE_PARAMETERS)?.checked_sub(1)?;
    if function >= FUNCTION_PARAMETERS {
        return None;
    }
    Some(Parameter::Function(FIRST_FUNCTION_PARAMETER.checked_add(u16::try_from(function).ok()?)?))
}

/// The value of setting `number` of a part whose voice is `voice`, whose
/// function parameters are `functions` and whose operator switch, one bit
/// an operator, is `operators_on`. `None` past the table.
#[must_use]
pub fn parameter(voice: &Patch, functions: &Functions, operators_on: u8, number: u16) -> Option<i32> {
    let value = match parameter_of(number)? {
        Parameter::Voice(OPERATOR_SWITCH_PARAMETER) => operators_on,
        Parameter::Voice(parameter) => voice.parameter(parameter)?,
        Parameter::Function(function) => functions.get(function)?,
    };
    Some(i32::from(value))
}

/// Sets setting `number` to `value` in a part's voice `voice` or its
/// function parameters `functions`, as a parameter change of the voice or
/// function parameter the setting is would (S7-43, S7-44): a voice
/// parameter, the operator switch among them, changes the voice, and a
/// function parameter the functions (S7-33). A voice's single-voice dump
/// carries voice parameters 0 to 154 (S7-38); the operator switch and the
/// function parameters are the part's, and no dump carries them.
///
/// # Errors
/// [`SettingError::NoSuchSetting`] past the table;
/// [`SettingError::OutOfRange`] for a value outside the setting's range.
pub fn set_parameter(
    voice: &mut Patch,
    functions: &mut Functions,
    number: u16,
    value: i32,
) -> Result<(), SettingError> {
    let field = PARAMETERS.get(usize::from(number)).ok_or(SettingError::NoSuchSetting)?;
    let value = u8::try_from(field.check(value)?).map_err(|_| SettingError::OutOfRange)?;
    match parameter_of(number).ok_or(SettingError::NoSuchSetting)? {
        Parameter::Voice(parameter) => {
            *voice = voice.with_parameter(parameter, value).map_err(|_| SettingError::OutOfRange)?;
        }
        Parameter::Function(function) => {
            functions.set(function, value).map_err(|_| SettingError::OutOfRange)?;
        }
    }
    Ok(())
}

/// The value setting `number` takes when nothing sets it: its value in the
/// default patch, which is the one place the default is defined; `None`
/// past the table.
#[must_use]
pub fn default_value(number: u16) -> Option<i32> {
    parameter(&Patch::DEFAULT, &Functions::DEFAULT, crate::synth7::patch::ALL_OPERATORS_ON, number)
}

// A parameter change after its `F0` is a setting's one message.
const _: () = assert!(PARAMETER_CHANGE_BYTES - 1 <= MOST_SETTING_EXCLUSIVE_BYTES);

/// The message that sets setting `number` to `value` on part `part`, the
/// MIDI channel 0 to 15: the parameter change of the voice or function
/// parameter the setting is (S7-43), every byte after its `F0`.
///
/// # Errors
/// [`SettingError::NoSuchSetting`] past the table;
/// [`SettingError::OutOfRange`] for a value outside the setting's range;
/// [`SettingError::NoSuchPart`] for a part above 15.
pub fn setting_messages(part: u8, number: u16, value: i32) -> Result<SettingMessages, SettingError> {
    let field = PARAMETERS.get(usize::from(number)).ok_or(SettingError::NoSuchSetting)?;
    let value = u8::try_from(field.check(value)?).map_err(|_| SettingError::OutOfRange)?;
    if part > CHANNEL_MASK {
        return Err(SettingError::NoSuchPart);
    }
    let parameter = parameter_of(number).ok_or(SettingError::NoSuchSetting)?;
    let message =
        parameter_change(ParameterChange { channel: part, parameter, value }).ok_or(SettingError::OutOfRange)?;
    let (_, after_start) = message.split_first().ok_or(SettingError::NoSuchSetting)?;
    SettingMessages::exclusive(after_start).ok_or(SettingError::NoSuchSetting)
}
