//! The synth6581 family's settings: its registers by name. A setting's
//! number is the register's ASID identifier, 0 to 27 (S6581-11), and its
//! value the register's byte. Identifiers 25 to 27 are a second write to
//! the control registers of identifiers 22 to 24 (S6581-11). A number is
//! never reused or reordered, and new settings are added at the end.

use super::{ADDRESS_OF_ID, REGISTER_IDS};
use crate::midi::PatchField;

/// The settings, by ASID register identifier.
pub const PARAMETERS: [PatchField; REGISTER_IDS] = [
    PatchField::range("voice1_frequency_low", 0, 255),
    PatchField::range("voice1_frequency_high", 0, 255),
    PatchField::range("voice1_pulse_width_low", 0, 255),
    PatchField::range("voice1_pulse_width_high", 0, 255),
    PatchField::range("voice1_attack_decay", 0, 255),
    PatchField::range("voice1_sustain_release", 0, 255),
    PatchField::range("voice2_frequency_low", 0, 255),
    PatchField::range("voice2_frequency_high", 0, 255),
    PatchField::range("voice2_pulse_width_low", 0, 255),
    PatchField::range("voice2_pulse_width_high", 0, 255),
    PatchField::range("voice2_attack_decay", 0, 255),
    PatchField::range("voice2_sustain_release", 0, 255),
    PatchField::range("voice3_frequency_low", 0, 255),
    PatchField::range("voice3_frequency_high", 0, 255),
    PatchField::range("voice3_pulse_width_low", 0, 255),
    PatchField::range("voice3_pulse_width_high", 0, 255),
    PatchField::range("voice3_attack_decay", 0, 255),
    PatchField::range("voice3_sustain_release", 0, 255),
    PatchField::range("filter_cutoff_low", 0, 255),
    PatchField::range("filter_cutoff_high", 0, 255),
    PatchField::range("filter_resonance_routing", 0, 255),
    PatchField::range("filter_mode_volume", 0, 255),
    PatchField::range("voice1_control", 0, 255),
    PatchField::range("voice2_control", 0, 255),
    PatchField::range("voice3_control", 0, 255),
    PatchField::range("voice1_control_second", 0, 255),
    PatchField::range("voice2_control_second", 0, 255),
    PatchField::range("voice3_control_second", 0, 255),
];

/// The register address setting `number` writes; `None` past the table.
#[must_use]
pub fn register_of_parameter(number: u16) -> Option<u8> {
    ADDRESS_OF_ID.get(usize::from(number)).copied()
}
