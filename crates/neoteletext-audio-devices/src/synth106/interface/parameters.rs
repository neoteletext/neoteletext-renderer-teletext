//! synth106's and synth60's settings. Numbers 0 to 15 are the sliders, by
//! their parameter number (S106-13); then the switches, each the ordinal
//! of its position. A switch that turns a thing on or off (the pulse and
//! sawtooth waves, synth60's sub-oscillator and arpeggio, synth106's
//! portamento) is a [`Unit::Switch`] from 0, off, to 1, on; a switch
//! between named positions is a [`Unit::Choice`]. synth60's table is
//! synth106's with the positions synth60 alone has (chorus I+II, the
//! envelope as the pulse width's source) and its sub-oscillator switch
//! (S106-31). A number is never reused or reordered, and new settings are
//! added at the end. After them come the settings no patch holds
//! ([`Live`]): synth106's portamento and synth60's arpeggio.

use super::{
    ARPEGGIO_CLOCKS, ARPEGGIO_MODES, ARPEGGIO_OCTAVES, Arpeggio, ChorusMode, Control, Live, Model, Patch, Portamento,
    PwmSource, Range, Switch, canonical, panel_control,
};
use crate::midi::{DATA_MAX, PatchField, SettingError, SettingMessages, Unit, control_change};
use crate::synth106::patch::SLIDERS;

/// The settings that are sliders: numbers 0 to 15.
const SLIDER_FIELDS: u16 = SLIDERS as u16;
/// The setting after the sliders that is the range switch, and so on.
const RANGE: u16 = SLIDER_FIELDS;
const PULSE: u16 = RANGE + 1;
const SAWTOOTH: u16 = PULSE + 1;
const CHORUS: u16 = SAWTOOTH + 1;
const PWM: u16 = CHORUS + 1;
const POLARITY: u16 = PWM + 1;
const VCA: u16 = POLARITY + 1;
const HPF: u16 = VCA + 1;
const SUB_SWITCH: u16 = HPF + 1;
/// synth60's arpeggio, after its sub-oscillator switch: no patch holds it.
const ARPEGGIO: u16 = SUB_SWITCH + 1;
const ARPEGGIO_MODE: u16 = ARPEGGIO + 1;
const ARPEGGIO_RANGE: u16 = ARPEGGIO_MODE + 1;
const ARPEGGIO_RATE: u16 = ARPEGGIO_RANGE + 1;
const ARPEGGIO_CLOCK: u16 = ARPEGGIO_RATE + 1;
/// synth106's portamento, after its high-pass switch: no patch holds it.
const PORTAMENTO: u16 = HPF + 1;
const PORTAMENTO_TIME: u16 = PORTAMENTO + 1;

// The panel sections are the names printed over the panel's sections on
// both instruments, and the headings of their owner's manuals' chapter II,
// "Functions for Sound Creating", cited by printed page: Juno-106 manual,
// the panel fold-out (pages 3-4) and pages 16 to 21; Juno-60 manual, pages
// 12 to 17 and 22.

/// LFO: Juno-106 manual, page 21; Juno-60 manual, page 17.
const LFO_SECTION: &str = "LFO";
/// DCO, which holds the range buttons on synth106 (Juno-106 manual, page 16) and the
/// sub-oscillator switch on synth60 (Juno-60 manual, page 12).
const DCO_SECTION: &str = "DCO";
/// HPF: Juno-106 manual, page 18; Juno-60 manual, page 14.
const HPF_SECTION: &str = "HPF";
/// VCF, which holds the envelope's polarity switch: Juno-106 manual, page
/// 18; Juno-60 manual, page 14.
const VCF_SECTION: &str = "VCF";
/// VCA, which holds its control signal selector, ENV or GATE: Juno-106 manual, page 20;
/// Juno-60 manual, page 16.
const VCA_SECTION: &str = "VCA";
/// ENV: Juno-106 manual, page 20; Juno-60 manual, page 16.
const ENV_SECTION: &str = "ENV";
/// CHORUS: Juno-106 manual, the panel fold-out; Juno-60 manual, page 22.
const CHORUS_SECTION: &str = "CHORUS";
/// CONTROLLERS, beside the keyboard, where synth60 has its OCTAVE
/// TRANSPOSE switch, which synth60's range is (Juno-60 manual, page 18),
/// and synth106 its PORTAMENTO knob and switch (Juno-106 manual, page 23).
const CONTROLLERS_SECTION: &str = "CONTROLLERS";
/// ARPEGGIO: Juno-60 manual, page 19.
const ARPEGGIO_SECTION: &str = "ARPEGGIO";

