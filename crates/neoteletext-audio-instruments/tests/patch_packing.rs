//! A family's patch both ways (`neoteletext-common/docs/script-api.md`
//! section 3.5.4, "Patches both ways"; operations 26 and 27; DEC-7904, gap
//! M4).

#![cfg(feature = "interface")]
#![allow(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "a test reports a failure by panicking, on data it built to a known size"
)]

use neoteletext_audio_instruments::inline::patch_messages;
use neoteletext_audio_instruments::midi::family;
use neoteletext_audio_instruments::packing::{MOST_PATCH_FORM_BYTES, Refused, pack, patch_fields, unpack};

/// Every kind with a patch: its name, codec code and variant.
const KINDS: [(&str, u8, u8); 13] = [
    ("synth6581", family::SYNTH6581, 0),
    ("synth8580", family::SYNTH6581, 1),
    ("synth7", family::SYNTH7, 0),
    ("synth106", family::SYNTH106, 0),
    ("synth60", family::SYNTH106, 1),
    ("synthd", family::SYNTHD, 0),
    ("synth53", family::SYNTH53, 0),
    ("synth52", family::SYNTH53, 1),
    ("synth51", family::SYNTH53, 2),
    ("synth8", family::SYNTH8, 0),
    ("synth80", family::SYNTH80, 0),
    ("synth303", family::SYNTH303, 0),
    ("synth808", family::SYNTH808, 0),
];

/// Packs `pairs` for a kind, giving the bytes.
fn packed(code: u8, variant: u8, pairs: &[(u16, u16)]) -> Result<Vec<u8>, Refused> {
    let mut out = [0; MOST_PATCH_FORM_BYTES];
    let length = pack(code, variant, pairs, &mut out)?;
    Ok(out[..length].to_vec())
}

/// Unpacks `bytes` for a kind, giving the pairs.
fn unpacked(code: u8, variant: u8, bytes: &[u8]) -> Result<Vec<(u16, u16)>, Refused> {
    let mut pairs = Vec::new();
    let count = unpack(code, variant, bytes, &mut |number, value| pairs.push((number, value)))?;
    assert_eq!(count, pairs.len());
    Ok(pairs)
}

// Verifies script-api.md 3.5.4 and operations 26 and 27: for every kind,
// the default patch packs to bytes the family's own patch check takes (as
// `inline::patch_messages` runs it) and unpacks to every field the patch
// carries, in the table's order; each field set alone to its least and its
// greatest reads back as set, the others standing at the default.
#[test]
fn script_api_3_5_4_every_field_of_every_patch_goes_both_ways() {
    for (name, code, variant) in KINDS {
        let fields = patch_fields(code, variant).unwrap();
        let default = packed(code, variant, &[]).unwrap();
        assert!(patch_messages(code, variant, &default, 0, &mut |_| {}).is_ok(), "{name}: the default is a patch");
        let start = unpacked(code, variant, &default).unwrap();
        let numbers: Vec<u16> = start.iter().map(|&(number, _)| number).collect();
        assert_eq!(numbers, (0..u16::try_from(fields.len()).unwrap()).collect::<Vec<_>>(), "{name}");
        for (number, field) in (0_u16..).zip(fields) {
            for value in [field.least, field.greatest] {
                let value = u16::try_from(value).unwrap();
                let bytes = packed(code, variant, &[(number, value)]).unwrap();
                assert!(patch_messages(code, variant, &bytes, 0, &mut |_| {}).is_ok(), "{name} {}", field.name);
                let mut expected = start.clone();
                expected[usize::from(number)].1 = value;
                assert_eq!(unpacked(code, variant, &bytes).unwrap(), expected, "{name} {} = {value}", field.name);
            }
        }
    }
}

// Verifies operations 26 and 27's refusals: a field past the patch's (on
// synth7 the operator switch, which no dump carries, S7-38), a value past
// its field's range, a code with no patch (an effect, effects.md section 4
// item 2) and bytes the family's patch check refuses (MIDI-63).
#[test]
fn script_api_3_5_4_pack_and_unpack_refuse_what_is_no_patch() {
    for (name, code, variant) in KINDS {
        let fields = patch_fields(code, variant).unwrap();
        let past = u16::try_from(fields.len()).unwrap();
        assert_eq!(packed(code, variant, &[(0, 0), (past, 0)]), Err(Refused::Field(1)), "{name}");
        let greatest = u16::try_from(fields[0].greatest).unwrap();
        assert_eq!(packed(code, variant, &[(0, greatest + 1)]), Err(Refused::Field(0)), "{name}");
        assert_eq!(unpacked(code, variant, &[0xF0, 0x7D, 0xF7]), Err(Refused::Patch), "{name}");
    }
    let operator_switch = u16::try_from(patch_fields(family::SYNTH7, 0).unwrap().len()).unwrap();
    assert_eq!(packed(family::SYNTH7, 0, &[(operator_switch, 0)]), Err(Refused::Field(0)));
    for (code, variant) in [(family::SYNTH106, 2), (family::SYNTH303, 1), (22, 0), (11, 0)] {
        assert_eq!(packed(code, variant, &[]), Err(Refused::NoPatch));
        assert_eq!(unpacked(code, variant, &[]), Err(Refused::NoPatch));
    }
}
