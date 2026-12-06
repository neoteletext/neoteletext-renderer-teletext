//! synth80 played and programmed through its adopted interface
//! (`neoteletext-common/docs/audio/synth80.md`, cited as "S80-n"): the
//! messages it takes, the channels, pitch bend and its range, coarse and
//! fine pitch, the common messages, program change and banks, the patch
//! as control changes, a lost block, and the server's interface: the
//! check of messages, patches and banks, the presets and the restatement.

// Without the feature there is nothing here to test.
#![cfg(feature = "synth80")]
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::too_many_lines,
    reason = "a test, in f64 and on indices it derives itself"
)]

mod synth80_support;

use neoteletext_audio_instruments::midi::{Banks, ChannelMessage, Message, Outcome};
use synth80_support::{CONTROL, NOTE_ON, PITCH_BEND, samples};

use neoteletext_audio_instruments::synth80::interface::{
    self, BankError, MOST_BANK_IMAGE_BYTES, Tracker, build_bank, check_bank, check_patch, pack_patch, patch_messages,
};

use neoteletext_audio_instruments::synth80::presets::PRESETS;

use neoteletext_audio_instruments::synth80::{Control, Global, PATCH_BYTES, Patch, PatchError, Synth80};

/// A channel message.
const fn channel(status: u8, data1: u8, data2: u8) -> Message<'static> {
    Message::Channel(ChannelMessage { status, data1, data2 })
}

/// A control change on channel 1.
const fn cc(number: u8, value: u8) -> Message<'static> {
    channel(CONTROL, number, value)
}

/// Gives `synth80` each message with `banks`, and answers the outcomes.
fn give(synth80: &mut Synth80, messages: &[Message<'_>], banks: &Banks<'_>) -> Vec<Outcome> {
    messages.iter().map(|message| synth80.midi(message, banks)).collect()
}

/// `seconds` of raw samples.
fn raw(synth80: &mut Synth80, seconds: f64) -> Vec<i16> {
    let mut out = vec![0; samples(seconds)];
    synth80.render(&mut out);
    out
}

/// The registered parameter 0 sequence that sets the bend range.
fn bend_range(semitones: u8, cents: u8) -> [Message<'static>; 4] {
    [cc(101, 0), cc(100, 0), cc(6, semitones), cc(38, cents)]
}

/// A pitch bend of a 14-bit value.
const fn bend(value: u16) -> Message<'static> {
    channel(PITCH_BEND, (value & 0x7f) as u8, (value >> 7) as u8)
}

/// A bank of `count` patches, patch k with byte 0 at k and channel I's
/// LPF at 20 + k ÷ 2.
fn distinct(count: usize) -> Vec<Patch> {
    (0..count)
        .map(|number| {
            let mut patch = Patch::DEFAULT;
            patch.set_byte(0, number as u8);
            patch.tones[0].set(Control::Lpf, 20 + (number / 2) as u8);
            patch
        })
        .collect()
}

/// The image of a bank.
fn image(patches: &[Patch]) -> Vec<u8> {
    let mut out = [0; MOST_BANK_IMAGE_BYTES];
    let length = build_bank(patches, &mut out).unwrap();
    out[..length].to_vec()
}

#[test]
fn s80_41_and_s80_42_the_server_builds_and_checks_patches_banks_and_presets() {
    // Patches.
    let patch = Patch::with_tones(interface::preset("BRASS 1").unwrap(), interface::preset("BRASS 3").unwrap());
    let bytes = pack_patch(&patch);
    assert_eq!(bytes[..26], PRESETS[2].1.to_bytes());
    assert_eq!(bytes[26..52], PRESETS[14].1.to_bytes());
    assert_eq!(check_patch(&bytes), Ok(patch));
    assert_eq!(check_patch(&bytes[..84]), Err(PatchError::Length(84)));
    assert!(interface::preset("BRASS 9").is_none());
    for (name, tone) in PRESETS {
        assert_eq!(interface::preset(name), Some(tone));
    }
    // Banks of 1 and 128 patches; 0 and 129 refused.
    for count in [1, 128] {
        let image = image(&distinct(count));
        assert_eq!((image.len(), check_bank(&image)), (count * 85, Ok(count)));
    }
    let mut out = [0; MOST_BANK_IMAGE_BYTES];
    assert_eq!(build_bank(&[], &mut out), Err(BankError::Length(0)));
    assert_eq!(build_bank(&distinct(129), &mut out), Err(BankError::Length(129 * 85)));
    assert_eq!(check_bank(&[0; 86]), Err(BankError::Length(86)));
    assert_eq!(check_bank(&[]), Err(BankError::Length(0)));
    let mut faulty = image(&distinct(3));
    faulty[2 * 85 + 7] = 0x90;
    assert_eq!(check_bank(&faulty), Err(BankError::Patch(2, PatchError::Value(7))));
}

