//! synth8's settings: the 42 controls of a patch, in the patch's byte
//! order (S8-23), each its controller's value; then the settings no patch
//! holds ([`Live`]), each its controller's value too. A number is never
//! reused or reordered, and new settings are added at the end.

use super::{
    ARPEGGIO_CLOCKS, ARPEGGIO_MODES, ARPEGGIO_OCTAVES, BANK_INDEX, KEY_MODES, LIVE_CONTROLLERS, LIVE_SETTINGS, Live,
    MOST_PATCHES, PATCH_BYTES, Param, Patch, canonical,
};
use crate::midi::{Bands, Banks, Linear, PatchField, SettingError, SettingMessages, Unit, band_of, control_change};
use crate::synth8::patch::{
    AssignMode, FOUR, LFO_WAVES, LfoWave, PwmSource, SIX, SWITCH_ON, SWITCH_ON_VALUE, THREE, VCO1_RANGES, VCO1_WAVES,
    VCO2_RANGE_POSITIONS, VCO2_WAVES, Vco1Range, Vco1Wave, Vco2Wave, VcoModulator, position,
};

/// The low-frequency oscillator's section, by its label on the panel
/// (owner's manual, printed page 17).
const LFO: &str = "LFO";
/// The section that modulates the oscillators' pitch and pulse width
/// (owner's manual, printed page 17).
const VCO_MODULATOR: &str = "VCO MODULATOR";
/// The first oscillator's section (owner's manual, printed page 15).
const VCO_1: &str = "VCO-1";
/// The second oscillator's section, its SYNC switch in it (owner's manual,
/// printed page 15).
const VCO_2: &str = "VCO-2";
/// The SOURCE MIX knob, a control of its own between the oscillators and
/// the filters (owner's manual, printed page 18, "Source Mixer").
const SOURCE_MIX: &str = "SOURCE MIX";
/// The high-pass filter's section (owner's manual, printed page 18).
const HPF: &str = "HPF";
/// The low-pass filter's section (owner's manual, printed page 18).
const VCF: &str = "VCF";
/// The amplifier's section (owner's manual, printed page 20).
const VCA: &str = "VCA";
/// The first envelope's section (owner's manual, printed page 21).
const ENV_1: &str = "ENV-1";
/// The second envelope's section (owner's manual, printed page 21).
const ENV_2: &str = "ENV-2";
/// The four assign mode buttons (owner's manual, printed page 12).
const ASSIGN_MODE: &str = "ASSIGN MODE";
/// The bend switches and sliders of the performance controls, under the
/// label printed beneath them (owner's manual, printed page 14).
const BEND: &str = "BEND";
/// The three KEY MODE buttons (owner's manual, printed page 11).
const KEY_MODE: &str = "KEY MODE";
/// The arpeggio's section (owner's manual, printed page 12).
const ARPEGGIO: &str = "ARPEGGIO";

// The selectors read in bands (S8-21 item 4) are choices of the
// instrument's own positions, named as the owner's manual names them: a
// position is sent as its canonical value, and a value read as the
// position its band selects, a band the instrument lacks folded to the
// nearest it has.

/// The lowest value of each band of a selector of three, four and six
/// positions, `ceil(p × 128 ÷ n)` (S8-21 item 4).
const THREE_FIRSTS: [u8; 3] = [canonical(0, THREE), canonical(1, THREE), canonical(2, THREE)];
const FOUR_FIRSTS: [u8; 4] = [canonical(0, FOUR), canonical(1, FOUR), canonical(2, FOUR), canonical(3, FOUR)];
const SIX_FIRSTS: [u8; 6] =
    [canonical(0, SIX), canonical(1, SIX), canonical(2, SIX), canonical(3, SIX), canonical(4, SIX), canonical(5, SIX)];