/// synth106's settings. The main controls are the filter, the envelope's
/// attack and release, and the chorus that names the instrument's sound.
///
/// Every slider is a [`Unit::Position`]: `law.rs` carries each to its
/// hertz, seconds or level along a curve of its own (S106-13). The
/// high-pass filter is the four-step slider printed 0 to 3 on both panels
/// (Juno-106 manual, page 18; Juno-60 manual, page 14), its number the
/// printed one, so [`Unit::Shown`].
pub const PARAMETERS: [PatchField; PORTAMENTO_TIME as usize + 1] = [
    PatchField::range("lfo_rate", 0, 127).group(LFO_SECTION),
    PatchField::range("lfo_delay", 0, 127).group(LFO_SECTION),
    PatchField::range("dco_lfo", 0, 127).group(DCO_SECTION),
    PatchField::range("dco_pwm", 0, 127).group(DCO_SECTION),
    PatchField::range("noise_level", 0, 127).group(DCO_SECTION),
    PatchField::range("vcf_frequency", 0, 127).group(VCF_SECTION).main(),
    PatchField::range("vcf_resonance", 0, 127).group(VCF_SECTION).main(),
    PatchField::range("vcf_envelope", 0, 127).group(VCF_SECTION).main(),
    PatchField::range("vcf_lfo", 0, 127).group(VCF_SECTION),
    PatchField::range("vcf_keyboard", 0, 127).group(VCF_SECTION),
    PatchField::range("vca_level", 0, 127).group(VCA_SECTION),
    PatchField::range("attack", 0, 127).group(ENV_SECTION).main(),
    PatchField::range("decay", 0, 127).group(ENV_SECTION),
    PatchField::range("sustain", 0, 127).group(ENV_SECTION),
    PatchField::range("release", 0, 127).group(ENV_SECTION).main(),
    PatchField::range("sub_level", 0, 127).group(DCO_SECTION),
    PatchField::choice("range", &["feet_16", "feet_8", "feet_4"]).group(DCO_SECTION),
    PatchField::range("pulse", 0, 1).unit(Unit::Switch).group(DCO_SECTION),
    PatchField::range("sawtooth", 0, 1).unit(Unit::Switch).group(DCO_SECTION),
    PatchField::choice("chorus", &["off", "one", "two"]).group(CHORUS_SECTION).main(),
    PatchField::choice("pwm", &["lfo", "manual"]).group(DCO_SECTION),
    PatchField::choice("envelope_polarity", &["positive", "negative"]).group(VCF_SECTION),
    PatchField::choice("vca", &["envelope", "gate"]).group(VCA_SECTION),
    PatchField::range("hpf", 0, 3).unit(Unit::Shown).group(HPF_SECTION),
    PatchField::range("portamento", 0, 1).unit(Unit::Switch).group(CONTROLLERS_SECTION),
    PatchField::range("portamento_time", 0, 127).group(CONTROLLERS_SECTION),
];

