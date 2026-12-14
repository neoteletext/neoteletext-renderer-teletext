//! A family's patch both ways (`neoteletext-common/docs/script-api.md`
//! section 3.5.4; operations 26 and 27): the first byte chooses a codec
//! code among every synthesizer family's, an effect's and one past them,
//! the second a variant, and the third how the rest is read: as patch bytes
//! to unpack, or as pairs of a field number and a value, two bytes each, to
//! pack. Whatever the bytes hold, nothing panics; every patch unpacked
//! gives fields within their ranges, packs again from them, and unpacks
//! from that to the same fields; and every patch packed is one the
//! family's own check takes and unpacks to the fields it was given.
#![no_main]

use libfuzzer_sys::fuzz_target;
use neoteletext_audio_instruments::midi::family;
use neoteletext_audio_instruments::packing::{MOST_PATCH_FORM_BYTES, pack, patch_fields, unpack};

/// The codes tried: every synthesizer family's, an effect's, which has no
/// patch, and one that is no codec's.
const CODES: [u8; 11] = [
    family::synth6581,
    family::synth7,
    family::synth106,
    family::synthd,
    family::synth53,
    family::synth8,
    family::synth80,
    family::synth303,
    family::synth808,
    family::tapeecho,
    0xFF,
];
/// The variants tried: one more than any family has.
const VARIANTS: u8 = 4;
/// The bytes of a pair to pack: a field number and a value, one byte each.
const PAIR_BYTES: usize = 2;

/// Unpacks `bytes`, giving the pairs.
fn unpacked(code: u8, variant: u8, bytes: &[u8]) -> Option<Vec<(u16, u16)>> {
    let mut pairs = Vec::new();
    unpack(code, variant, bytes, &mut |number, value| pairs.push((number, value))).ok()?;
    Some(pairs)
}

/// Packs `pairs`, giving the bytes.
fn packed(code: u8, variant: u8, pairs: &[(u16, u16)]) -> Option<Vec<u8>> {
    let mut out = [0; MOST_PATCH_FORM_BYTES];
    let length = pack(code, variant, pairs, &mut out).ok()?;
    out.get(..length).map(<[u8]>::to_vec)
}

fuzz_target!(|data: &[u8]| {
    let [code, variant, how, rest @ ..] = data else { return };
    let code = CODES[usize::from(*code) % CODES.len()];
    let variant = variant % VARIANTS;
    let Some(fields) = patch_fields(code, variant) else {
        assert!(unpacked(code, variant, rest).is_none() && packed(code, variant, &[]).is_none());
        return;
    };
    if how & 1 == 0 {
        let Some(pairs) = unpacked(code, variant, rest) else { return };
        assert_eq!(pairs.len(), fields.len());
        for (&(number, value), field) in pairs.iter().zip(fields) {
            assert!((field.least..=field.greatest).contains(&i32::from(value)), "field {number}");
        }
        let again = packed(code, variant, &pairs).expect("an unpacked patch packs again");
        assert_eq!(unpacked(code, variant, &again).as_ref(), Some(&pairs));
    } else {
        let pairs: Vec<(u16, u16)> = rest
            .as_chunks::<PAIR_BYTES>()
            .0
            .iter()
            .map(|&[number, value]| (u16::from(number), u16::from(value)))
            .collect();
        let Some(bytes) = packed(code, variant, &pairs) else { return };
        let read = unpacked(code, variant, &bytes).expect("a packed patch passes its own check");
        for &(number, value) in &pairs {
            // The last pair for a field wins.
            let last = pairs.iter().rev().find(|&&(each, _)| each == number).map(|&(_, value)| value);
            assert_eq!(read.get(usize::from(number)).map(|&(_, read)| read), last, "field {number} set to {value}");
        }
    }
});