/// VCO-2 RANGE's 37 bands, position p p semitones above 16′, each sent as
/// `ceil(p × 128 ÷ 37)` (S8-30).
const VCO2_RANGE_FIRSTS: [u8; VCO2_RANGE_POSITIONS as usize] = {
    let mut firsts = [0; VCO2_RANGE_POSITIONS as usize];
    let mut place: u8 = 0;
    while place < VCO2_RANGE_POSITIONS {
        #[allow(clippy::indexing_slicing, reason = "worked out by the compiler: a fault here stops the build")]
        let first = &mut firsts[place as usize];
        *first = canonical(place, VCO2_RANGE_POSITIONS);
        place = place.wrapping_add(1);
    }
    firsts
};
/// A switch's two sides: values 0 to 63 the first the reference manual
/// lists, 64 to 127 the second (S8-21 item 5).
const SWITCH_FIRSTS: [u8; 2] = [0, SWITCH_ON];
/// A switch's canonical values, 0 and 127 (S8-21 item 5).
const SWITCH_SENT: [u8; 2] = [0, SWITCH_ON_VALUE];
// The bands agree with the family's own reading, `floor(v × n ÷ 128)`,
// and a switch's with `Patch::on`, on from 64.
const _: () = {
    let mut value: u8 = 0;
    while value <= crate::midi::DATA_MAX {
        assert!(band_of(&THREE_FIRSTS, value) == position(value, THREE) as usize);
        assert!(band_of(&FOUR_FIRSTS, value) == position(value, FOUR) as usize);
        assert!(band_of(&SIX_FIRSTS, value) == position(value, SIX) as usize);
        assert!(band_of(&VCO2_RANGE_FIRSTS, value) == position(value, VCO2_RANGE_POSITIONS) as usize);
        assert!((band_of(&SWITCH_FIRSTS, value) == 1) == (value >= SWITCH_ON));
        value = value.wrapping_add(1);
        if value == 0 {
            break;
        }
    }
};

/// The low-frequency oscillator's waveforms: "a Sine Wave, inverted
/// Sawtooth wave, Square wave and a Random output from the Sample & Hold
/// circuit" (owner's manual, printed page 17; S8-16 byte 2).
const LFO_WAVEFORMS: [&str; 4] = ["sine", "inverted_sawtooth", "square", "random"];
/// The band of the reference manual's six each LFO waveform is, folded as
/// the family reads it (S8-21 item 4: TRI to sine, CHAOS to random).
const LFO_WAVE_SELECTS: [u8; 6] = [
    LFO_WAVES[0] as u8,
    LFO_WAVES[1] as u8,
    LFO_WAVES[2] as u8,
    LFO_WAVES[3] as u8,
    LFO_WAVES[4] as u8,
    LFO_WAVES[5] as u8,
];
/// Each LFO waveform's canonical value (S8-21 item 4: 0, 43, 64, 86).
const LFO_WAVE_SENT: [u8; 4] =
    [LfoWave::Sine.value(), LfoWave::Sawtooth.value(), LfoWave::Square.value(), LfoWave::Random.value()];
/// VCO-1's waveforms: triangle, sawtooth, pulse and square (owner's manual,
/// printed pages 15 and 16; S8-16 byte 10).
const VCO1_WAVEFORMS: [&str; 4] = ["triangle", "sawtooth", "pulse", "square"];
/// See [`LFO_WAVE_SELECTS`]: SINE folded to triangle, NOISE to square.
const VCO1_WAVE_SELECTS: [u8; 6] = [
    VCO1_WAVES[0] as u8,
    VCO1_WAVES[1] as u8,
    VCO1_WAVES[2] as u8,
    VCO1_WAVES[3] as u8,
    VCO1_WAVES[4] as u8,
    VCO1_WAVES[5] as u8,
];
/// See [`LFO_WAVE_SENT`]: 22, 43, 64, 86.
const VCO1_WAVE_SENT: [u8; 4] =
    [Vco1Wave::Triangle.value(), Vco1Wave::Sawtooth.value(), Vco1Wave::Pulse.value(), Vco1Wave::Square.value()];