/// synth60's settings, in synth106's units and sections but for the range,
/// which on synth60 is the OCTAVE TRANSPOSE switch among the
/// controllers.
#[allow(non_upper_case_globals, reason = "DEC-8236: a device's name is always lower case")]
pub const synth60_PARAMETERS: [PatchField; ARPEGGIO_CLOCK as usize + 1] = [
    PatchField::range("lfo_rate", 0, 127).group(LFO_SECTION),
    PatchField::range("lfo_delay", 0, 127).group(LFO_SECTION),
    PatchField::range("dco_lfo", 0, 127).group(DCO_SECTION),
    PatchField::range("dco_pwm", 0, 127).group(DCO_SECTION),
    PatchField::range("noise_level", 0, 127).group(DCO_SECTION),
    PatchField::range("vcf_frequency", 0, 127).group(VCF_SECTION).main(),
    PatchField::range("vcf_resonance", 0, 127).group(VCF_SECTION).main(),
    PatchField::range("vcf_envelope", 0, 127).group(VCF_SECTION).main(),
    PatchField::range("vcf_lfo", 0, 127).group(VCF_SECTION),
    PatchField::range("vcf_keyboard", 0, 127).group(VCF_SECTION),
    PatchField::range("vca_level", 0, 127).group(VCA_SECTION),
    PatchField::range("attack", 0, 127).group(ENV_SECTION).main(),
    PatchField::range("decay", 0, 127).group(ENV_SECTION),
    PatchField::range("sustain", 0, 127).group(ENV_SECTION),
    PatchField::range("release", 0, 127).group(ENV_SECTION).main(),
    PatchField::range("sub_level", 0, 127).group(DCO_SECTION),
    PatchField::choice("range", &["feet_16", "feet_8", "feet_4"]).group(CONTROLLERS_SECTION),
    PatchField::range("pulse", 0, 1).unit(Unit::Switch).group(DCO_SECTION),
    PatchField::range("sawtooth", 0, 1).unit(Unit::Switch).group(DCO_SECTION),
    PatchField::choice("chorus", &["off", "one", "two", "both"]).group(CHORUS_SECTION).main(),
    PatchField::choice("pwm", &["lfo", "manual", "envelope"]).group(DCO_SECTION),
    PatchField::choice("envelope_polarity", &["positive", "negative"]).group(VCF_SECTION),
    PatchField::choice("vca", &["envelope", "gate"]).group(VCA_SECTION),
    PatchField::range("hpf", 0, 3).unit(Unit::Shown).group(HPF_SECTION),
    PatchField::range("sub_switch", 0, 1).unit(Unit::Switch).group(DCO_SECTION),
    PatchField::range("arpeggio", 0, 1).unit(Unit::Switch).group(ARPEGGIO_SECTION),
    PatchField::choice("arpeggio_mode", &["up", "up_and_down", "down"]).group(ARPEGGIO_SECTION),
    PatchField::range("arpeggio_range", 1, ARPEGGIO_OCTAVES as i32).unit(Unit::Octaves).group(ARPEGGIO_SECTION),
    PatchField::range("arpeggio_rate", 0, 127).group(ARPEGGIO_SECTION),
    PatchField::choice("arpeggio_clock", &["internal", "eighths", "eighth_triplets", "sixteenths"])
        .group(ARPEGGIO_SECTION),
];
const _: () = assert!(ARPEGGIO_MODES.len() == 3 && ARPEGGIO_CLOCKS.len() == 4);

/// The settings of `model`.
#[must_use]
pub const fn parameters(model: Model) -> &'static [PatchField] {
    match model {
        Model::synth106 => &PARAMETERS,
        Model::synth60 => &synth60_PARAMETERS,
    }
}

/// The value of setting `number` of `model` in `panel`; `None` past the
/// model's table.
#[must_use]
pub fn parameter(model: Model, panel: &Patch, number: u16) -> Option<i32> {
    let field = parameters(model).get(usize::from(number))?;
    if is_live(model, number) {
        return None;
    }
    let value = match number {
        RANGE => match panel.range {
            Range::Sixteen => 0,
            Range::Eight => 1,
            Range::Four => 2,
        },
        PULSE => i32::from(panel.pulse),
        SAWTOOTH => i32::from(panel.sawtooth),
        CHORUS => match panel.chorus {
            ChorusMode::Off => 0,
            ChorusMode::One => 1,
            ChorusMode::Two => 2,
            ChorusMode::Both => 3,
        },
        PWM => match panel.pwm {
            PwmSource::Lfo => 0,
            PwmSource::Manual => 1,
            PwmSource::Envelope => 2,
        },
        POLARITY => i32::from(panel.envelope_inverted),
        VCA => i32::from(panel.vca_gate),
        HPF => i32::from(panel.hpf),
        SUB_SWITCH => i32::from(panel.sub),
        slider => i32::from(panel.parameter(u8::try_from(slider).ok()?)?),
    };
    Some(field.hold(value))
}

/// Whether setting `number` of `model` is one no patch holds.
#[must_use]
pub fn is_live(model: Model, number: u16) -> bool {
    match model {
        Model::synth106 => (PORTAMENTO..=PORTAMENTO_TIME).contains(&number),
        Model::synth60 => (ARPEGGIO..=ARPEGGIO_CLOCK).contains(&number),
    }
}

