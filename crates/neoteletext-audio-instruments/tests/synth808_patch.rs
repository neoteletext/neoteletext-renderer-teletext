//! synth808's patch, its controllers and its bank (DEC-7774 item 6, the
//! synth808 writer's brief; TODO-7019 stage 4): the 22 knobs as 22 bytes
//! on controllers 20 to 31, 85 to 90 and 102 to 105, controller 7 as
//! MASTER VOLUME, and a bank of 1 to 128 patches reached by program change
//! (MIDI-53, MIDI-56 form 2, MIDI-61, MIDI-63).

// Without the feature there is no instrument to play the patch.
#![cfg(feature = "synth808")]
#![allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    reason = "a test reports a failure by panicking, on data it built to a known size"
)]

use neoteletext_audio_instruments::midi::{Banks, ChannelMessage, Instrument, Message, Outcome, status};

use neoteletext_audio_instruments::synth808::Synth808;

use neoteletext_audio_instruments::synth808::interface::{MOST_BANK_IMAGE_BYTES, PATCH_BYTES, Patch, build_bank};

use neoteletext_audio_instruments::synth808::midi::Midi;

use neoteletext_audio_instruments::synth808::patch::{MOST_PATCHES, byte};

/// A patch of 22 bytes, as the brief sets it.
const _: () = assert!(PATCH_BYTES == 22 && MOST_PATCHES == 128 && MOST_BANK_IMAGE_BYTES == 128 * 22);

/// A patch whose every byte differs from its place's in the default.
fn distinct() -> Patch {
    let bytes: Vec<u8> = (0..PATCH_BYTES).map(|place| (place as u8 * 5 + 3) % 128).collect();
    Patch::from_bytes(&bytes).unwrap()
}

/// A bank image of `patches`.
fn image(patches: &[Patch]) -> Vec<u8> {
    let mut out = [0; MOST_BANK_IMAGE_BYTES];
    let length = build_bank(patches, &mut out).unwrap();
    out[..length].to_vec()
}

fn program(number: u8) -> Message<'static> {
    Message::Channel(ChannelMessage::new(status::PROGRAM_CHANGE, 0, number, 0))
}

fn started(banks: &Banks<'_>) -> (Midi, Outcome) {
    let mut midi = Midi::new(Synth808::new());
    let outcome = midi.start(banks);
    (midi, outcome)
}

// Verifies MIDI-61 and MIDI-63 for synth808, as the receiver reads a bank
// it was given unchecked, as every family does: a program the bank lacks,
// or the program of a partial last patch, sets the default patch and is
// passed over; a program whose bytes are no patch sets the default and is
// counted as a patch refused; starting with a faulty program 0 gives the default and
// says so; a sound with no bank starts on the default.
// synth808.md S808-10.
#[test]
fn dec_7774_the_receiver_takes_a_faulty_or_missing_program_as_the_rules_say() {
    let patches = [distinct(), distinct().with(byte::CY_TONE, 1)];
    let mut faulty = image(&patches);
    faulty[PATCH_BYTES + 3] = 130;
    let banks = Banks::new(&[&faulty]);
    let (mut midi, outcome) = started(&banks);
    assert_eq!(outcome, Outcome::Applied);
    assert_eq!(*midi.synth808().patch(), patches[0]);
    // Past the bank: passed over, the default.
    assert_eq!(midi.midi(&program(2), &banks), Outcome::PassedOver);
    assert_eq!(*midi.synth808().patch(), Patch::DEFAULT);
    assert_eq!(midi.midi(&program(0), &banks), Outcome::Applied);
    assert_eq!(midi.midi(&program(127), &banks), Outcome::PassedOver);
    assert_eq!(*midi.synth808().patch(), Patch::DEFAULT);
    assert_eq!(midi.midi(&program(0), &banks), Outcome::Applied);
    // A bad byte: the default.
    assert_eq!(midi.midi(&program(1), &banks), Outcome::PatchRefused);
    assert_eq!(*midi.synth808().patch(), Patch::DEFAULT);
    // A partial patch at the end of the image is no patch there.
    let mut partial = image(&patches);
    partial.truncate(PATCH_BYTES + 10);
    let banks = Banks::new(&[&partial]);
    let (mut midi, _) = started(&banks);
    assert_eq!(*midi.synth808().patch(), patches[0]);
    assert_eq!(midi.midi(&program(1), &banks), Outcome::PassedOver);
    assert_eq!(*midi.synth808().patch(), Patch::DEFAULT);
    // A faulty program 0 at the start.
    let mut first_faulty = image(&patches);
    first_faulty[0] = 128;
    let banks = Banks::new(&[&first_faulty]);
    let (midi, outcome) = started(&banks);
    assert_eq!(outcome, Outcome::PatchRefused);
    assert_eq!(*midi.synth808().patch(), Patch::DEFAULT);
    // No bank at all.
    let (midi, outcome) = started(&Banks::none());
    assert_eq!(outcome, Outcome::Applied);
    assert_eq!(*midi.synth808().patch(), Patch::DEFAULT);
}