/// VCO-2's waveforms: sine, sawtooth, pulse and noise (owner's manual,
/// printed page 16; S8-16 byte 15).
const VCO2_WAVEFORMS: [&str; 4] = ["sine", "sawtooth", "pulse", "noise"];
/// See [`LFO_WAVE_SELECTS`]: TRI folded to sine, SQR to pulse.
const VCO2_WAVE_SELECTS: [u8; 6] = [
    VCO2_WAVES[0] as u8,
    VCO2_WAVES[1] as u8,
    VCO2_WAVES[2] as u8,
    VCO2_WAVES[3] as u8,
    VCO2_WAVES[4] as u8,
    VCO2_WAVES[5] as u8,
];
/// See [`LFO_WAVE_SENT`]: 0, 43, 64, 107.
const VCO2_WAVE_SENT: [u8; 4] =
    [Vco2Wave::Sine.value(), Vco2Wave::Sawtooth.value(), Vco2Wave::Pulse.value(), Vco2Wave::Noise.value()];
/// VCO-1 RANGE's footages: 16′, 8′, 4′, 2′ (owner's manual, printed page
/// 15; S8-16 byte 9).
const VCO1_RANGE_NAMES: [&str; 4] = ["feet_16", "feet_8", "feet_4", "feet_2"];
/// See [`LFO_WAVE_SELECTS`]: 32′ folded to 16′, 1′ to 2′.
const VCO1_RANGE_SELECTS: [u8; 6] = [
    VCO1_RANGES[0] as u8,
    VCO1_RANGES[1] as u8,
    VCO1_RANGES[2] as u8,
    VCO1_RANGES[3] as u8,
    VCO1_RANGES[4] as u8,
    VCO1_RANGES[5] as u8,
];
/// See [`LFO_WAVE_SENT`]: 22, 43, 64, 86.
const VCO1_RANGE_SENT: [u8; 4] =
    [Vco1Range::Sixteen.value(), Vco1Range::Eight.value(), Vco1Range::Four.value(), Vco1Range::Two.value()];
/// The VCO MODULATOR switch, which oscillators it reaches: "VCO-1, BOTH,
/// VCO-2" (owner's manual, printed page 17; S8-16 byte 5), named as the
/// table's settings name the oscillators.
const VCO_MODULATOR_NAMES: [&str; 3] = ["vco1", "both", "vco2"];
/// The PULSE WIDTH MOD selector, what moves the width: "LFO, M (MANUAL),
/// ENV-1" (owner's manual, printed page 17; S8-16 byte 7).
const PWM_SOURCES: [&str; 3] = ["lfo", "manual", "env1"];
/// The VCF SLOPE switch, in the reference manual's order: −12 dB and −24 dB
/// an octave (owner's manual, printed page 19; S8-16 byte 21).
const VCF_SLOPES: [&str; 2] = ["12_db", "24_db"];
/// The VCF's ENV-1 / ENV-2 switch, which envelope moves the cutoff
/// (owner's manual, printed page 19; S8-16 byte 23).
const VCF_ENVELOPES: [&str; 2] = ["env1", "env2"];
/// ENV-1 POLARITY: normal or inverted (owner's manual, printed page 21;
/// S8-16 byte 32).
const POLARITIES: [&str; 2] = ["normal", "inverted"];
/// The VCA LFO MOD switch's positions, printed 0 to 3 (owner's manual,
/// printed page 20; S8-16 byte 27), named by their numbers.
const VCA_LFO_MODS: [&str; 4] = ["0", "1", "2", "3"];
/// VCO-2 RANGE in semitones above 16′, 0 to 36 (S8-30): a number of the
/// instrument's own scale, not a list of 37 names.
const VCO2_RANGE: Linear = Linear::new(Unit::Semitones, 0, 1, 1);
const _: () = assert!(
    Vco1Range::Two as usize + 1 == VCO1_RANGE_NAMES.len()
        && VcoModulator::Vco2 as usize + 1 == VCO_MODULATOR_NAMES.len()
        && PwmSource::Envelope as usize + 1 == PWM_SOURCES.len()
        && FOUR as usize == VCA_LFO_MODS.len()
);

