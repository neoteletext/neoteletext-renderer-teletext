//! synth808's patch, its bank and its event list (midi-architecture.md,
//! MIDI-23, MIDI-33, MIDI-34, MIDI-53, MIDI-63, MIDI-124): the first two
//! bytes are the length of a bank image taken from the input, and the
//! rest is read as a sequence of blocks, each a two-byte length and its
//! bytes, played in order with a lost block wherever a length's top bit
//! is set. Whatever the bank and the blocks hold, nothing panics, every
//! block renders exactly its 960 samples, the meter stays within its
//! ranges, and the patch played is one its own bytes read back as. Every
//! 22 bytes of the input are also read as a patch by themselves: they are
//! a patch exactly when each is at most 127, a patch's bytes read back as
//! the bytes it came from, and anything else is refused; the bank image
//! is a bank exactly when it is 1 to 128 such patches.
//!
//! The server's tracker takes every message of every block the instrument
//! accepts; its restatement, given to a fresh tracker, leaves the same
//! patch.
//!
//! The same blocks are also played into a local sound of codec 21
//! (RULE-60), which gives the receiver's instrument's samples, and taken
//! by the state a page's rules read of a sound of family 21 (RULE-28 to
//! RULE-30, TODO-7785), every field of which reads within its table's
//! range and the same on every part; once the instrument has taken every
//! message, the fields read the patch it plays.
#![no_main]

use libfuzzer_sys::fuzz_target;
use neoteletext_audio_instruments::BLOCK_SAMPLES;
use neoteletext_audio_instruments::local::Local;
use neoteletext_audio_instruments::midi::block::{Events, Read};
use neoteletext_audio_instruments::midi::{Banks, DATA_MAX, Instrument, MOST_EVENTS, StageCode, family, play_block};
use neoteletext_audio_instruments::synth808::interface::{self, BankError, Tracker};
use neoteletext_audio_instruments::synth808::midi::Midi;
use neoteletext_audio_instruments::synth808::patch::CIRCUITS;
use neoteletext_audio_instruments::synth808::{PATCH_BYTES, Patch, PatchFault, Synth808};
use neoteletext_audio_instruments::watch::Watched;

/// A length's bit that marks the block lost.
const LOST: u16 = 0x8000;

/// Reads `bytes` as a patch and checks the answer against the rule.
fn read_patch(bytes: &[u8]) {
    let valid = bytes.len() == PATCH_BYTES && bytes.iter().all(|&value| value <= DATA_MAX);
    match Patch::from_bytes(bytes) {
        Ok(patch) => {
            assert!(valid, "{bytes:?} is no patch");
            assert_eq!(patch.to_bytes().as_slice(), bytes);
        }
        Err(PatchFault::Length(length)) => assert!(length == bytes.len() && length != PATCH_BYTES),
        Err(PatchFault::Knob { byte, value }) => {
            assert!(!valid && bytes.get(byte) == Some(&value) && value > DATA_MAX);
        }
    }
}

/// Checks the image as a bank against the rule.
fn read_bank(image: &[u8]) {
    let whole =
        !image.is_empty() && image.len() <= interface::MOST_BANK_IMAGE_BYTES && image.len().is_multiple_of(PATCH_BYTES);
    match interface::check_bank(image) {
        Ok(patches) => {
            assert!(whole && image.iter().all(|&value| value <= DATA_MAX));
            assert_eq!(patches * PATCH_BYTES, image.len());
        }
        Err(BankError::Length(length)) => assert!(!whole && length == image.len()),
        Err(BankError::Patch(number, _)) => {
            let bytes = image.get(number * PATCH_BYTES..(number + 1) * PATCH_BYTES).expect("a patch of the image");
            assert!(whole && bytes.iter().any(|&value| value > DATA_MAX));
        }
    }
}

