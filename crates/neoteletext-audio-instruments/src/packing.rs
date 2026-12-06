//! A family's patch both ways, between its bytes and its settings
//! (`neoteletext-common/docs/script-api.md` section 3.5.4, "Patches both
//! ways"; operations 26, `PATCH_PACK`, and 27, `PATCH_UNPACK`; DEC-7904,
//! gap M4): what `nt.sound.patch.pack` and `nt.sound.patch.unpack` give.
//!
//! A patch's settings are the fields of its family's table that its patch
//! form (`midi-architecture.md` MIDI-54) carries, by their numbers there:
//! the leading fields before any live setting (synth106 and synth60, synth8;
//! [`crate::watch::fields`]); of synth7's table the voice parameters a
//! single-voice dump carries (`synth7.md` S7-38), not the operator switch or
//! the function parameters, which are the part's; and of the synth6581
//! family's the 25 registers of a full register update (S6581-50), not the
//! second writes of the control registers, which no patch has a place for
//! (S6581-11). Packing starts from the
//! family's default patch (MIDI-61), sets each field given through the
//! family's own `set_parameter`, and packs with the family's own packer;
//! unpacking runs the family's own patch check first (MIDI-63) and reads
//! every field through its own `parameter`. One reading of each patch form
//! serves both (DEC-6462). It holds no synthesis, so it builds under the
//! feature `interface`, and it allocates nothing.

use crate::midi::{PatchField, family};
use crate::synth7::interface as synth7;
use crate::synth8::interface as synth8;
use crate::synth53::interface as synth53;
use crate::synth80::interface as synth80;
use crate::synth106::interface as synth106;
use crate::synth303::interface as synth303;
use crate::synth808::interface as synth808;
use crate::synth6581::interface as synth6581;
use crate::synthd::interface as synthd;

/// The larger of two sizes, for [`MOST_PATCH_FORM_BYTES`].
const fn larger(first: usize, second: usize) -> usize {
    if first > second { first } else { second }
}

/// The most bytes of any family's patch form: the largest of the forms
/// [`pack`] writes, synth7's 163-byte single-voice dump (S7-38).
pub const MOST_PATCH_FORM_BYTES: usize = larger(
    larger(
        larger(synth6581::PATCH_BYTES, crate::synth7::sysex::VOICE_DUMP_BYTES),
        larger(synth106::MOST_PATCH_BYTES, synth53::EDIT_BUFFER_DUMP_BYTES),
    ),
    larger(
        larger(synthd::PATCH_BYTES, synth8::PATCH_BYTES),
        larger(synth80::PATCH_BYTES, larger(synth303::PATCH_BYTES, synth808::PATCH_BYTES)),
    ),
);

/// The second variant of a family that has two: synth60, synth8580.
const SECOND_VARIANT: u8 = 1;

/// Why a patch was not packed or unpacked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refused {
    /// The code is no synthesizer family's, or the variant one the family
    /// lacks: an effect has no patch (effects.md section 4 item 2).
    NoPatch,
    /// The family's own patch check refused the bytes (MIDI-63).
    Patch,
    /// The pair at this index names no field the patch carries, or gives
    /// it a value outside the field's range.
    Field(usize),
}

/// The fields of the patch of the family of codec code `code` and variant
/// `variant`, by their numbers in its table; `None` for a code or variant
/// with no patch.
#[must_use]
pub fn patch_fields(code: u8, variant: u8) -> Option<&'static [PatchField]> {
    match (code, variant) {
        (family::SYNTH7, 0) => synth7::PARAMETERS.get(..crate::synth7::patch::VOICE_PARAMETERS),
        (family::SYNTH6581, 0 | SECOND_VARIANT) => synth6581::PARAMETERS.get(..synth6581::FULL_UPDATE_IDS),
        (family::SYNTH106, 0 | SECOND_VARIANT)
        | (family::SYNTHD | family::SYNTH8 | family::SYNTH80 | family::SYNTH303 | family::SYNTH808, 0) => {
            crate::watch::fields(code, variant)
        }
        (family::SYNTH53, variant) if synth53::Variant::from_tag(variant).is_some() => {
            crate::watch::fields(code, variant)
        }
        _ => None,
    }
}