/// The ASSIGN MODE buttons, in the order of the table's parameter 40:
/// Poly-1, Solo, Unison, Poly-2 (owner's manual, printed page 12; S8-19,
/// S8-21 item 4).
const ASSIGN_MODES: [&str; 4] = ["poly_1", "solo", "unison", "poly_2"];
/// The KEY MODE buttons, in the order of S8-18's codes: whole, dual, split
/// (owner's manual, printed page 11).
const KEY_MODE_NAMES: [&str; 3] = ["whole", "dual", "split"];
/// The arpeggio's MODE buttons: "UP, DOWN, U&D, RANDOM" (owner's manual,
/// printed page 12; S8-32 item 2).
const ARPEGGIO_MODE_NAMES: [&str; 4] = ["up", "down", "up_and_down", "random"];
/// The arpeggio's RANGE buttons, named by their octaves, 1 to 4 (owner's
/// manual, printed page 12; S8-32 item 3).
const ARPEGGIO_RANGES: [&str; 4] = ["1", "2", "3", "4"];
/// What steps the arpeggio: its own clock, or MIDI's timing clock at an
/// eighth note, an eighth-note triplet or a sixteenth note a step (S8-32
/// item 5), named as synth60's arpeggio clock names them.
const ARPEGGIO_CLOCK_NAMES: [&str; 4] = ["internal", "eighths", "eighth_triplets", "sixteenths"];
const _: () = assert!(
    AssignMode::Poly2 as usize + 1 == ASSIGN_MODES.len()
        && KEY_MODES as usize == KEY_MODE_NAMES.len()
        && ARPEGGIO_MODES.len() == ARPEGGIO_MODE_NAMES.len()
        && ARPEGGIO_OCTAVES as usize == ARPEGGIO_RANGES.len()
        && ARPEGGIO_CLOCKS.len() == ARPEGGIO_CLOCK_NAMES.len()
        && THREE as usize == KEY_MODE_NAMES.len()
        && FOUR as usize == ASSIGN_MODES.len()
);

/// The bands `field` is read in, if it is a selector read in bands that
/// the table gives as a choice.
fn bands_of(field: &PatchField) -> Option<Bands> {
    match field.name {
        "lfo_waveform" => Some(Bands::folded(&SIX_FIRSTS, &LFO_WAVE_SELECTS, &LFO_WAVE_SENT)),
        "vco1_waveform" => Some(Bands::folded(&SIX_FIRSTS, &VCO1_WAVE_SELECTS, &VCO1_WAVE_SENT)),
        "vco2_waveform" => Some(Bands::folded(&SIX_FIRSTS, &VCO2_WAVE_SELECTS, &VCO2_WAVE_SENT)),
        "vco1_range" => Some(Bands::folded(&SIX_FIRSTS, &VCO1_RANGE_SELECTS, &VCO1_RANGE_SENT)),
        "vco2_range" => Some(Bands::each(&VCO2_RANGE_FIRSTS)),
        "key_mode" | "vco_modulator" | "pulse_width_mod_source" => Some(Bands::each(&THREE_FIRSTS)),
        "assign_mode" | "arpeggio_mode" | "arpeggio_range" | "arpeggio_clock" | "vca_lfo_mod" => {
            Some(Bands::each(&FOUR_FIRSTS))
        }
        "vcf_slope" | "vcf_envelope_select" | "env1_polarity" => Some(Bands::sent_as(&SWITCH_FIRSTS, &SWITCH_SENT)),
        _ => None,
    }
}

