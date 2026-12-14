//! synthd as the receiver plays it: the adopted controller map (SD-22) and
//! NeoTeletext's own, the common layer, the bank and the restatement
//! (`synthd.md`, SD-1 to SD-28; `server.md`, SRV-24, SRV-68 and SRV-69).

// Without the feature there is nothing here to test.
#![cfg(feature = "synthd")]
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::missing_panics_doc,
    reason = "a test"
)]

#[path = "synthd_support.rs"]
mod support;

use neoteletext_audio_instruments::midi::{Banks, ChannelMessage, Instrument, Message, Outcome, status};

use neoteletext_audio_instruments::synthd::interface::{self, DEFAULT_PATCH, Tracker, byte};

use neoteletext_audio_instruments::synthd::midi::Midi;

use neoteletext_audio_instruments::synthd::synthd;

/// A control change on channel 0.
fn cc(number: u8, value: u8) -> Message<'static> {
    Message::Channel(ChannelMessage::new(status::CONTROL_CHANGE, 0, number, value))
}

/// A channel message of `kind` on channel 0.
fn message(kind: u8, data1: u8, data2: u8) -> Message<'static> {
    Message::Channel(ChannelMessage::new(kind, 0, data1, data2))
}

/// A synthd behind its front end, its oscillators not drifting.
fn fresh() -> Midi {
    let mut synthd = synthd::new();
    synthd.set_drift(0);
    Midi::new(synthd)
}

fn render(midi: &mut Midi, samples: usize) -> Vec<i16> {
    let mut out = vec![0i16; samples];
    midi.render(&mut out);
    out
}

/// A bank of `count` patches, patch k with its GLIDE coarse byte k and its
/// CUTOFF FREQUENCY's coarse byte 127 − k.
fn bank(count: usize) -> Vec<u8> {
    let mut image = Vec::new();
    for program in 0..count {
        let mut values = DEFAULT_PATCH;
        values[byte::GLIDE] = program as u8;
        values[byte::CUTOFF_FREQUENCY] = 127 - program as u8;
        image.extend(values);
    }
    image
}

/// The events of SD-28's verification: a program change, an inline patch's
/// worth of panel changes, a bend range and a bend, the wheel, the volume
/// and the pedal.
fn performance() -> Vec<Message<'static>> {
    let mut messages = vec![message(status::PROGRAM_CHANGE, 1, 0)];
    for (number, value) in
        [(19, 30), (51, 9), (21, 70), (89, 50), (90, 3), (104, 90), (110, 127), (74, 64), (103, 0), (37, 20)]
    {
        messages.push(cc(number, value));
    }
    for (number, value) in [(101, 0), (100, 0), (6, 12), (38, 30)] {
        messages.push(cc(number, value));
    }
    messages.push(message(status::PITCH_BEND, 5, 90));
    messages.extend([cc(7, 90), cc(1, 50), cc(33, 7), cc(64, 127)]);
    messages
}

/// A channel message, kept beyond the call that gave it.
fn owned(message: Message<'_>) -> Message<'static> {
    match message {
        Message::Channel(message) => Message::Channel(message),
        Message::SystemExclusive(_) => panic!("synthd writes no system exclusive"),
        Message::RealTime(byte) => panic!("no real-time message here: {byte:#04x}"),
    }
}

fn restatement(tracker: &Tracker) -> Vec<Message<'static>> {
    let mut out = Vec::new();
    tracker.restate(&mut |message| out.push(owned(message)));
    out
}