/// The messages of a run that moves every kind of state S80-46 restates.
fn busy_score() -> Vec<Message<'static>> {
    let mut messages = vec![cc(0, 1), channel(0xC0, 3, 0)];
    for (number, value) in
        [(40u8, 10), (48, 90), (3, 0), (5, 60), (25, 127), (27, 127), (28, 127), (95, 80), (8, 40), (110, 70)]
    {
        messages.push(cc(number, value));
    }
    messages.extend(bend_range(7, 25));
    messages.extend([bend(0x2400), channel(0xD0, 30, 0), cc(7, 90), cc(1, 20), cc(64, 127), cc(93, 70), cc(94, 50)]);
    messages
}

/// Restates `tracker` as a list.
fn restatement(tracker: &Tracker) -> Vec<Message<'static>> {
    let mut out = Vec::new();
    tracker.restate(&mut |message| {
        let Message::Channel(message) = message else { panic!("synth80 restates no system exclusive") };
        out.push(Message::Channel(message));
    });
    out
}

#[test]
fn s80_46_the_restatement_brings_a_fresh_instrument_to_the_state() {
    let first = image(&distinct(8));
    let second = image(&distinct(8).into_iter().rev().collect::<Vec<_>>());
    let banks = Banks::new(&[&first, &second]);
    let mut tracker = Tracker::new();
    let mut synth80 = Synth80::new();
    synth80.start(&banks);
    for message in busy_score() {
        tracker.take(&message);
        synth80.midi(&message, &banks);
    }
    let said = restatement(&tracker);
    // Its order: bank select and the program, the controls by number, the
    // range, the performance state, then the tuning.
    assert_eq!(said[..2], [cc(0, 1), channel(0xC0, 3, 0)]);
    assert_eq!(
        said[2..12]
            .iter()
            .map(|message| match message {
                Message::Channel(message) => message.data1,
                Message::SystemExclusive(_) => 0,
                Message::RealTime(byte) => panic!("no real-time message here: {byte:#04x}"),
            })
            .collect::<Vec<_>>(),
        [3, 5, 8, 25, 27, 28, 40, 48, 95, 110]
    );
    assert_eq!(said[said.len() - 2..], [cc(93, 70), cc(94, 50)]);
    let mut fresh = Synth80::new();
    fresh.start(&banks);
    for message in &said {
        fresh.midi(message, &banks);
    }
    assert_eq!(*fresh.patch(), *synth80.patch());
    assert_eq!(fresh.common().channel(0), synth80.common().channel(0));
    assert_eq!((fresh.tuning(), fresh.wheel_and_volume()), (synth80.tuning(), synth80.wheel_and_volume()));

    // After an inline patch the patch is restated as its 85 controls, in
    // byte order, then what moved since.
    let mut tracker = Tracker::new();
    let mut synth80 = Synth80::new();
    let mut inline = Patch::with_tones(PRESETS[0].1, PRESETS[12].1);
    inline.set(Global::SubVco, 30);
    let messages: Vec<_> = patch_messages(&inline, 0).collect();
    tracker.inline_patch(&inline);
    give(&mut synth80, &messages, &banks);
    for message in [cc(48, 12), cc(0, 2)] {
        tracker.take(&message);
        synth80.midi(&message, &banks);
    }
    let said = restatement(&tracker);
    assert_eq!(said[..PATCH_BYTES], messages[..]);
    let mut fresh = Synth80::new();
    give(&mut fresh, &said, &banks);
    assert_eq!(*fresh.patch(), *synth80.patch());
    assert_eq!(fresh.common().channel(0), synth80.common().channel(0));
}

#[test]
fn s80_46_and_midi_97_a_restatement_changes_nothing_where_the_state_is_held() {
    let first = image(&distinct(8));
    let banks = Banks::new(&[&first]);
    let run = |restate: bool| {
        let mut tracker = Tracker::new();
        let mut synth80 = Synth80::new();
        synth80.start(&banks);
        let mut out = Vec::new();
        let notes = [(60u8, 100u8), (64, 90), (67, 80), (72, 70)];
        for (index, message) in busy_score().into_iter().enumerate() {
            tracker.take(&message);
            synth80.midi(&message, &banks);
            if let Some(&(key, velocity)) = notes.get(index % 7) {
                synth80.event(NOTE_ON, key, velocity);
            }
            out.extend(raw(&mut synth80, 0.01));
            if restate {
                for message in restatement(&tracker) {
                    synth80.midi(&message, &banks);
                }
            }
            out.extend(raw(&mut synth80, 0.01));
        }
        out.extend(raw(&mut synth80, 0.2));
        out
    };
    assert_eq!(run(true), run(false));
}
