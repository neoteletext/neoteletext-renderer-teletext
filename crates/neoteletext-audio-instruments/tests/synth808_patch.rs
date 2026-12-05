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

mod synth808_support;

use neoteletext_audio_instruments::midi::{Banks, ChannelMessage, Instrument, Message, Outcome, status};
use neoteletext_audio_instruments::synth808::Synth808;
use neoteletext_audio_instruments::synth808::interface::{
    BankError, CONTROLLERS, DEFAULT_BYTES, MOST_BANK_IMAGE_BYTES, PATCH_BYTES, Patch, PatchFault, bank_patch,
    build_bank, check_bank, check_patch, moves, pack_patch, place,
};
use neoteletext_audio_instruments::synth808::midi::Midi;
use neoteletext_audio_instruments::synth808::patch::{KNOB_CENTRE, KNOB_FULL, MOST_PATCHES, byte};
use synth808_support::{CONTROL, NOTE_ON, PLAIN, instrument, key, render};

/// The controllers of the 22 knobs in the patch's order, as the brief
/// lists them (DEC-7774 item 6): BD LEVEL, TONE, DECAY; SD LEVEL, TONE,
/// SNAPPY; LT/LC, MT/MC and HT/HC LEVEL and TUNING; RS/CL, CP/MA and CB
/// LEVEL; CY LEVEL, TONE, DECAY; OH LEVEL, DECAY; CH LEVEL; ACCENT LEVEL.
const BRIEF_CONTROLLERS: [u8; 22] =
    [20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 85, 86, 87, 88, 89, 90, 102, 103, 104, 105];
/// MASTER VOLUME (DEC-7774 item 6): the common layer's controller 7.
const MASTER_VOLUME: u8 = 7;
/// A patch of 22 bytes, as the brief sets it.
const _: () = assert!(PATCH_BYTES == 22 && MOST_PATCHES == 128 && MOST_BANK_IMAGE_BYTES == 128 * 22);

/// A patch whose every byte differs from its place's in the default.
fn distinct() -> Patch {
    let bytes: Vec<u8> = (0..PATCH_BYTES).map(|place| (place as u8 * 5 + 3) % 128).collect();
    Patch::from_bytes(&bytes).unwrap()
}

// Verifies DEC-7774 item 6: the patch is the 22 knobs in the brief's
// order, each on its controller, and the default patch is the service
// notes' measuring setting: every LEVEL and ACCENT LEVEL full, every
// TONE, DECAY, SNAPPY and TUNING at 12 o'clock.
// synth808.md S808-12 and S808-14.
#[test]
fn dec_7774_the_patch_is_the_panels_22_knobs_on_the_briefs_controllers() {
    assert_eq!(CONTROLLERS, BRIEF_CONTROLLERS);
    let places = [
        byte::BD_LEVEL,
        byte::BD_TONE,
        byte::BD_DECAY,
        byte::SD_LEVEL,
        byte::SD_TONE,
        byte::SD_SNAPPY,
        byte::LT_LEVEL,
        byte::LT_TUNING,
        byte::MT_LEVEL,
        byte::MT_TUNING,
        byte::HT_LEVEL,
        byte::HT_TUNING,
        byte::RS_LEVEL,
        byte::CP_LEVEL,
        byte::CB_LEVEL,
        byte::CY_LEVEL,
        byte::CY_TONE,
        byte::CY_DECAY,
        byte::OH_LEVEL,
        byte::OH_DECAY,
        byte::CH_LEVEL,
        byte::ACCENT_LEVEL,
    ];
    assert_eq!(places.to_vec(), (0..PATCH_BYTES).collect::<Vec<_>>());
    for (place_in_patch, number) in BRIEF_CONTROLLERS.into_iter().enumerate() {
        assert_eq!(place(number), Some(place_in_patch), "controller {number}");
        assert!(moves(number));
    }
    let levels = [
        byte::BD_LEVEL,
        byte::SD_LEVEL,
        byte::LT_LEVEL,
        byte::MT_LEVEL,
        byte::HT_LEVEL,
        byte::RS_LEVEL,
        byte::CP_LEVEL,
        byte::CB_LEVEL,
        byte::CY_LEVEL,
        byte::OH_LEVEL,
        byte::CH_LEVEL,
        byte::ACCENT_LEVEL,
    ];
    for (place_in_patch, value) in DEFAULT_BYTES.into_iter().enumerate() {
        let expected = if levels.contains(&place_in_patch) { KNOB_FULL } else { KNOB_CENTRE };
        assert_eq!(value, expected, "byte {place_in_patch}");
    }
    assert_eq!(Patch::default(), Patch::DEFAULT);
    assert_eq!(Patch::DEFAULT.to_bytes(), DEFAULT_BYTES);
}

