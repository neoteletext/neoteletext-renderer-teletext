//! The wire vectors' rows for the effects (neoteletext-common's
//! `wire-vectors.tsv`; `docs/audio/effects.md` section 4; rdm DEC-7769
//! item 4, TODO-7019 step 8; `docs/audio/graphicequaliser.md` GEQ-1,
//! DEC-8301 item 2): each a local sound of its codec, 22 to 25, naming no
//! bank, as the encoder writes it.
//!
//! These tests verify REQ-7815.

#![cfg(all(
    feature = "encode",
    feature = "tapeecho",
    feature = "hallreverb",
    feature = "bandvocoder",
    feature = "graphicequaliser"
))]

use neoteletext_audio::Codec;
use neoteletext_audio::encode::Sound;
use neoteletext_audio::record::{Record, parse};

/// The bytes of the `object` row named `name`.
fn object_row(name: &str) -> Vec<u8> {
    let prefix = format!("object\t{name}\t");
    let row = include_str!("../../neoteletext-web/src/wire_vectors.tsv")
        .lines()
        .find_map(|line| line.strip_prefix(prefix.as_str()))
        .and_then(|rest| rest.split('\t').next())
        .unwrap_or_else(|| panic!("the table has the row {name}"));
    (0..row.len()).step_by(2).map(|at| u8::from_str_radix(&row[at..at + 2], 16).expect("hexadecimal")).collect()
}

/// A setup of control changes at tick 0 on MIDI channel 1 (MIDI-23).
fn setup(controls: &[(u8, u8)]) -> Vec<u8> {
    controls.iter().flat_map(|&(controller, value)| [0, 0xB0, controller, value]).collect()
}

// Verifies DEC-7769 item 4 and effects.md section 4 items 1 and 2: each
// effect's row reads as a local sound of its codec, one setup block, no
// bank and no family tag, and is what the encoder writes for that setup.
#[test]
fn each_effects_wire_vector_is_a_local_sound_of_its_codec_with_no_bank() {
    let rows = [
        ("tapeecho_local", Codec::tapeecho, 22, setup(&[(20, 127), (27, 2), (59, 119), (102, 50)])),
        ("hallreverb_local", Codec::hallreverb, 23, setup(&[(20, 127), (21, 127), (102, 80)])),
        ("bandvocoder_local", Codec::bandvocoder, 24, setup(&[(20, 127), (24, 1), (102, 0), (104, 127)])),
        ("graphicequaliser_local", Codec::graphicequaliser, 25, setup(&[(20, 127), (24, 1), (102, 70), (111, 58)])),
    ];
    for (name, codec, code, bytes) in rows {
        assert_eq!(codec.code(), code, "{name}");
        let record = object_row(name);
        let Ok(Record::Object(object)) = parse(&record) else { panic!("{name} is an OBJECT") };
        assert_eq!(
            (object.handle, object.generation, object.codec, object.family, object.banks().to_vec()),
            (5, 1, Some(codec), None, vec![]),
            "{name}"
        );
        assert_eq!((object.blocks, object.local), (1, true), "{name}");
        let written = Sound::local(5, 1, codec, &bytes).unwrap();
        assert_eq!(written.object_record().unwrap(), record, "{name}");
    }
}
