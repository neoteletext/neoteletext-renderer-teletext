//! synth106 and synth60 as the receiver plays them, through
//! `synth106::midi::Midi` (`neoteletext-common/docs/audio/synth106-synth60.md`,
//! "S106-n"): what each message does to the sound.

// Without the feature there is nothing here to test.
#![cfg(feature = "synth106")]
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "a test"
)]

#[path = "synth106_support.rs"]
mod support;

use neoteletext_audio_instruments::midi::{Banks, ChannelMessage, Instrument, Message, Outcome, status};

use neoteletext_audio_instruments::synth106::interface::{self, ju06a};

use neoteletext_audio_instruments::synth106::midi::Midi;

use neoteletext_audio_instruments::synth106::{Model, Slider, Synth106};

use support::{MODELS, flat, square};

/// An instrument started on a bank whose program 0 is `patch`.
fn started(model: Model, image: &[u8]) -> Midi {
    let mut midi = Midi::new(Synth106::new(model));
    assert_eq!(midi.start(&Banks::new(&[image])), Outcome::Applied);
    midi
}

fn channel(kind: u8, channel: u8, data1: u8, data2: u8) -> Message<'static> {
    Message::Channel(ChannelMessage::new(kind, channel, data1, data2))
}

fn note_on(key: u8, velocity: u8) -> Message<'static> {
    channel(status::NOTE_ON, 0, key, velocity)
}

fn cc(number: u8, value: u8) -> Message<'static> {
    channel(status::CONTROL_CHANGE, 0, number, value)
}

/// Renders `count` samples.
fn render(midi: &mut Midi, count: usize) -> Vec<i16> {
    let mut out = vec![0; count];
    midi.render(&mut out);
    out
}

/// A score that moves the panel, the bend, its range, the volume and hold
/// while notes sound: a message every few blocks.
fn busy(block: usize) -> Vec<Message<'static>> {
    match block {
        0 => vec![note_on(60, 100), note_on(67, 100)],
        3 => vec![cc(ju06a::VCF_FREQUENCY, 70), cc(ju06a::CHORUS, 96)],
        5 => vec![cc(87, 50), channel(status::PITCH_BEND, 0, 0, 90)],
        7 => vec![cc(64, 127), channel(status::NOTE_OFF, 0, 60, 0)],
        9 => vec![cc(7, 90), cc(1, 64), cc(ju06a::DCO_PWM_SOURCE, 86)],
        11 => vec![note_on(64, 100), cc(64, 0)],
        13 => vec![cc(101, 0), cc(100, 0), cc(6, 4), cc(101, 127), cc(100, 127)],
        15 => vec![channel(status::PROGRAM_CHANGE, 0, 1, 0), note_on(72, 100)],
        17 => vec![cc(ju06a::ENV_RELEASE, 90)],
        _ => vec![],
    }
}

// Verifies S106-40 and MIDI-97: a restatement of the state an instrument
// already holds, at the start of every block, changes no sample.
#[test]
fn s106_40_a_restatement_of_the_state_held_is_not_heard() {
    for model in MODELS {
        let patches = [flat(model, square()), flat(model, square()).with(Slider::VcfFrequency, 90)];
        let mut image = vec![0; 2 * interface::patch_bytes(model)];
        interface::build_bank(model, &patches, 0, &mut image).unwrap();
        let banks = Banks::new(&[&image]);
        let run = |restate: bool| {
            let mut midi = started(model, &image);
            // The server's copy of the state, fed what the instrument is.
            let mut tracker = interface::Tracker::new(model);
            tracker.start(&banks);
            let mut out = Vec::new();
            for block in 0..25 {
                if restate {
                    let mut messages: Vec<Result<ChannelMessage, Vec<u8>>> = Vec::new();
                    tracker.restate(0, &mut |message| {
                        messages.push(match message {
                            Message::Channel(message) => Ok(message),
                            Message::SystemExclusive(bytes) => Err(bytes.to_vec()),
                            Message::RealTime(byte) => panic!("a restatement holds no real-time message: {byte:#04x}"),
                        });
                    });
                    for message in &messages {
                        let message = match message {
                            Ok(message) => Message::Channel(*message),
                            Err(bytes) => Message::SystemExclusive(bytes),
                        };
                        assert_ne!(midi.midi(&message, &banks), Outcome::PassedOver);
                        tracker.take(&message, &banks);
                    }
                }
                for message in busy(block) {
                    midi.midi(&message, &banks);
                    tracker.take(&message, &banks);
                }
                out.extend(render(&mut midi, 960));
            }
            out
        };
        let plain = run(false);
        assert!(plain.iter().any(|&sample| sample.unsigned_abs() > 300));
        assert_eq!(run(true), plain, "{model:?}");
    }
}