/// The value of setting `number` whose controller's value is `byte`, in
/// the setting's own scale: a selector read in bands is the position its
/// band selects, any other the byte held to the setting's range. `None`
/// past the table.
#[must_use]
pub fn byte_value(number: u16, byte: u8) -> Option<i32> {
    let field = PARAMETERS.get(usize::from(number))?;
    Some(bands_of(field).map_or(field.hold(i32::from(byte)), |bands| i32::from(bands.position(byte))))
}

/// The controller's value setting `field` is given for `value`: the value
/// checked against the field's range, and a selector read in bands its
/// position's canonical value.
fn value_byte(field: &PatchField, value: i32) -> Result<u8, SettingError> {
    let value = field.check(value)?;
    match bands_of(field) {
        Some(bands) => usize::try_from(value).ok().and_then(|place| bands.value(place)).ok_or(SettingError::OutOfRange),
        None => u8::try_from(value).map_err(|_| SettingError::OutOfRange),
    }
}

/// The settings. The main controls are the low-pass filter, the
/// cross-modulation and the assign mode.
///
/// Every setting is a controller's value 0 to 127 that S8-21 turns into
/// its control's place: a slider's or knob's travel (items 1 to 3), a
/// selector's band (item 4), or a switch's side (item 5). Every selector
/// is a choice of its named positions, each sent as its canonical value and
/// read as the position its band selects, a band the instrument lacks
/// folded to the nearest it has; VCO-2 RANGE is its semitones above 16′, 0
/// to 36, each sent as its band's lowest value (S8-30). The switches that
/// turn a thing on are `Unit::Switch`, off below 64 and on from it (S8-21
/// item 5, `patch.rs` `SWITCH_ON`), VCO-2's NORMAL / LOW FREQ switch among
/// them as its setting's name reads it; VCF SLOPE, the VCF envelope switch
/// and ENV-1 POLARITY choose between two named sides, so they are choices,
/// sent at 0 and 127. The sliders and knobs are `Unit::Position`.
pub const PARAMETERS: [PatchField; PATCH_BYTES + LIVE_SETTINGS] = [
    PatchField::range("lfo_rate", 0, 127).group(LFO),
    PatchField::range("lfo_delay_time", 0, 127).group(LFO),
    PatchField::choice("lfo_waveform", &LFO_WAVEFORMS).group(LFO),
    PatchField::range("vco_lfo_mod", 0, 127).group(VCO_MODULATOR),
    PatchField::range("vco_env_mod", 0, 127).group(VCO_MODULATOR),
    PatchField::choice("vco_modulator", &VCO_MODULATOR_NAMES).group(VCO_MODULATOR),
    PatchField::range("pulse_width_mod", 0, 127).group(VCO_MODULATOR),
    PatchField::choice("pulse_width_mod_source", &PWM_SOURCES).group(VCO_MODULATOR),
    PatchField::range("cross_mod", 0, 127).group(VCO_1).main(),
    PatchField::choice("vco1_range", &VCO1_RANGE_NAMES).group(VCO_1),
    PatchField::choice("vco1_waveform", &VCO1_WAVEFORMS).group(VCO_1),
    PatchField::range("vco2_sync", 0, 127).unit(Unit::Switch).group(VCO_2),
    PatchField::range("vco2_low_freq", 0, 127).unit(Unit::Switch).group(VCO_2),
    PatchField::range("vco2_range", 0, (VCO2_RANGE_POSITIONS as i32).saturating_sub(1))
        .unit(Unit::Semitones)
        .law(VCO2_RANGE)
        .group(VCO_2),
    PatchField::range("vco2_fine_tune", 0, 127).group(VCO_2),
    PatchField::choice("vco2_waveform", &VCO2_WAVEFORMS).group(VCO_2),
    PatchField::range("vco1_level", 0, 127).group(SOURCE_MIX),
    PatchField::range("vco2_level", 0, 127).group(SOURCE_MIX),
    PatchField::range("hpf_cutoff", 0, 127).group(HPF),
    PatchField::range("vcf_cutoff", 0, 127).group(VCF).main(),
    PatchField::range("vcf_resonance", 0, 127).group(VCF).main(),
    PatchField::choice("vcf_slope", &VCF_SLOPES).group(VCF),
    PatchField::range("vcf_env_mod", 0, 127).group(VCF).main(),
    PatchField::choice("vcf_envelope_select", &VCF_ENVELOPES).group(VCF),
    PatchField::range("vcf_lfo_mod", 0, 127).group(VCF),
    PatchField::range("vcf_key_follow", 0, 127).group(VCF),
    PatchField::range("vca_level", 0, 127).group(VCA),
    PatchField::choice("vca_lfo_mod", &VCA_LFO_MODS).group(VCA),
    PatchField::range("env1_attack", 0, 127).group(ENV_1),
    PatchField::range("env1_decay", 0, 127).group(ENV_1),
    PatchField::range("env1_sustain", 0, 127).group(ENV_1),
    PatchField::range("env1_release", 0, 127).group(ENV_1),
    PatchField::choice("env1_polarity", &POLARITIES).group(ENV_1),
    PatchField::range("env2_attack", 0, 127).group(ENV_2),
    PatchField::range("env2_decay", 0, 127).group(ENV_2),
    PatchField::range("env2_sustain", 0, 127).group(ENV_2),
    PatchField::range("env2_release", 0, 127).group(ENV_2),
    PatchField::choice("assign_mode", &ASSIGN_MODES).group(ASSIGN_MODE).main(),
    PatchField::range("env1_key_follow", 0, 127).unit(Unit::Switch).group(ENV_1),
    PatchField::range("env2_key_follow", 0, 127).unit(Unit::Switch).group(ENV_2),
    PatchField::range("vco1_bend", 0, 127).unit(Unit::Switch).group(BEND),
    PatchField::range("vco2_bend", 0, 127).unit(Unit::Switch).group(BEND),
    // The settings no patch holds, in the order of `LIVE_CONTROLLERS`.
    PatchField::choice("key_mode", &KEY_MODE_NAMES).group(KEY_MODE),
    PatchField::range("split_point", 0, 127).unit(Unit::Key).group(KEY_MODE),
    PatchField::range("arpeggio", 0, 127).unit(Unit::Switch).group(ARPEGGIO),
    PatchField::choice("arpeggio_mode", &ARPEGGIO_MODE_NAMES).group(ARPEGGIO),
    PatchField::choice("arpeggio_range", &ARPEGGIO_RANGES).group(ARPEGGIO),
    PatchField::range("arpeggio_rate", 0, 127).group(ARPEGGIO),
    PatchField::choice("arpeggio_clock", &ARPEGGIO_CLOCK_NAMES).group(ARPEGGIO),
];

