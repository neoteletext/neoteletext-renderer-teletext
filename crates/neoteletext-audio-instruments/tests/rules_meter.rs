//! The envelope position and the voice count a page's rules read
//! (`neoteletext-common/docs/page-rules.md`, RULE-31; rdm REQ-6527), and a
//! local sound's instrument (RULE-60, RULE-62): for every family, the
//! stages a note passes through and the level at rest.

// Without every family there is nothing here to test.
#![cfg(all(
    feature = "synth6581",
    feature = "synth7",
    feature = "synth106",
    feature = "synthd",
    feature = "synth53",
    feature = "synth8",
    feature = "synth80",
    feature = "synth303",
    feature = "synth808"
))]
#![allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    reason = "a test reports a failure by panicking, on data it built to a known size"
)]

#[path = "rules_support.rs"]
mod support;

use neoteletext_audio_instruments::local::Local;

use neoteletext_audio_instruments::midi::{Banks, Instrument, Outcome, family};

use neoteletext_audio_instruments::synth8;

use support::note_kinds;

// Verifies RULE-60 and RULE-62 (REQ-6527): a local sound's instrument is
// made for every family that plays notes and for none other; its setup is
// applied before any sample; a note given before a block of 128 samples
// sounds within that block; and only the messages a rule may send are
// taken.
#[test]
fn a_local_sounds_instrument_is_made_set_up_and_played() {
    /// The samples of a block of a pulled voice (RULE-62,
    /// `neoteletext_audio_mix::LOCAL_BLOCK_SAMPLES`).
    const BLOCK: usize = 128;
    let banks = Banks::none();
    for kind in note_kinds() {
        let mut local = Local::new(kind.code, kind.variant, 0, 0).unwrap();
        local.start_with(&banks, &[]);
        let mut block = [0_i16; BLOCK];
        local.render(&mut block);
        assert!(block.iter().all(|&sample| sample == 0), "{}: silent before any note", kind.name);
        assert_eq!(local.channel_message(0x90, 60, 100, &banks), Outcome::Applied, "{}", kind.name);
        // The attack of the family's default patch is heard in the block
        // the message came before, or in the few after it: no buffer is
        // held ahead.
        let mut heard = None;
        for index in 0..8 {
            local.render(&mut block);
            if block.iter().any(|&sample| sample != 0) {
                heard = Some(index);
                break;
            }
        }
        assert_eq!(heard, Some(0), "{}: the note sounds in the first block after it", kind.name);
        assert_eq!(local.meter(0).voices, 1);
        // What a rule's midi action may not carry is passed over (RULE-21;
        // the pressures it carries since DEC-7904 item 8 are tested in
        // `real_time_and_pressure.rs`).
        for (status, data1, data2) in [(0xF0, 1, 2), (0xF8, 0, 0), (0x90, 128, 1), (0x90, 1, 128), (0x10, 1, 1)] {
            assert_eq!(
                local.channel_message(status, data1, data2, &banks),
                Outcome::PassedOver,
                "{}: {status:#X}",
                kind.name
            );
        }
        assert_eq!(local.channel_message(0x80, 60, 0, &banks), Outcome::Applied);
        // A program change's second byte is not given to the instrument.
        assert_ne!(local.channel_message(0xC0, 0, 99, &banks), Outcome::PatchRefused);
        // Rendering in other lengths gives the same samples.
        let mut whole = Local::new(kind.code, kind.variant, 0, 0).unwrap();
        let mut cut = whole.clone();
        for instrument in [&mut whole, &mut cut] {
            instrument.start_with(&banks, &[]);
            instrument.channel_message(0x90, 64, 90, &banks);
        }
        let (mut one, mut pieces) = ([0_i16; 4 * BLOCK], [0_i16; 4 * BLOCK]);
        whole.render(&mut one);
        for piece in pieces.chunks_mut(BLOCK) {
            cut.render(piece);
        }
        assert_eq!(one, pieces, "{}", kind.name);
    }
    // A code that is no family's, a variant or a key mode there is none
    // of, and a synth6581-family chip or clock there is none of, has no
    // local sound (RULE-60 as DEC-7830 gap N1 revises it: the synth6581
    // family's local sound is tested in local_script_messages.rs).
    for (code, variant, option) in [
        (family::synth6581, 2, 0),
        (family::synth6581, 0, 2),
        (19, 0, 0),
        (0, 0, 0),
        (family::synth7, 1, 0),
        (family::synth106, 2, 0),
        (family::synth53, 3, 0),
        (family::synth8, 0, 3),
        (family::synth80, 1, 0),
        (family::synth303, 1, 0),
        (family::synth808, 1, 0),
        (22, 0, 0),
    ] {
        assert!(Local::new(code, variant, option, 0).is_none(), "{code} {variant} {option}");
    }
    // A setup's program change reads the sound's bank, as a block's does:
    // a faulty patch is counted.
    let image = [0xFF_u8; 2 * synth8::PATCH_BYTES];
    let images = [&image[..]];
    let faulty = Banks::new(&images);
    let mut local = Local::new(family::synth8, 0, 0, 0).unwrap();
    let played = local.start_with(&faulty, &[0, 0xC0, 1]);
    assert_eq!((played.events, played.patches_refused), (1, 2), "program 0 at the start, and program 1");
}