// Verifies DEC-7774 item 6: every patch of 22 bytes of 0 to 127 reads
// back as its own bytes, through from_bytes and to_bytes and through the
// server's pack_patch and check_patch.
// synth808.md S808-16.
#[test]
fn dec_7774_every_valid_patch_reads_back_as_its_own_bytes() {
    for value in 0..=127_u8 {
        for place_in_patch in 0..PATCH_BYTES {
            let mut bytes = DEFAULT_BYTES;
            bytes[place_in_patch] = value;
            let patch = Patch::from_bytes(&bytes).unwrap();
            assert_eq!(patch.to_bytes(), bytes);
            assert_eq!(patch.knob(place_in_patch), value);
            assert_eq!(check_patch(&pack_patch(&patch)), Ok(patch));
        }
    }
    let patch = distinct();
    assert_eq!(Patch::from_bytes(&patch.to_bytes()), Ok(patch));
    // A place past the patch reads as 0 and changes nothing.
    assert_eq!(patch.knob(PATCH_BYTES), 0);
    assert_eq!(patch.with(PATCH_BYTES, 9), patch);
}

// Verifies DEC-7774 item 6: bytes of any length but 22 are refused, by
// their length, without a panic.
// synth808.md S808-16.
#[test]
fn dec_7774_bytes_of_any_other_length_are_no_patch() {
    let long = [0_u8; 3 * PATCH_BYTES];
    for length in (0..PATCH_BYTES).chain(PATCH_BYTES + 1..=3 * PATCH_BYTES) {
        assert_eq!(Patch::from_bytes(&long[..length]), Err(PatchFault::Length(length)), "{length} bytes");
        assert_eq!(check_patch(&long[..length]), Err(PatchFault::Length(length)));
    }
}

// Verifies DEC-7774 item 6: a knob's byte above 127 is refused, the
// fault naming the first such byte and its value; every value 128 to 255
// at every place.
// synth808.md S808-16.
#[test]
fn dec_7774_a_knob_above_127_is_no_patch_and_the_fault_names_its_byte_and_value() {
    for place_in_patch in 0..PATCH_BYTES {
        for value in 128..=255_u8 {
            let mut bytes = DEFAULT_BYTES;
            bytes[place_in_patch] = value;
            assert_eq!(
                Patch::from_bytes(&bytes),
                Err(PatchFault::Knob { byte: place_in_patch, value }),
                "byte {place_in_patch} = {value}"
            );
        }
    }
    // The first of several is named.
    let mut bytes = DEFAULT_BYTES;
    bytes[4] = 200;
    bytes[2] = 129;
    assert_eq!(Patch::from_bytes(&bytes), Err(PatchFault::Knob { byte: 2, value: 129 }));
    // `with` holds a knob to 127.
    assert_eq!(Patch::DEFAULT.with(3, 255).knob(3), 127);
}

