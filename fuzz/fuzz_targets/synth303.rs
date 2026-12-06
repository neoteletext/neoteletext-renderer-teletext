//! synth303's patch and its event list (midi-architecture.md, MIDI-23,
//! MIDI-33, MIDI-34, MIDI-63, MIDI-124): the first two bytes are the length
//! of a bank image taken from the input, and the rest is read as a sequence
//! of blocks, each a two-byte length and its bytes, played in order with a
//! lost block wherever a length's top bit is set. Whatever the bank and the
//! blocks hold, nothing panics, every block renders exactly its 960
//! samples, the meter stays within its ranges and the patch played is one
//! its own bytes read back as. Every eight bytes of the input are also
//! read as a patch by themselves: they are a patch exactly when each knob
//! is at most 127 and the waveform 0 or 1, a patch's bytes read back as
//! the bytes it came from, and anything else is refused.
//!
//! The same blocks are also played into a local sound of codec 20
//! (RULE-60), which gives the receiver's instrument's samples, and taken
//! by the state a page's rules read of a sound of family 20 (RULE-28 to
//! RULE-30, S303-24), every field of which reads within its table's range;
//! once the instrument has taken every message (a message that comes while
//! all sound off takes the sound out waits for it), the fields read the
//! patch it plays.
#![no_main]

use libfuzzer_sys::fuzz_target;
use neoteletext_audio_instruments::BLOCK_SAMPLES;
use neoteletext_audio_instruments::local::Local;
use neoteletext_audio_instruments::midi::{Banks, DATA_MAX, Instrument, MOST_EVENTS, StageCode, family, play_block};
use neoteletext_audio_instruments::synth303::patch::byte;
use neoteletext_audio_instruments::synth303::{PATCH_BYTES, Patch, PatchFault, Synth303, midi::Midi};
use neoteletext_audio_instruments::watch::Watched;

/// A length's bit that marks the block lost.
const LOST: u16 = 0x8000;

/// Reads `bytes` as a patch and checks the answer against the rule.
fn read_patch(bytes: &[u8]) {
    let valid = bytes.len() == PATCH_BYTES
        && bytes
            .iter()
            .enumerate()
            .all(|(place, &value)| if place == byte::WAVEFORM { value <= 1 } else { value <= DATA_MAX });
    match Patch::from_bytes(bytes) {
        Ok(patch) => {
            assert!(valid, "{bytes:?} is no patch");
            assert_eq!(patch.to_bytes().as_slice(), bytes);
        }
        Err(PatchFault::Length(length)) => assert!(length == bytes.len() && length != PATCH_BYTES),
        Err(PatchFault::Knob { byte: place, value }) => {
            assert!(!valid && place != byte::WAVEFORM && bytes.get(place) == Some(&value) && value > DATA_MAX);
        }
        Err(PatchFault::Waveform(value)) => assert!(!valid && bytes.get(byte::WAVEFORM) == Some(&value) && value > 1),
    }
}

/// The parts a rule can name: MIDI channels 1 to 16.
const PARTS: u8 = 16;
/// Samples rendered after the last block, more than all sound off's 256,
/// so that a message it held back has been taken.
const SETTLE_BLOCKS: usize = 2;

/// Every field of every part reads within its table's range, and the same
/// on every part (S303-2).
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
    assert!(meter.stage.code() <= 4 && meter.voices <= 1);
    assert!(meter.stage.code() != 0 || meter.level == 0, "an idle envelope is at level 0");
    let patch = *midi.synth303().patch();
    assert_eq!(Patch::from_bytes(&patch.to_bytes()), Ok(patch));
}

fuzz_target!(|data: &[u8]| {
    for bytes in data.chunks(PATCH_BYTES) {
        read_patch(bytes);
    }
    read_patch(data);

    let [high, low, rest @ ..] = data else { return };
    let (image, mut blocks) = rest.split_at(usize::from(u16::from_be_bytes([*high, *low])).min(rest.len()));
    let images = [image];
    let banks = Banks::new(&images);
    let mut midi = Midi::new(Synth303::new());
    let _ = midi.start(&banks);
    check(&midi);
    let mut local = Local::new(family::SYNTH303, 0, 0, 0).expect("synth303 has a local sound");
    let _ = local.start_with(&banks, &[]);
    let mut watched = Watched::new(family::SYNTH303, 0, &banks).expect("synth303 has fields");
    read_fields(&watched, &banks);
    let (mut pcm, mut heard) = ([0_i16; BLOCK_SAMPLES], [0_i16; BLOCK_SAMPLES]);
    while let [high, low, rest @ ..] = blocks {
        let length = u16::from_be_bytes([*high, *low]);
        let (block, after) = rest.split_at(usize::from(length & !LOST).min(rest.len()));
        if length & LOST == 0 {
            let played = play_block(&mut midi, block, &banks, &mut pcm);
            assert!(played.events as usize <= MOST_EVENTS);
            assert_eq!(play_block(&mut local, block, &banks, &mut heard), played);
            watched.take_block(block, &banks);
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
    let played = midi.synth303().patch().to_bytes().map(i32::from);
    assert_eq!(fields, played, "the fields read the patch the instrument plays");
});