/// The value of setting `number` of `model` among the settings no patch
/// holds; `None` for a patch's setting and past the table.
#[must_use]
pub fn live_parameter(model: Model, live: &Live, number: u16) -> Option<i32> {
    if !is_live(model, number) {
        return None;
    }
    let (arpeggio, portamento) = (&live.arpeggio, &live.portamento);
    Some(match (model, number) {
        (Model::synth106, PORTAMENTO) => i32::from(portamento.on),
        (Model::synth106, PORTAMENTO_TIME) => i32::from(portamento.time),
        (Model::synth60, ARPEGGIO) => i32::from(arpeggio.on),
        (Model::synth60, ARPEGGIO_MODE) => i32::from(arpeggio.mode),
        (Model::synth60, ARPEGGIO_RANGE) => i32::from(arpeggio.octaves),
        (Model::synth60, ARPEGGIO_RATE) => i32::from(arpeggio.rate),
        (Model::synth60, ARPEGGIO_CLOCK) => i32::from(arpeggio.clock),
        _ => return None,
    })
}

/// Sets setting `number` of `model` among the settings no patch holds.
///
/// # Errors
/// [`SettingError::NoSuchSetting`] for a patch's setting and past the
/// table; [`SettingError::OutOfRange`] for a value outside its range.
pub fn set_live_parameter(model: Model, live: &mut Live, number: u16, value: i32) -> Result<(), SettingError> {
    if !is_live(model, number) {
        return Err(SettingError::NoSuchSetting);
    }
    let field = parameters(model).get(usize::from(number)).ok_or(SettingError::NoSuchSetting)?;
    let value = u8::try_from(field.check(value)?).map_err(|_| SettingError::OutOfRange)?;
    let arpeggio: &mut Arpeggio = &mut live.arpeggio;
    let portamento: &mut Portamento = &mut live.portamento;
    match (model, number) {
        (Model::synth106, PORTAMENTO) => portamento.on = value != 0,
        (Model::synth106, PORTAMENTO_TIME) => portamento.time = value,
        (Model::synth60, ARPEGGIO) => arpeggio.on = value != 0,
        (Model::synth60, ARPEGGIO_MODE) => arpeggio.mode = value,
        (Model::synth60, ARPEGGIO_RANGE) => arpeggio.octaves = value,
        (Model::synth60, ARPEGGIO_RATE) => arpeggio.rate = value,
        (Model::synth60, ARPEGGIO_CLOCK) => arpeggio.clock = value,
        _ => return Err(SettingError::NoSuchSetting),
    }
    Ok(())
}

/// Sets setting `number` of `model` in `panel` to `value`.
///
/// # Errors
/// [`SettingError::NoSuchSetting`] past the model's table and for a
/// setting no patch holds, which is set by its message alone
/// ([`set_live_parameter`]); [`SettingError::OutOfRange`] for a value
/// outside the setting's range, which for a switch is the positions the
/// model has.
pub fn set_parameter(model: Model, panel: &mut Patch, number: u16, value: i32) -> Result<(), SettingError> {
    if is_live(model, number) {
        return Err(SettingError::NoSuchSetting);
    }
    let field = parameters(model).get(usize::from(number)).ok_or(SettingError::NoSuchSetting)?;
    let value = field.check(value)?;
    let on = value != 0;
    match number {
        RANGE => panel.range = position(&[Range::Sixteen, Range::Eight, Range::Four], value)?,
        PULSE => panel.pulse = on,
        SAWTOOTH => panel.sawtooth = on,
        CHORUS => {
            panel.chorus = position(&[ChorusMode::Off, ChorusMode::One, ChorusMode::Two, ChorusMode::Both], value)?;
        }
        PWM => panel.pwm = position(&[PwmSource::Lfo, PwmSource::Manual, PwmSource::Envelope], value)?,
        POLARITY => panel.envelope_inverted = on,
        VCA => panel.vca_gate = on,
        HPF => panel.hpf = u8::try_from(value).map_err(|_| SettingError::OutOfRange)?,
        SUB_SWITCH => panel.sub = on,
        slider => {
            let number = u8::try_from(slider).map_err(|_| SettingError::NoSuchSetting)?;
            let value = u8::try_from(value).map_err(|_| SettingError::OutOfRange)?;
            panel.set_parameter(number, value).map_err(|_| SettingError::OutOfRange)?;
        }
    }
    Ok(())
}

/// The position of a switch whose ordinal is `value`.
fn position<T: Copy>(positions: &[T], value: i32) -> Result<T, SettingError> {
    usize::try_from(value).ok().and_then(|index| positions.get(index)).copied().ok_or(SettingError::OutOfRange)
}

