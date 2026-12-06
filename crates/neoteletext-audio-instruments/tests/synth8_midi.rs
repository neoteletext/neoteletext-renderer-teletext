//! synth8's adopted interface as the receiver plays it
//! (`neoteletext-common/docs/audio/synth8.md`, cited "S8-n"): the messages
//! it takes and on which channels, the panel's controllers, program change
//! from the bank, the common behaviours, the bend depth by controller 41
//! and by registered parameter number 0, a lost block, and the server's
//! restatement.

// Without the feature there is nothing here to test.
#![cfg(feature = "synth8")]
#![allow(
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::too_many_lines,
    reason = "a test"
)]

#[path = "synth8_support.rs"]
mod support;

use neoteletext_audio_instruments::midi::{Banks, ChannelMessage, Instrument, Message, Outcome, status};

use neoteletext_audio_instruments::synth8::interface::{Tracker, build_bank};

use neoteletext_audio_instruments::synth8::midi::Midi;

use neoteletext_audio_instruments::synth8::{KeyMode, PATCH_BYTES, Param, Patch, Synth8};

use support::{CONTROL, PITCH_BEND, samples, square};

/// Program change.
const PROGRAM: u8 = 0xc0;

/// A message on a channel, 0 to 15.
fn message(kind: u8, channel: u8, data1: u8, data2: u8) -> Message<'static> {
    Message::Channel(ChannelMessage::new(kind, channel, data1, data2))
}

/// A bank of `count` patches, patch k's LFO RATE at k, which with no
/// modulation is not heard: each tells which it is.
fn bank(count: usize) -> Vec<u8> {
    let patches: Vec<Patch> = (0..count).map(|number| square().with(Param::LfoRate, number as u8)).collect();
    let mut image = vec![0u8; count * PATCH_BYTES];
    assert_eq!(build_bank(&patches, &mut image), Ok(image.len()));
    image
}

/// synth8 in a key mode, started from `image` as bank index 0.
fn started(key_mode: KeyMode, image: &[u8]) -> Midi {
    let mut synth = Synth8::new();
    synth.set_key_mode(key_mode);
    let mut midi = Midi::new(synth);
    let _ = midi.start(&Banks::new(&[image]));
    midi
}

/// Sends one message.
fn send(midi: &mut Midi, image: &[u8], message: &Message<'_>) -> Outcome {
    midi.midi(message, &Banks::new(&[image]))
}

/// Renders so many seconds, as full scale 1.
fn play(midi: &mut Midi, seconds: f64) -> Vec<f64> {
    let mut out = vec![0i16; samples(seconds)];
    midi.render(&mut out);
    out.iter().map(|&sample| f64::from(sample) / 32_768.0).collect()
}