/// Sets every pair of `pairs`, a field number of [`patch_fields`] and its
/// value, on a copy of `patch` through `set`.
fn apply<P>(
    mut patch: P,
    pairs: &[(u16, u16)],
    carried: usize,
    set: impl Fn(&mut P, u16, i32) -> bool,
) -> Result<P, Refused> {
    for (index, &(number, value)) in pairs.iter().enumerate() {
        if usize::from(number) >= carried || !set(&mut patch, number, i32::from(value)) {
            return Err(Refused::Field(index));
        }
    }
    Ok(patch)
}

/// Copies `bytes` to the front of `out`, answering how many.
fn written(bytes: &[u8], out: &mut [u8; MOST_PATCH_FORM_BYTES]) -> usize {
    for (to, from) in out.iter_mut().zip(bytes) {
        *to = *from;
    }
    bytes.len().min(MOST_PATCH_FORM_BYTES)
}

/// Packs the patch of the family of codec code `code` and variant
/// `variant` whose fields `pairs` give, each a field number of
/// [`patch_fields`] and its value in the field's own scale, those left out
/// standing at the family's default patch (MIDI-61), into `out`, and
/// answers how many bytes: the family's patch form as its family document
/// gives it (MIDI-54), from the `0xF0` for a system exclusive form, the
/// values alone for a list of control values, as
/// [`crate::inline::patch_messages`] and the server take it. A system
/// exclusive form that addresses a part is written for MIDI channel 1 and
/// program 1; `patch_messages` writes it again for the part it is sent to.
///
/// # Errors
/// [`Refused::NoPatch`] for a code or variant with no patch;
/// [`Refused::Field`] for the first pair whose field the patch does not
/// carry or whose value is outside its range. Nothing is written then.
pub fn pack(
    code: u8,
    variant: u8,
    pairs: &[(u16, u16)],
    out: &mut [u8; MOST_PATCH_FORM_BYTES],
) -> Result<usize, Refused> {
    let carried = patch_fields(code, variant).ok_or(Refused::NoPatch)?.len();
    match (code, variant) {
        (family::SYNTH6581, _) => {
            let patch = apply(synth6581::Patch::default(), pairs, carried, |patch, number, value| {
                synth6581::set_parameter(patch, number, value).is_ok()
            })?;
            Ok(written(&synth6581::pack_patch(&patch), out))
        }
        (family::SYNTH7, _) => {
            let patch = apply(synth7::Patch::DEFAULT, pairs, carried, |patch, number, value| {
                // The functions are the part's, and no dump carries them:
                // `carried` holds the pairs to the voice's fields.
                let mut functions = crate::synth7::Functions::DEFAULT;
                synth7::set_parameter(patch, &mut functions, number, value).is_ok()
            })?;
            Ok(written(&synth7::pack_patch(&patch, 0), out))
        }
        (family::SYNTH106, _) => {
            let model = if variant == 0 { synth106::Model::Synth106 } else { synth106::Model::Synth60 };
            let patch = apply(synth106::Patch::default_for(model), pairs, carried, |patch, number, value| {
                synth106::set_parameter(model, patch, number, value).is_ok()
            })?;
            let mut packed = [0; synth106::MOST_PATCH_BYTES];
            let length = synth106::pack_patch(model, &patch, 0, 0, &mut packed);
            Ok(written(packed.get(..length).unwrap_or(&[]), out))
        }
        (family::SYNTH53, _) => {
            let start = synth53::Variant::from_tag(variant).ok_or(Refused::NoPatch)?;
            let program = apply(synth53::Program::default_for(start), pairs, carried, |program, number, value| {
                synth53::set_parameter(program, number, value).is_ok()
            })?;
            Ok(written(&synth53::edit_buffer_dump(&program), out))
        }
        (family::SYNTHD, _) => {
            let values = apply(synthd::DEFAULT_PATCH, pairs, carried, |values, number, value| {
                synthd::set_parameter(values, number, value).is_ok()
            })?;
            Ok(written(&values, out))
        }
        (family::SYNTH8, _) => {
            let patch = apply(synth8::Patch::DEFAULT, pairs, carried, |patch, number, value| {
                synth8::set_parameter(patch, number, value).is_ok()
            })?;
            Ok(written(&synth8::pack_patch(&patch), out))
        }
        (family::SYNTH80, _) => {
            let patch = apply(synth80::Patch::DEFAULT, pairs, carried, |patch, number, value| {
                synth80::set_parameter(patch, number, value).is_ok()
            })?;
            Ok(written(&synth80::pack_patch(&patch), out))
        }
        (family::SYNTH303, _) => {
            let patch = apply(synth303::Patch::default(), pairs, carried, |patch, number, value| {
                synth303::set_parameter(patch, number, value).is_ok()
            })?;
            Ok(written(&synth303::pack_patch(&patch), out))
        }
        (family::SYNTH808, _) => {
            let patch = apply(synth808::Patch::default(), pairs, carried, |patch, number, value| {
                synth808::set_parameter(patch, number, value).is_ok()
            })?;
            Ok(written(&synth808::pack_patch(&patch), out))
        }
        _ => Err(Refused::NoPatch),
    }
}