/// The control that field `number` is; `None` for a number past the table.
#[must_use]
pub fn param_of(number: u16) -> Option<Param> {
    Param::ALL.get(usize::from(number)).copied()
}

/// The patch a program change to `program` sets (S8-12, S8-29): that
/// patch of bank index 0, or the default where the bank holds none there
/// or holds a faulty one (MIDI-59, MIDI-63).
#[must_use]
pub fn program_patch(banks: &Banks<'_>, program: u8) -> Patch {
    if usize::from(program) >= MOST_PATCHES {
        return Patch::DEFAULT;
    }
    banks
        .fixed_patch(BANK_INDEX, usize::from(program), PATCH_BYTES)
        .and_then(|bytes| Patch::from_slice(bytes).ok())
        .unwrap_or(Patch::DEFAULT)
}

/// The controller of setting `number` if it is one no patch holds;
/// `None` for a patch's setting or past the table.
#[must_use]
pub fn live_controller(number: u16) -> Option<u8> {
    LIVE_CONTROLLERS.get(usize::from(number).checked_sub(PATCH_BYTES)?).copied()
}

/// The value of setting `number` in `patch`; `None` past the table and for
/// a setting no patch holds ([`live_parameter`]).
#[must_use]
pub fn parameter(patch: &Patch, number: u16) -> Option<i32> {
    byte_value(number, patch.get(param_of(number)?))
}