// Verifies DEC-7774 item 6: each of the 22 controllers moves its own
// knob and no other, to the value sent; MASTER VOLUME is controller 7,
// which moves no knob.
// synth808.md S808-12.
#[test]
fn dec_7774_each_panel_controller_moves_its_own_knob_and_no_other() {
    for (place_in_patch, number) in BRIEF_CONTROLLERS.into_iter().enumerate() {
        for value in [0_u8, 1, 63, 64, 127] {
            let mut synth808 = instrument(&Patch::DEFAULT);
            synth808.event(CONTROL, number, value);
            let mut expected = DEFAULT_BYTES;
            expected[place_in_patch] = value;
            assert_eq!(synth808.patch().to_bytes(), expected, "controller {number} to {value}");
            assert_eq!(synth808.ignored_events(), 0);
        }
    }
    let mut synth808 = instrument(&Patch::DEFAULT);
    synth808.event(CONTROL, MASTER_VOLUME, 40);
    assert_eq!(synth808.volume(), 40);
    assert_eq!(*synth808.patch(), Patch::DEFAULT);
    assert!(!moves(MASTER_VOLUME));
}

// Verifies DEC-7774 item 6: a controller that is neither a knob nor one
// the instrument acts on is counted as ignored and changes nothing.
// synth808.md S808-1.
#[test]
fn dec_7774_controllers_that_move_no_control_are_counted_as_ignored() {
    let acted_on = [7_u8, 64, 120, 121, 123, 124, 125, 126, 127];
    let mut ignored = 0;
    let mut synth808 = instrument(&Patch::DEFAULT);
    for number in 0..=127_u8 {
        if BRIEF_CONTROLLERS.contains(&number) || acted_on.contains(&number) {
            continue;
        }
        synth808.event(CONTROL, number, 99);
        ignored += 1;
        assert_eq!(synth808.ignored_events(), ignored, "controller {number}");
        assert!(!moves(number));
    }
    assert_eq!(*synth808.patch(), Patch::DEFAULT);
    assert_eq!(synth808.volume(), 127);
}

/// A bank image of `patches`.
fn image(patches: &[Patch]) -> Vec<u8> {
    let mut out = [0; MOST_BANK_IMAGE_BYTES];
    let length = build_bank(patches, &mut out).unwrap();
    out[..length].to_vec()
}

/// 128 patches, each unlike its neighbours.
fn many() -> Vec<Patch> {
    (0..MOST_PATCHES).map(|number| distinct().with(byte::BD_TONE, number as u8)).collect()
}

fn program(number: u8) -> Message<'static> {
    Message::Channel(ChannelMessage::new(status::PROGRAM_CHANGE, 0, number, 0))
}

fn started(banks: &Banks<'_>) -> (Midi, Outcome) {
    let mut midi = Midi::new(Synth808::new());
    let outcome = midi.start(banks);
    (midi, outcome)
}

// Verifies DEC-7774 item 6 and MIDI-53, MIDI-56 form 2: banks of 1, 2 and
// 128 patches are built back to back, checked and read patch by patch by
// a program change; 0 and 129 patches are refused by their length.
// synth808.md S808-10 and S808-18.
#[test]
fn dec_7774_a_bank_of_1_to_128_patches_is_built_checked_and_read_by_program_change() {
    let mut out = [0; MOST_BANK_IMAGE_BYTES];
    // One patch.
    assert_eq!(build_bank(&[distinct()], &mut out), Ok(PATCH_BYTES));
    assert_eq!(out[..PATCH_BYTES], pack_patch(&distinct()));
    assert_eq!(check_bank(&out[..PATCH_BYTES]), Ok(1));
    // 128.
    let patches = many();
    assert_eq!(build_bank(&patches, &mut out), Ok(MOST_BANK_IMAGE_BYTES));
    for (number, patch) in patches.iter().enumerate() {
        assert_eq!(out[number * PATCH_BYTES..(number + 1) * PATCH_BYTES], pack_patch(patch), "patch {number}");
    }
    assert_eq!(check_bank(&out), Ok(MOST_PATCHES));
    let banks = Banks::new(&[&out]);
    let (mut midi, outcome) = started(&banks);
    assert_eq!(outcome, Outcome::Applied);
    assert_eq!(*midi.synth808().patch(), patches[0], "start takes program 0");
    for number in [0_u8, 1, 2, 64, 126, 127] {
        assert_eq!(midi.midi(&program(number), &banks), Outcome::Applied);
        assert_eq!(*midi.synth808().patch(), patches[usize::from(number)], "program {number}");
        assert_eq!(bank_patch(&banks, number), (patches[usize::from(number)], Outcome::Applied));
    }
    // None, and one too many.
    assert_eq!(build_bank(&[], &mut out), Err(BankError::Length(0)));
    let too_many = vec![Patch::DEFAULT; MOST_PATCHES + 1];
    assert_eq!(build_bank(&too_many, &mut out), Err(BankError::Length((MOST_PATCHES + 1) * PATCH_BYTES)));
    let long = vec![0_u8; MOST_BANK_IMAGE_BYTES + PATCH_BYTES];
    assert_eq!(check_bank(&long[..0]), Err(BankError::Length(0)));
    assert_eq!(check_bank(&long), Err(BankError::Length(MOST_BANK_IMAGE_BYTES + PATCH_BYTES)));
}