/// Writes `messages` into a fresh instrument and into a tracker, then
/// plays the tracker's restatement into a second fresh instrument.
fn restated(image: &[u8], messages: &[Message<'static>]) -> (Midi, Midi, Tracker) {
    let mut original = started(KeyMode::Dual, image);
    let mut tracker = Tracker::new();
    for each in messages {
        let _ = send(&mut original, image, each);
        tracker.take(each);
    }
    let mut copy = started(KeyMode::Dual, image);
    let mut restatement = Vec::new();
    tracker.restate(&mut |each| {
        if let Message::Channel(channel) = each {
            restatement.push(channel);
        }
    });
    for channel in restatement {
        let _ = send(&mut copy, image, &Message::Channel(channel));
    }
    (original, copy, tracker)
}

#[test]
fn s8_29_the_restatement_brings_a_fresh_synth8_to_the_same_state() {
    let image = bank(16);
    let messages = [
        message(PROGRAM, 0, 5, 0),
        message(PROGRAM, 1, 9, 0),
        message(CONTROL, 0, 3, 99),
        message(CONTROL, 0, 63, 70),
        message(CONTROL, 0, 35, 64),
        message(CONTROL, 1, 119, 64),
        message(CONTROL, 1, 108, 0),
        message(CONTROL, 0, 9, 30),
        message(CONTROL, 1, 81, 40),
        message(CONTROL, 0, 110, 50),
        message(CONTROL, 1, 57, 127),
        message(CONTROL, 1, 87, 127),
        message(PITCH_BEND, 4, 0, 90),
        message(CONTROL, 3, 64, 127),
        message(CONTROL, 0, 1, 33),
        message(CONTROL, 0, 5, 20),
        message(CONTROL, 0, 7, 100),
        message(CONTROL, 0, 8, 30),
        message(CONTROL, 0, 11, 90),
        message(CONTROL, 0, 118, 127),
        message(CONTROL, 0, 101, 0),
        message(CONTROL, 0, 100, 0),
        message(CONTROL, 0, 6, 5),
        message(CONTROL, 0, 38, 25),
    ];
    let (mut original, mut copy, tracker) = restated(&image, &messages);
    assert_eq!(original.synth().patch(), copy.synth().patch());
    assert_eq!(original.synth().lower_patch(), copy.synth().lower_patch());
    assert_eq!(original.synth().performance(), copy.synth().performance());
    assert_eq!(tracker.bend_depth_cents(), 525);
    // The same notes now sound the same: wheel, bend, hold, volume,
    // expression and balance were restated too.
    for midi in [&mut original, &mut copy] {
        for key in [55, 60, 67] {
            let _ = send(midi, &image, &message(status::NOTE_ON, 0, key, 100));
        }
    }
    assert_eq!(play(&mut original, 0.5), play(&mut copy, 0.5));
    // And by controller 41: restated as 41.
    let (original, copy, _) = restated(&image, &[message(CONTROL, 2, 41, 90)]);
    assert_eq!(original.synth().performance(), copy.synth().performance());
}

#[test]
fn s8_29_a_restatement_of_the_state_held_changes_nothing_heard() {
    // MIDI-97: a viewer who lost nothing hears nothing of it.
    let image = bank(8);
    let messages = [
        message(PROGRAM, 0, 3, 0),
        message(CONTROL, 0, 3, 60),
        message(CONTROL, 0, 64, 127),
        message(PITCH_BEND, 0, 0, 70),
        message(CONTROL, 0, 41, 30),
        message(CONTROL, 1, 20, 86),
    ];
    let run = |restate: bool| {
        let mut midi = started(KeyMode::Dual, &image);
        let mut tracker = Tracker::new();
        for each in &messages {
            let _ = send(&mut midi, &image, each);
            tracker.take(each);
        }
        for key in [57, 64] {
            let _ = send(&mut midi, &image, &message(status::NOTE_ON, 0, key, 100));
        }
        let mut out = play(&mut midi, 0.3);
        if restate {
            let mut restatement = Vec::new();
            tracker.restate(&mut |each| {
                if let Message::Channel(channel) = each {
                    restatement.push(channel);
                }
            });
            for channel in restatement {
                let _ = send(&mut midi, &image, &Message::Channel(channel));
            }
        }
        out.extend(play(&mut midi, 0.3));
        out
    };
    assert_eq!(run(true), run(false));
}

#[test]
fn s8_29_the_restatement_is_in_the_document_s_order() {
    let mut tracker = Tracker::new();
    for each in [
        message(CONTROL, 1, 3, 10),
        message(CONTROL, 0, 87, 127),
        message(CONTROL, 0, 63, 70),
        message(CONTROL, 0, 3, 50),
        message(CONTROL, 0, 1, 20),
        message(CONTROL, 0, 41, 64),
        message(PROGRAM, 1, 4, 0),
        message(CONTROL, 1, 9, 20),
    ] {
        tracker.take(&each);
    }
    let mut out = Vec::new();
    tracker.restate(&mut |each| {
        if let Message::Channel(channel) = each {
            out.push((channel.status, channel.data1, channel.data2));
        }
    });
    assert_eq!(
        out,
        [
            (0xc0, 0, 0),
            (0xb0, 3, 50),
            (0xb0, 62, 70),
            (0xb0, 87, 127),
            (0xb0, 1, 20),
            (0xb0, 41, 64),
            (0xc1, 4, 0),
            (0xb1, 9, 20),
        ]
    );
    // A fresh tracker restates the two programs alone (SRV-70).
    let mut out = Vec::new();
    Tracker::new().restate(&mut |each| {
        if let Message::Channel(channel) = each {
            out.push(channel.status);
        }
    });
    assert_eq!(out, [0xc0, 0xc1]);
}
