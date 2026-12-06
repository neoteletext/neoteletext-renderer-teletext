//! synth808's readable patch fields (`neoteletext-common/docs/page-rules.md`,
//! RULE-28, RULE-29): the table a page's rules name a field by its place
//! in, and the function that reads a field's present value from the
//! family's tracker. A number is never reused or reordered, and new fields
//! are added at the end.
//!
//! The fields are the 22 knobs of a patch in the patch's byte order, each
//! read as its byte, 0 to 127.
//!
//! The tracker keeps how the patch was last set and the knobs moved since,
//! as its restatement needs them: a knob not moved since is read from the
//! patch set, which a program change takes from the sound's banks.

use super::{PATCH_BYTES, Tracker};
use crate::midi::{Banks, DATA_MAX, PatchField};

/// The greatest value of a knob's field.
const KNOB_MOST: i32 = DATA_MAX as i32;

/// The readable fields, in the patch's byte order.
pub const PARAMETERS: [PatchField; PATCH_BYTES] = [
    PatchField::range("bd_level", 0, KNOB_MOST),
    PatchField::range("bd_tone", 0, KNOB_MOST),
    PatchField::range("bd_decay", 0, KNOB_MOST),
    PatchField::range("sd_level", 0, KNOB_MOST),
    PatchField::range("sd_tone", 0, KNOB_MOST),
    PatchField::range("sd_snappy", 0, KNOB_MOST),
    PatchField::range("lt_level", 0, KNOB_MOST),
    PatchField::range("lt_tuning", 0, KNOB_MOST),
    PatchField::range("mt_level", 0, KNOB_MOST),
    PatchField::range("mt_tuning", 0, KNOB_MOST),
    PatchField::range("ht_level", 0, KNOB_MOST),
    PatchField::range("ht_tuning", 0, KNOB_MOST),
    PatchField::range("rs_level", 0, KNOB_MOST),
    PatchField::range("cp_level", 0, KNOB_MOST),
    PatchField::range("cb_level", 0, KNOB_MOST),
    PatchField::range("cy_level", 0, KNOB_MOST),
    PatchField::range("cy_tone", 0, KNOB_MOST),
    PatchField::range("cy_decay", 0, KNOB_MOST),
    PatchField::range("oh_level", 0, KNOB_MOST),
    PatchField::range("oh_decay", 0, KNOB_MOST),
    PatchField::range("ch_level", 0, KNOB_MOST),
    PatchField::range("accent_level", 0, KNOB_MOST),
];

/// The present value of field `number`: the knob's byte as last moved, or
/// as the patch last set has it, a program's read from `banks`. Every
/// channel is the one instrument, so there is no part. `None` for a number
/// past the table.
#[must_use]
pub fn read_parameter(tracker: &Tracker, banks: &Banks<'_>, number: u16) -> Option<i32> {
    let place = usize::from(number);
    let field = PARAMETERS.get(place)?;
    let byte = tracker.patch(banks).to_bytes().get(place).copied()?;
    Some(field.hold(i32::from(byte)))
}
