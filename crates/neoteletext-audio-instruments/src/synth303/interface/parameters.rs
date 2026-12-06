//! synth303's readable patch fields (`neoteletext-common/docs/page-rules.md`,
//! RULE-28, RULE-29, appendix A.9): the table a page's rules name a field by
//! its place in, and the function that reads a field's present value from
//! the family's tracker. A number is never reused or reordered, and new
//! fields are added at the end.
//!
//! The fields are the 8 controls of a patch in the patch's byte order
//! (S303-19): each knob read as its byte, 0 to 127, and the WAVEFORM
//! switch as the ordinal of its position.
//!
//! The tracker keeps how the patch was last set and the controls moved
//! since, as its restatement needs them: a control not moved since is read
//! from the patch set, which a program change takes from the sound's banks.

use super::{PATCH_BYTES, Tracker};
use crate::midi::{Banks, PatchField};

/// The readable fields (appendix A.9).
pub const PARAMETERS: [PatchField; PATCH_BYTES] = [
    PatchField::range("tuning", 0, 127),
    PatchField::range("cutoff", 0, 127),
    PatchField::range("resonance", 0, 127),
    PatchField::range("env_mod", 0, 127),
    PatchField::range("decay", 0, 127),
    PatchField::range("accent_level", 0, 127),
    PatchField::choice("waveform", &["sawtooth", "square"]),
    PatchField::range("volume", 0, 127),
];

/// The present value of field `number`: the control's byte as last moved,
/// or as the patch last set has it, a program's read from `banks`. Every
/// channel is the one instrument (S303-2), so there is no part. `None`
/// for a number past the table.
#[must_use]
pub fn read_parameter(tracker: &Tracker, banks: &Banks<'_>, number: u16) -> Option<i32> {
    let place = usize::from(number);
    let field = PARAMETERS.get(place)?;
    let byte = tracker.patch(banks).to_bytes().get(place).copied()?;
    Some(field.hold(i32::from(byte)))
}