/// Sets setting `number` of `patch` to `value`.
///
/// # Errors
/// [`SettingError::NoSuchSetting`] past the table and for a setting no
/// patch holds, which is set by its message alone ([`set_live_parameter`]);
/// [`SettingError::OutOfRange`] for a value outside the setting's range.
pub fn set_parameter(patch: &mut Patch, number: u16, value: i32) -> Result<(), SettingError> {
    let field = PARAMETERS.get(usize::from(number)).ok_or(SettingError::NoSuchSetting)?;
    let param = param_of(number).ok_or(SettingError::NoSuchSetting)?;
    patch.set(param, value_byte(field, value)?);
    Ok(())
}

/// The value of setting `number` among the settings no patch holds;
/// `None` for a patch's setting and past the table.
#[must_use]
pub fn live_parameter(live: &Live, number: u16) -> Option<i32> {
    byte_value(number, live.get(live_controller(number)?)?)
}

/// Sets setting `number` among the settings no patch holds to `value`, as
/// its controller would.
///
/// # Errors
/// [`SettingError::NoSuchSetting`] for a patch's setting and past the
/// table; [`SettingError::OutOfRange`] for a value outside the setting's
/// range.
pub fn set_live_parameter(live: &mut Live, number: u16, value: i32) -> Result<(), SettingError> {
    let controller = live_controller(number).ok_or(SettingError::NoSuchSetting)?;
    let field = PARAMETERS.get(usize::from(number)).ok_or(SettingError::NoSuchSetting)?;
    let value = value_byte(field, value)?;
    if live.set(controller, value) { Ok(()) } else { Err(SettingError::NoSuchSetting) }
}

/// The value setting `number` takes when nothing sets it: its value in the
/// default patch, or for a setting no patch holds in [`Live::DEFAULT`],
/// which are the one places the defaults are defined; `None` past the
/// table.
#[must_use]
pub fn default_value(number: u16) -> Option<i32> {
    parameter(&Patch::DEFAULT, number).or_else(|| live_parameter(&Live::DEFAULT, number))
}

/// The parts whose panel controls a control change moves: part 0, MIDI
/// channel 1, the upper half, and part 1, channel 2, the lower; on
/// channels 3 to 16 a panel control is counted as ignored (S8-2 items 3
/// and 4).
pub const PARTS: u8 = 2;

/// The message that sets setting `number` to `value` on part `part`, the
/// half's MIDI channel, 0 the upper and 1 the lower (S8-2): the control
/// change of the control's controller, its value the control's (S8-16), a
/// choice's the canonical value of its position (S8-21 item 4);
/// for a setting no patch holds, its controller's (DEC-7904 item 11).
///
/// # Errors
/// [`SettingError::NoSuchSetting`] past the table;
/// [`SettingError::OutOfRange`] for a value outside the setting's range;
/// [`SettingError::NoSuchPart`] for a part above 1, which no half is.
pub fn setting_messages(part: u8, number: u16, value: i32) -> Result<SettingMessages, SettingError> {
    if part >= PARTS {
        return Err(SettingError::NoSuchPart);
    }
    let field = PARAMETERS.get(usize::from(number)).ok_or(SettingError::NoSuchSetting)?;
    let byte = value_byte(field, value)?;
    // A setting no patch holds is its controller's value, taken on any
    // channel (S8-2 item 2); the part's channel carries it.
    let controller = match live_controller(number) {
        Some(controller) => controller,
        None => param_of(number).ok_or(SettingError::NoSuchSetting)?.controller(),
    };
    SettingMessages::channel(&[control_change(part, controller, byte)?]).ok_or(SettingError::NoSuchSetting)
}
