//! The programming interface of synth106 and synth60, without the sound
//! (`neoteletext-common/docs/audio/synth106-synth60.md`, "S106-n"): the
//! three system exclusive messages with the Juno-106 manual's own examples
//! as vectors, the JU-06A's controllers and bands, the bend range, the
//! patch's forms, the banks and the restatement.

// Without the feature there is nothing here to test.
#![cfg(feature = "interface")]
#![allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    reason = "a test"
)]

use neoteletext_audio_instruments::midi::{Banks, ChannelMessage, Message, Outcome, status};

use neoteletext_audio_instruments::synth106::interface::{self, MOST_PATCH_BYTES, Tracker, ju06a};

use neoteletext_audio_instruments::synth106::{ChorusMode, Model, Patch, Slider};

// Verifies S106-10, S106-12, S106-38 and S106-39: banks of 1 and 128
// patches of each model, byte for byte; program changes reach each patch;

const MODELS: [Model; 2] = [Model::Synth106, Model::Synth60];

fn cc(number: u8, value: u8) -> Message<'static> {
    Message::Channel(ChannelMessage::new(status::CONTROL_CHANGE, 0, number, value))
}

fn on(channel: u8, kind: u8, data1: u8, data2: u8) -> Message<'static> {
    Message::Channel(ChannelMessage::new(kind, channel, data1, data2))
}

/// 128 patches, each unlike the others.
fn many(count: u8) -> Vec<Patch> {
    (0..count).map(|k| Patch::DEFAULT.with(Slider::VcfFrequency, k).with(Slider::Release, 127 - k)).collect()
}

/// Every message of `tracker`'s restatement on channel 0, as owned
/// messages: channel messages and system exclusive bytes after `F0`.
fn restated(tracker: &Tracker) -> Vec<Result<ChannelMessage, Vec<u8>>> {
    let mut out = Vec::new();
    tracker.restate(0, &mut |message| {
        out.push(match message {
            Message::Channel(message) => Ok(message),
            Message::SystemExclusive(bytes) => Err(bytes.to_vec()),
            Message::RealTime(byte) => panic!("a restatement holds no real-time message: {byte:#04x}"),
        });
    });
    out
}

/// Plays a restatement into `tracker`.
fn replay(tracker: &mut Tracker, messages: &[Result<ChannelMessage, Vec<u8>>], banks: &Banks<'_>) {
    for message in messages {
        let message = match message {
            Ok(message) => Message::Channel(*message),
            Err(bytes) => Message::SystemExclusive(bytes),
        };
        assert_ne!(tracker.take(&message, banks).0, Outcome::PassedOver, "{message:?}");
    }
}

// Verifies S106-40 (MIDI-93, MIDI-95): a restatement written from a live
// sound's state, played into a fresh instrument, gives the same state, in
// the document's order.
#[test]
fn s106_40_the_restatement_brings_a_fresh_part_to_the_state() {
    for model in MODELS {
        let patches = many(4);
        let mut image = vec![0; 4 * interface::patch_bytes(model)];
        interface::build_bank(model, &patches, 0, &mut image).unwrap();
        let banks = Banks::new(&[&image]);
        let mut sender = Tracker::new(model);
        sender.start(&banks);
        // Nothing moved: program 0 alone.
        assert_eq!(restated(&sender), [Ok(ChannelMessage::new(status::PROGRAM_CHANGE, 0, 0, 0))]);
        for message in [
            on(3, status::PROGRAM_CHANGE, 2, 0),
            cc(ju06a::VCF_FREQUENCY, 9),
            cc(ju06a::CHORUS, 96),
            cc(ju06a::BEND_RANGE, 99),
            on(0, status::PITCH_BEND, 5, 70),
            cc(7, 90),
            cc(1, 3),
            cc(64, 100),
        ] {
            sender.take(&message, &banks);
        }
        let messages = restated(&sender);
        let mut expected_panel = patches[2].with(Slider::VcfFrequency, 9);
        expected_panel.chorus = if model == Model::Synth60 { ChorusMode::Both } else { ChorusMode::Two };
        let mut packed = [0; MOST_PATCH_BYTES];
        let length = interface::pack_patch(model, &expected_panel, 2, 0, &mut packed);
        let mut expected = vec![Ok(ChannelMessage::new(status::PROGRAM_CHANGE, 0, 2, 0)), Err(packed[1..24].to_vec())];
        for control in packed[24..length].chunks(3) {
            expected.push(Ok(ChannelMessage::new(status::CONTROL_CHANGE, 0, control[1], control[2])));
        }
        expected.extend([
            Ok(ChannelMessage::new(status::CONTROL_CHANGE, 0, 87, 99)),
            Ok(ChannelMessage::new(status::PITCH_BEND, 0, 5, 70)),
            Ok(ChannelMessage::new(status::CONTROL_CHANGE, 0, 7, 90)),
            Ok(ChannelMessage::new(status::CONTROL_CHANGE, 0, 1, 3)),
            Ok(ChannelMessage::new(status::CONTROL_CHANGE, 0, 64, 127)),
        ]);
        assert_eq!(messages, expected, "{model:?}");
        let mut receiver = Tracker::new(model);
        receiver.start(&banks);
        replay(&mut receiver, &messages, &banks);
        assert_eq!(receiver.panel(), sender.panel(), "{model:?}");
        assert_eq!(receiver.common().channel(0), sender.common().channel(0), "{model:?}");
        assert_eq!(restated(&receiver), messages, "{model:?}: restated again, the same");
        // The bend range by registered parameter 0 is restated as its
        // sequence, and the selection put back to none.
        for message in [cc(101, 0), cc(100, 0), cc(6, 5), cc(38, 30), cc(101, 127), cc(100, 127)] {
            sender.take(&message, &banks);
        }
        let messages = restated(&sender);
        let mut receiver = Tracker::new(model);
        receiver.start(&banks);
        replay(&mut receiver, &messages, &banks);
        assert_eq!(receiver.common().channel(0), sender.common().channel(0), "{model:?}");
        assert_eq!(receiver.common().channel(0).bend_range_cents, 530);
    }
}