/// The parts a rule can name: MIDI channels 1 to 16.
const PARTS: u8 = 16;
/// Blocks rendered after the last block, longer than all sound off's fade
/// of 5.3 ms, so that whatever it held back has been taken.
const SETTLE_BLOCKS: usize = 2;

/// Every field of every part reads within its table's range, and the same
/// on every part, since every channel is the one instrument.
fn read_fields(watched: &Watched, banks: &Banks<'_>) -> [i32; PATCH_BYTES] {
    let mut first = [0; PATCH_BYTES];
    assert_eq!(watched.fields().len(), PATCH_BYTES);
    for part in 0..PARTS {
        for ((number, field), read) in (0_u16..).zip(watched.fields()).zip(&mut first) {
            let value = watched.field(part, number, banks).expect("a field of the table");
            assert!((field.least..=field.greatest).contains(&value), "{} reads {value}", field.name);
            if part == 0 {
                *read = value;
            }
            assert_eq!(value, *read, "part {part} reads as part 1");
        }
    }
    first
}

/// What must hold of the instrument between blocks.
fn check(midi: &Midi) {
    let meter = midi.meter(0);
    assert!(meter.stage.code() <= 4 && usize::from(meter.voices) <= CIRCUITS);
    assert!(meter.stage.code() != 0 || meter.level == 0, "an idle envelope is at level 0");
    let patch = *midi.synth808().patch();
    assert_eq!(Patch::from_bytes(&patch.to_bytes()), Ok(patch));
}

fuzz_target!(|data: &[u8]| {
    for bytes in data.chunks(PATCH_BYTES) {
        read_patch(bytes);
    }
    read_patch(data);

    let [high, low, rest @ ..] = data else { return };
    let (image, mut blocks) = rest.split_at(usize::from(u16::from_be_bytes([*high, *low])).min(rest.len()));
    read_bank(image);
    let images = [image];
    let banks = Banks::new(&images);
    let mut midi = Midi::new(Synth808::new());
    let _ = midi.start(&banks);
    check(&midi);
    let mut local = Local::new(family::SYNTH808, 0, 0, 0).expect("synth808 has a local sound");
    let _ = local.start_with(&banks, &[]);
    let mut watched = Watched::new(family::SYNTH808, 0, &banks).expect("synth808 has fields");
    read_fields(&watched, &banks);
    let mut tracker = Tracker::new();
    let (mut pcm, mut heard) = ([0_i16; BLOCK_SAMPLES], [0_i16; BLOCK_SAMPLES]);
    while let [high, low, rest @ ..] = blocks {
        let length = u16::from_be_bytes([*high, *low]);
        let (block, after) = rest.split_at(usize::from(length & !LOST).min(rest.len()));
        if length & LOST == 0 {
            let played = play_block(&mut midi, block, &banks, &mut pcm);
            assert!(played.events as usize <= MOST_EVENTS);
            assert_eq!(play_block(&mut local, block, &banks, &mut heard), played);
            watched.take_block(block, &banks);
            for read in Events::new(block) {
                if let Read::Event(event) = read
                    && interface::accepts(&event.message)
                {
                    tracker.take(&event.message);
                }
            }
        } else {
            midi.lost();
            midi.render(&mut pcm);
            local.lost();
            local.render(&mut heard);
            watched.release_all();
        }
        assert_eq!(pcm, heard, "the local sound plays the receiver's instrument");
        check(&midi);
        read_fields(&watched, &banks);
        blocks = after;
    }
    for _ in 0..SETTLE_BLOCKS {
        midi.render(&mut pcm);
    }
    let fields = read_fields(&watched, &banks);
    let played = midi.synth808().patch().to_bytes().map(i32::from);
    assert_eq!(fields, played, "the fields read the patch the instrument plays");
    // The restatement leaves a fresh tracker with the same patch.
    let mut restated = Tracker::new();
    tracker.restate(&mut |message| restated.take(&message));
    assert_eq!(restated.patch(&banks), tracker.patch(&banks));
});