#[test]
fn sd_28_the_restatement_brings_a_fresh_synthd_to_the_same_state() {
    let image = bank(4);
    let banks = Banks::new(&[&image]);
    let mut midi = fresh();
    let mut tracker = Tracker::new(&banks);
    midi.start(&banks);
    for message in performance() {
        midi.midi(&message, &banks);
        tracker.take(&message, &banks);
    }
    assert_eq!(tracker.values(), midi.synthd().values());
    let restated = restatement(&tracker);
    let mut joined = fresh();
    joined.start(&banks);
    for message in &restated {
        assert_eq!(joined.midi(message, &banks), Outcome::Applied, "{message:?}");
    }
    let state = |midi: &Midi| {
        let synthd = midi.synthd();
        (
            *synthd.values(),
            synthd.modulation_wheel(),
            synthd.pitch_bend(),
            synthd.volume(),
            synthd.pedal(),
            midi.common().channel(0).bend_range_cents,
            midi.common().channel(0).selected,
        )
    };
    let mut expected = state(&midi);
    // The restatement leaves no parameter selected.
    expected.6 = neoteletext_audio_instruments::midi::common::Selected::None;
    assert_eq!(state(&joined), expected);
    // In order: the program change, the panel by number, the range and
    // the null number, bend, volume, the wheel 1 then 33, the pedal.
    let kinds: Vec<(u8, u8)> = restated
        .iter()
        .map(|message| match message {
            Message::Channel(message) => (message.kind(), message.data1),
            Message::SystemExclusive(_) => (0, 0),
            Message::RealTime(byte) => panic!("no real-time message here: {byte:#04x}"),
        })
        .collect();
    assert_eq!(kinds[0], (status::PROGRAM_CHANGE, 1));
    let tail = &kinds[kinds.len() - 11..];
    let control = status::CONTROL_CHANGE;
    assert_eq!(
        tail,
        [
            (control, 101),
            (control, 100),
            (control, 6),
            (control, 38),
            (control, 101),
            (control, 100),
            (status::PITCH_BEND, 5),
            (control, 7),
            (control, 1),
            (control, 33),
            (control, 64)
        ]
    );
    let panel: Vec<u8> = kinds[1..kinds.len() - 11].iter().map(|&(_, number)| number).collect();
    assert_eq!(panel, [5, 37, 19, 51, 21, 53, 74, 89, 90, 103, 104, 110]);

    // A reset that turned the GLIDE switch off is restated as 65 at 0.
    let mut values = DEFAULT_PATCH;
    values[byte::GLIDE_SWITCH] = 127;
    let image = values.to_vec();
    let banks = Banks::new(&[&image]);
    let mut tracker = Tracker::new(&banks);
    tracker.take(&cc(121, 0), &banks);
    let restated = restatement(&tracker);
    assert_eq!(restated, [cc(65, 0)]);

    // An inline patch of 60 control changes stands for the program change.
    let mut tracker = Tracker::new(&banks);
    tracker.take(&message(status::PROGRAM_CHANGE, 0, 0), &banks);
    let mut inline = Vec::new();
    interface::control_changes(&DEFAULT_PATCH, 0, &mut |message| inline.push(owned(message)));
    for message in &inline {
        tracker.take(message, &banks);
    }
    assert_eq!(restatement(&tracker), inline);
    // A fresh sound restates nothing.
    assert_eq!(restatement(&Tracker::new(&banks)), []);
}

#[test]
fn sd_28_midi_97_a_restatement_of_the_state_held_changes_no_sample() {
    let image = bank(4);
    let banks = Banks::new(&[&image]);
    let play = |restate: bool| {
        let mut midi = fresh();
        let mut tracker = Tracker::new(&banks);
        midi.start(&banks);
        let mut out = Vec::new();
        let mut events = performance();
        events.insert(5, message(status::NOTE_ON, 52, 100));
        events.push(message(status::NOTE_ON, 45, 100));
        for message in events {
            midi.midi(&message, &banks);
            tracker.take(&message, &banks);
            // A registered parameter's sequence is written whole at one
            // tick (MIDI-37), so no restatement falls inside it.
            let inside = matches!(message, Message::Channel(m) if m.kind() == status::CONTROL_CHANGE && [101, 100, 6].contains(&m.data1));
            if restate && !inside {
                for message in restatement(&tracker) {
                    midi.midi(&message, &banks);
                }
            }
            out.extend(render(&mut midi, 960));
        }
        out
    };
    assert_eq!(play(true), play(false));
}