// Verifies MIDI-53 and MIDI-63 for synth808: an image whose length is not
// whole patches (a partial patch) is refused by its length; a bad byte is
// refused by the number of the first faulty patch, with its fault.
// synth808.md S808-18.
#[test]
fn dec_7774_a_partial_patch_and_a_bad_byte_are_refused() {
    let patches = many();
    let whole = image(&patches);
    for length in [1, PATCH_BYTES - 1, PATCH_BYTES + 1, 2 * PATCH_BYTES + 11, MOST_BANK_IMAGE_BYTES - 1] {
        assert_eq!(check_bank(&whole[..length]), Err(BankError::Length(length)), "{length} bytes");
    }
    let mut faulty = whole.clone();
    faulty[5 * PATCH_BYTES + 6] = 128;
    faulty[9 * PATCH_BYTES] = 200;
    assert_eq!(check_bank(&faulty), Err(BankError::Patch(5, PatchFault::Knob { byte: 6, value: 128 })));
    let mut last = whole;
    last[127 * PATCH_BYTES + 21] = 255;
    assert_eq!(check_bank(&last), Err(BankError::Patch(127, PatchFault::Knob { byte: 21, value: 255 })));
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

// Verifies DEC-7774 item 6: a patch set by a program change sounds as the
// same patch set by its 22 controllers.
// synth808.md S808-10 and S808-17.
#[test]
fn dec_7774_a_program_change_sounds_as_its_22_control_changes() {
    let patch = distinct();
    let bank = image(&[Patch::DEFAULT, patch]);
    let banks = Banks::new(&[&bank]);
    let play = |by_program: bool| {
        let (mut midi, _) = started(&banks);
        if by_program {
            midi.midi(&program(1), &banks);
        } else {
            for (number, value) in BRIEF_CONTROLLERS.into_iter().zip(patch.to_bytes()) {
                let message = Message::Channel(ChannelMessage::new(status::CONTROL_CHANGE, 0, number, value));
                assert_eq!(midi.midi(&message, &banks), Outcome::Applied);
            }
        }
        for key in [key::BASS_DRUM, key::SNARE, key::LOW_TOM, key::CYMBAL] {
            midi.midi(&Message::Channel(ChannelMessage::new(NOTE_ON, 0, key, PLAIN)), &banks);
        }
        let mut out = vec![0_i16; 4_800];
        midi.render(&mut out);
        out
    };
    let by_program = play(true);
    assert!(by_program.iter().any(|&sample| sample != 0));
    assert_eq!(by_program, play(false));
    // And not as the default.
    let mut default = instrument(&Patch::DEFAULT);
    for key in [key::BASS_DRUM, key::SNARE, key::LOW_TOM, key::CYMBAL] {
        default.event(NOTE_ON, key, PLAIN);
    }
    let heard: Vec<i16> = render(&mut default, 0.1).iter().map(|&value| (value * 32_768.0) as i16).collect();
    assert_ne!(heard, by_program);
}
