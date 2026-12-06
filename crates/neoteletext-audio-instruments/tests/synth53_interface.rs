//! synth53, synth52 and synth51 played as the receiver plays them, through
//! the Prophet-5's MIDI interface
//! (`neoteletext-common/docs/audio/synth53-synth52-synth51.md`, cited as
//! "S53-n").

#![cfg(feature = "synth53")]
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    reason = "a test, in f64"
)]

mod synth53_support;

use neoteletext_audio_instruments::midi::{Banks, ChannelMessage, Instrument, Message, Outcome, status};

use neoteletext_audio_instruments::synth53::interface::{
    Program, Tracker, Variant, edit_buffer_dump, parameter, program_dump,
};

use neoteletext_audio_instruments::synth53::midi::Midi;

use neoteletext_audio_instruments::synth53::{Model, Synth53};

/// An instrument of `model` started on `program` as its bank's program 0.
fn started(model: Model, program: &Program) -> Midi {
    let image = program_dump(0, 0, program).unwrap();
    let mut midi = Midi::new(Synth53::new(model));
    assert_eq!(midi.start(&Banks::new(&[&image])), Outcome::Applied);
    midi
}

fn channel(kind: u8, data1: u8, data2: u8) -> Message<'static> {
    Message::Channel(ChannelMessage::new(kind, 0, data1, data2))
}

fn cc(number: u8, value: u8) -> Message<'static> {
    channel(status::CONTROL_CHANGE, number, value)
}

fn take(midi: &mut Midi, message: &Message<'_>) -> Outcome {
    midi.midi(message, &Banks::none())
}

/// The default program with both frequency knobs two octaves up, where
/// key 69 is 440 Hz on synth53 (S53-6).
fn plain() -> Program {
    let mut program = Program::default_for(Variant::Synth53);
    let knob = Model::Synth53.frequency_knob(24);
    program.set(parameter::OSC_A_FREQUENCY, knob);
    program.set(parameter::OSC_B_FREQUENCY, knob);
    program
}

/// The program with one parameter changed.
fn with(mut program: Program, number: u8, value: u8) -> Program {
    assert!(program.set(number, value));
    program
}

/// Plays `events` (a sample and a message each) for `length` samples,
/// rendered in calls of at most `chunk` samples.
fn played(events: &[(usize, Message<'_>)], length: usize, chunk: usize) -> Vec<i16> {
    let mut midi = started(Model::Synth53, &plain());
    let mut out = vec![0i16; length];
    let mut done = 0;
    for (at, message) in events.iter().map(|(at, message)| (*at, Some(message))).chain([(length, None)]) {
        while done < at {
            let next = (done + chunk).min(at);
            midi.render(&mut out[done..next]);
            done = next;
        }
        if let Some(message) = message {
            take(&mut midi, message);
        }
    }
    out
}

/// A tune with parameter messages, a program's dump, the wheels, the
/// pedal and unison switched.
fn tune(dump: &[u8]) -> Vec<(usize, Message<'_>)> {
    vec![
        (0, channel(status::NOTE_ON, 60, 100)),
        (500, cc(99, 0)),
        (500, cc(98, parameter::CUTOFF)),
        (500, cc(6, 0)),
        (500, cc(38, 50)),
        (3_000, channel(status::NOTE_ON, 64, 100)),
        (4_100, cc(1, 90)),
        (5_000, Message::SystemExclusive(dump)),
        (6_200, channel(status::PITCH_BEND, 0, 70)),
        (7_000, cc(64, 127)),
        (7_500, channel(status::NOTE_OFF, 60, 0)),
        (9_000, cc(112, 1)),
        (9_000, channel(status::NOTE_ON, 67, 100)),
        (12_000, cc(64, 0)),
    ]
}

// Verifies S53-46 and S53-19: a restatement written at a tick changes
// nothing that is heard.
#[test]
fn s53_46_a_restatement_is_inaudible() {
    let dump = edit_buffer_dump(&with(plain(), parameter::RESONANCE, 80));
    let events = tune(&dump[1..]);
    let length = 16_000;
    let without = played(&events, length, length);
    for at in [1_000, 4_500, 6_000, 8_000, 10_000, 13_000] {
        // The part as the server keeps it at `at`, from the events before.
        let image = program_dump(0, 0, &plain()).unwrap();
        let mut tracker = Tracker::new(Variant::Synth53);
        assert_eq!(tracker.start(&Banks::new(&[&image])), Outcome::Applied);
        for (_, message) in events.iter().filter(|(time, _)| *time < at) {
            tracker.take(message, &Banks::none());
        }
        let mut restatement: Vec<(Vec<u8>, Option<ChannelMessage>)> = Vec::new();
        tracker.restate(0, &mut |message| match message {
            Message::Channel(channel) => restatement.push((Vec::new(), Some(channel))),
            Message::SystemExclusive(bytes) => restatement.push((bytes.to_vec(), None)),
            Message::RealTime(byte) => panic!("no real-time message here: {byte:#04x}"),
        });
        let mut with_it: Vec<(usize, Message<'_>)> =
            events.iter().filter(|(time, _)| *time < at).map(|(time, message)| (*time, *message)).collect();
        for (bytes, channel) in &restatement {
            with_it.push((at, channel.map_or(Message::SystemExclusive(bytes), Message::Channel)));
        }
        with_it.extend(events.iter().filter(|(time, _)| *time >= at).map(|(time, message)| (*time, *message)));
        assert!(played(&with_it, length, length) == without, "a restatement at {at}");
    }
}
