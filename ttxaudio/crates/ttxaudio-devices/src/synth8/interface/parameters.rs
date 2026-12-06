//! synth8's settings: the 42 controls of a patch, in the patch's byte
//! order (S8-23), each its controller's value; then the settings no patch
//! holds ([`Live`]), each its controller's value too. A number is never
//! reused or reordered, and new settings are added at the end.

use super::{BANK_INDEX, LIVE_CONTROLLERS, LIVE_SETTINGS, Live, MOST_PATCHES, PATCH_BYTES, Param, Patch};
use crate::midi::{Banks, PatchField, SettingError, SettingMessages, Unit, control_change};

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

/// The settings. The main controls are the low-pass filter, the
/// cross-modulation and the assign mode.
///
/// Every setting is a controller's value 0 to 127 that S8-21 turns into
/// its control's place: a slider's or knob's travel (items 1 to 3), a
/// selector's band (item 4), or a switch's side (item 5). Sliders, knobs
/// and selectors are therefore `Unit::Position`; VCO-2 RANGE's bands are
/// semitones above 16 feet (S8-30) but not one value a semitone. The
/// switches that turn a thing on are `Unit::Switch`, off below 64 and on
/// from it (S8-21 item 5, `patch.rs` `SWITCH_ON`), VCO-2's NORMAL / LOW
/// FREQ switch among them as its setting's name reads it; VCF SLOPE, the
/// VCF envelope switch and ENV-1 POLARITY choose between two named sides,
/// so they stay `Unit::Position`.
pub const PARAMETERS: [PatchField; PATCH_BYTES + LIVE_SETTINGS] = [
    PatchField::range("lfo_rate", 0, 127).group(LFO),
    PatchField::range("lfo_delay_time", 0, 127).group(LFO),
    PatchField::range("lfo_waveform", 0, 127).group(LFO),
    PatchField::range("vco_lfo_mod", 0, 127).group(VCO_MODULATOR),
    PatchField::range("vco_env_mod", 0, 127).group(VCO_MODULATOR),
    PatchField::range("vco_modulator", 0, 127).group(VCO_MODULATOR),
    PatchField::range("pulse_width_mod", 0, 127).group(VCO_MODULATOR),
    PatchField::range("pulse_width_mod_source", 0, 127).group(VCO_MODULATOR),
    PatchField::range("cross_mod", 0, 127).group(VCO_1).main(),
    PatchField::range("vco1_range", 0, 127).group(VCO_1),
    PatchField::range("vco1_waveform", 0, 127).group(VCO_1),
    PatchField::range("vco2_sync", 0, 127).unit(Unit::Switch).group(VCO_2),
    PatchField::range("vco2_low_freq", 0, 127).unit(Unit::Switch).group(VCO_2),
    PatchField::range("vco2_range", 0, 127).group(VCO_2),
    PatchField::range("vco2_fine_tune", 0, 127).group(VCO_2),
    PatchField::range("vco2_waveform", 0, 127).group(VCO_2),
    PatchField::range("vco1_level", 0, 127).group(SOURCE_MIX),
    PatchField::range("vco2_level", 0, 127).group(SOURCE_MIX),
    PatchField::range("hpf_cutoff", 0, 127).group(HPF),
    PatchField::range("vcf_cutoff", 0, 127).group(VCF).main(),
    PatchField::range("vcf_resonance", 0, 127).group(VCF).main(),
    PatchField::range("vcf_slope", 0, 127).group(VCF),
    PatchField::range("vcf_env_mod", 0, 127).group(VCF).main(),
    PatchField::range("vcf_envelope_select", 0, 127).group(VCF),
    PatchField::range("vcf_lfo_mod", 0, 127).group(VCF),
    PatchField::range("vcf_key_follow", 0, 127).group(VCF),
    PatchField::range("vca_level", 0, 127).group(VCA),
    PatchField::range("vca_lfo_mod", 0, 127).group(VCA),
    PatchField::range("env1_attack", 0, 127).group(ENV_1),
    PatchField::range("env1_decay", 0, 127).group(ENV_1),
    PatchField::range("env1_sustain", 0, 127).group(ENV_1),
    PatchField::range("env1_release", 0, 127).group(ENV_1),
    PatchField::range("env1_polarity", 0, 127).group(ENV_1),
    PatchField::range("env2_attack", 0, 127).group(ENV_2),
    PatchField::range("env2_decay", 0, 127).group(ENV_2),
    PatchField::range("env2_sustain", 0, 127).group(ENV_2),
    PatchField::range("env2_release", 0, 127).group(ENV_2),
    PatchField::range("assign_mode", 0, 127).group(ASSIGN_MODE).main(),
    PatchField::range("env1_key_follow", 0, 127).unit(Unit::Switch).group(ENV_1),
    PatchField::range("env2_key_follow", 0, 127).unit(Unit::Switch).group(ENV_2),
    PatchField::range("vco1_bend", 0, 127).unit(Unit::Switch).group(BEND),
    PatchField::range("vco2_bend", 0, 127).unit(Unit::Switch).group(BEND),
    // The settings no patch holds, in the order of `LIVE_CONTROLLERS`.
    PatchField::range("key_mode", 0, 127).group(KEY_MODE),
    PatchField::range("split_point", 0, 127).unit(Unit::Key).group(KEY_MODE),
    PatchField::range("arpeggio", 0, 127).unit(Unit::Switch).group(ARPEGGIO),
    PatchField::range("arpeggio_mode", 0, 127).group(ARPEGGIO),
    PatchField::range("arpeggio_range", 0, 127).group(ARPEGGIO),
    PatchField::range("arpeggio_rate", 0, 127).group(ARPEGGIO),
    PatchField::range("arpeggio_clock", 0, 127).group(ARPEGGIO),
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
    let field = PARAMETERS.get(usize::from(number))?;
    Some(field.hold(i32::from(patch.get(param_of(number)?))))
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
    let value = u8::try_from(field.check(value)?).map_err(|_| SettingError::OutOfRange)?;
    patch.set(param, value);
    Ok(())
}

/// The value of setting `number` among the settings no patch holds;
/// `None` for a patch's setting and past the table.
#[must_use]
pub fn live_parameter(live: &Live, number: u16) -> Option<i32> {
    live.get(live_controller(number)?).map(i32::from)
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
    let value = u8::try_from(field.check(value)?).map_err(|_| SettingError::OutOfRange)?;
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
/// change of the control's controller, its value the control's (S8-16);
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
    let byte = u8::try_from(field.check(value)?).map_err(|_| SettingError::OutOfRange)?;
    // A setting no patch holds is its controller's value, taken on any
    // channel (S8-2 item 2); the part's channel carries it.
    let controller = match live_controller(number) {
        Some(controller) => controller,
        None => param_of(number).ok_or(SettingError::NoSuchSetting)?.controller(),
    };
    SettingMessages::channel(&[control_change(part, controller, byte)?]).ok_or(SettingError::NoSuchSetting)
}
