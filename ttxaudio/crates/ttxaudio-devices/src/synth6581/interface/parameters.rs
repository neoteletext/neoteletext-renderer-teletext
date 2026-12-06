//! The synth6581 family's settings: its registers by name. A setting's
//! number is the register's ASID identifier, 0 to 27 (S6581-11), and its
//! value the register's byte. Identifiers 25 to 27 are a second write to
//! the control registers of identifiers 22 to 24 (S6581-11). A number is
//! never reused or reordered, and new settings are added at the end.

use super::{ADDRESS_OF_ID, REGISTER_IDS};
use crate::midi::{PatchField, Unit};

// The sections are the data sheet's, as its register description heads
// them: "VOICE 1", "VOICE 2", "VOICE 3" and "FILTER" (MOS 6581 data
// sheet, appendix O of the Commodore 64 Programmer's Reference Guide,
// 1982, page 462 on). Table 1, the register map (page 461), groups the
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

/// The settings, by ASID register identifier.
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
    PatchField::range("filter_cutoff_high", 0, 255).unit(Unit::Register).group(FILTER),
    PatchField::range("filter_resonance_routing", 0, 255).unit(Unit::Register).group(FILTER),
    PatchField::range("filter_mode_volume", 0, 255).unit(Unit::Register).group(FILTER),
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

/// The value setting `number` takes when nothing sets it: its register's
/// value in the default patch, which is the one place the default is
/// defined; `None` past the table.
#[must_use]
pub fn default_value(number: u16) -> Option<i32> {
    // A second write to a control register (identifiers 25 to 27) is no
    // part of a patch: its default is the register's, as the patch's first
    // write gives it.
    let address = register_of_parameter(number)?;
    let first = ADDRESS_OF_ID.iter().position(|&each| each == address)?;
    Some(i32::from(*super::Patch::default().values.get(first)?))
}