/// Reads the patch `bytes` of the family of codec code `code` and variant
/// `variant`, its patch form as [`pack`] writes it, after the family's own
/// patch check (MIDI-63), giving every field of [`patch_fields`] to `out`
/// as its number and value, in the table's order, and answers how many.
///
/// # Errors
/// [`Refused::NoPatch`] for a code or variant with no patch;
/// [`Refused::Patch`] for bytes the family's patch check refuses. Nothing
/// is given to `out` then.
pub fn unpack(code: u8, variant: u8, bytes: &[u8], out: &mut dyn FnMut(u16, u16)) -> Result<usize, Refused> {
    let carried = patch_fields(code, variant).ok_or(Refused::NoPatch)?.len();
    let mut give = |read: &dyn Fn(u16) -> Option<i32>| give(carried, out, read);
    match (code, variant) {
        (family::SYNTH6581, _) => {
            let patch = synth6581::check_patch(bytes).map_err(|_| Refused::Patch)?;
            Ok(give(&|number| synth6581::parameter(&patch, number)))
        }
        (family::SYNTH7, _) => {
            let patch = synth7::check_patch(bytes).map_err(|_| Refused::Patch)?;
            // The functions and the operator switch are read as they stand
            // at their defaults, but `carried` stops before them.
            let functions = crate::synth7::Functions::DEFAULT;
            let all_on = crate::synth7::patch::ALL_OPERATORS_ON;
            Ok(give(&|number| synth7::parameter(&patch, &functions, all_on, number)))
        }
        (family::SYNTH106, _) => {
            let model = if variant == 0 { synth106::Model::Synth106 } else { synth106::Model::Synth60 };
            let patch = synth106::check_patch(model, bytes).map_err(|_| Refused::Patch)?;
            Ok(give(&|number| synth106::parameter(model, &patch, number)))
        }
        (family::SYNTH53, _) => {
            let program = synth53::check_patch(bytes).map_err(|_| Refused::Patch)?;
            Ok(give(&|number| synth53::parameter(&program, number)))
        }
        (family::SYNTHD, _) => {
            let values = synthd::check_values(bytes).map_err(|_| Refused::Patch)?;
            Ok(give(&|number| synthd::parameter(&values, number)))
        }
        (family::SYNTH8, _) => {
            let patch = synth8::check_patch(bytes).map_err(|_| Refused::Patch)?;
            Ok(give(&|number| synth8::parameter(&patch, number)))
        }
        (family::SYNTH80, _) => {
            let patch = synth80::check_patch(bytes).map_err(|_| Refused::Patch)?;
            Ok(give(&|number| synth80::parameter(&patch, number)))
        }
        (family::SYNTH303, _) => {
            let patch = synth303::check_patch(bytes).map_err(|_| Refused::Patch)?;
            Ok(give(&|number| synth303::parameter(&patch, number)))
        }
        (family::SYNTH808, _) => {
            let patch = synth808::check_patch(bytes).map_err(|_| Refused::Patch)?;
            Ok(give(&|number| synth808::parameter(&patch, number)))
        }
        _ => Err(Refused::NoPatch),
    }
}

/// Gives fields 0 to `carried` − 1, each read by `read`, to `out`,
/// answering how many. A field's value is within its range, 0 to 16,383,
/// so it fits its pair's 16 bits.
fn give(carried: usize, out: &mut dyn FnMut(u16, u16), read: &dyn Fn(u16) -> Option<i32>) -> usize {
    let mut count = 0_usize;
    for number in (0..u16::try_from(carried).unwrap_or(u16::MAX)).take(carried) {
        if let Some(value) = read(number).and_then(|value| u16::try_from(value).ok()) {
            out(number, value);
            count = count.saturating_add(1);
        }
    }
    count
}