/// The value setting `number` takes when nothing sets it: its value in the
/// default patch, or for a setting no patch holds in [`Live::DEFAULT`],
/// which are the one places the defaults are defined; `None` past the
/// table.
#[must_use]
pub fn default_value(model: Model, number: u16) -> Option<i32> {
    parameter(model, &Patch::default_for(model), number).or_else(|| live_parameter(model, &Live::DEFAULT, number))
}

/// The switches, in the order of their settings after the sliders: the
/// setting `SLIDERS + k` is switch `k`.
const SWITCHES: [Switch; (SUB_SWITCH + 1 - RANGE) as usize] = [
    Switch::Range,
    Switch::Pulse,
    Switch::Sawtooth,
    Switch::Chorus,
    Switch::PwmSource,
    Switch::Polarity,
    Switch::Vca,
    Switch::Hpf,
    Switch::Sub,
];

/// The message that sets setting `number` of `model` to `value` on part
/// `part`, the MIDI channel 0 to 15: the control change of the panel's
/// controller that moves the control (S106-25), a slider's value
/// unchanged (S106-23) and a switch's the canonical value of its position,
/// the lowest of its band (S106-24).
///
/// # Errors
/// [`SettingError::NoSuchSetting`] past the model's table;
/// [`SettingError::OutOfRange`] for a value outside the setting's range;
/// [`SettingError::NoSuchPart`] for a part above 15.
pub fn setting_messages(model: Model, part: u8, number: u16, value: i32) -> Result<SettingMessages, SettingError> {
    let field = parameters(model).get(usize::from(number)).ok_or(SettingError::NoSuchSetting)?;
    let byte = u8::try_from(field.check(value)?).map_err(|_| SettingError::OutOfRange)?;
    if is_live(model, number) {
        let (control, byte) = live_message(model, number, byte).ok_or(SettingError::NoSuchSetting)?;
        return SettingMessages::channel(&[control_change(part, control, byte)?]).ok_or(SettingError::NoSuchSetting);
    }
    let (control, byte) = match number.checked_sub(RANGE) {
        None => {
            let slider = u8::try_from(number).map_err(|_| SettingError::NoSuchSetting)?;
            let moves = |control: Control| matches!(control, Control::Slider(moved) if moved as u8 == slider);
            (moves_of(moves)?, byte)
        }
        Some(at) => {
            let switch = *SWITCHES.get(usize::from(at)).ok_or(SettingError::NoSuchSetting)?;
            (switch.controller(), canonical(byte, switch.positions()))
        }
    };
    SettingMessages::channel(&[control_change(part, control, byte)?]).ok_or(SettingError::NoSuchSetting)
}

/// The controller and its value that set the setting no patch holds
/// `number` of `model` to `value`: synth106's portamento on the panel's
/// 5 and 65, synth60's arpeggio on 102 to 106 (DEC-7904 item 11), a
/// switch's value the lowest of its position's band (S106-24) and a
/// slider's unchanged (S106-23).
fn live_message(model: Model, number: u16, value: u8) -> Option<(u8, u8)> {
    use super::{arpeggio, panel};
    let two = super::TWO;
    let count = |positions: usize| u8::try_from(positions).ok();
    Some(match (model, number) {
        (Model::synth106, PORTAMENTO) => (panel::PORTAMENTO_SWITCH, canonical(value, two)),
        (Model::synth106, PORTAMENTO_TIME) => (panel::PORTAMENTO_TIME, value),
        (Model::synth60, ARPEGGIO) => (arpeggio::ON, canonical(value, two)),
        (Model::synth60, ARPEGGIO_MODE) => (arpeggio::MODE, canonical(value, count(ARPEGGIO_MODES.len())?)),
        (Model::synth60, ARPEGGIO_RANGE) => (arpeggio::RANGE, canonical(value.checked_sub(1)?, ARPEGGIO_OCTAVES)),
        (Model::synth60, ARPEGGIO_RATE) => (arpeggio::RATE, value),
        (Model::synth60, ARPEGGIO_CLOCK) => (arpeggio::CLOCK, canonical(value, count(ARPEGGIO_CLOCKS.len())?)),
        _ => return None,
    })
}

/// The panel's controller whose control `moves` picks (S106-25).
fn moves_of(moves: impl Fn(Control) -> bool) -> Result<u8, SettingError> {
    (0..=DATA_MAX).find(|&number| panel_control(number).is_some_and(&moves)).ok_or(SettingError::NoSuchSetting)
}
