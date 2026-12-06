//! synth7's adopted interface (`neoteletext-common/docs/audio/synth7.md`):
//! the voice parameters, the three system exclusive messages, the function
//! parameters, the controllers, program changes from two banks, the
//! tracker's restatement and the timing of a note. Each test names the
//! requirement it verifies.
#![cfg(feature = "synth7")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "a test"
)]

use neoteletext_audio_instruments::midi::block::BlockWriter;

use neoteletext_audio_instruments::midi::{
    Banks, ChannelMessage, Instrument, MOST_BLOCK_BYTES, Message, Outcome, play_block, status,
};

use neoteletext_audio_instruments::synth7::functions::number;

use neoteletext_audio_instruments::synth7::interface::{Tracker, build_bank, pack_patch};

use neoteletext_audio_instruments::synth7::midi::Midi;

use neoteletext_audio_instruments::synth7::patch::{PARAMETER_MAX, VOICE_PARAMETERS};

use neoteletext_audio_instruments::synth7::sysex::{Parameter, ParameterChange, parameter_change};

use neoteletext_audio_instruments::synth7::{Patch, VoiceParams};

/// A voice whose 155 parameters are each a different value in range, the
/// name "HAND BUILT".
fn distinct() -> Patch {
    let mut values = [0_u8; VOICE_PARAMETERS];
    for (number, value) in values.iter_mut().enumerate() {
        *value = ((number * 7 + 3) % (usize::from(PARAMETER_MAX[number]) + 1)) as u8;
    }
    values[145..155].copy_from_slice(b"HAND BUILT");
    Patch::from_parameters(&values).unwrap()
}

/// The default voice with algorithm 16, whose one carrier is operator 1:
/// a sine at a single carrier's full level.
fn sine(change: impl FnOnce(&mut VoiceParams)) -> Patch {
    let mut params = *Patch::DEFAULT.params();
    params.algorithm = 15;
    change(&mut params);
    Patch::new(params).unwrap()
}

fn after_start(message: &[u8]) -> &[u8] {
    &message[1..]
}

fn channel(kind: u8, channel: u8, data1: u8, data2: u8) -> Message<'static> {
    Message::Channel(ChannelMessage::new(kind, channel, data1, data2))
}

fn render(midi: &mut Midi, samples: usize) -> Vec<i16> {
    let mut out = vec![0_i16; samples];
    midi.render(&mut out);
    out
}

fn give(midi: &mut Midi, message: &Message<'_>, banks: &Banks<'_>) -> Outcome {
    midi.midi(message, banks)
}

fn started(banks: &Banks<'_>) -> Midi {
    let mut midi = Midi::new();
    midi.start(banks);
    midi
}

/// Plays the restatement of every part of `tracker` into a fresh synth7.
fn restated(tracker: &Tracker, banks: &Banks<'_>) -> (Midi, usize) {
    let mut midi = started(banks);
    let mut bytes = 0;
    for part in 0..16 {
        let mut buffer = [0_u8; MOST_BLOCK_BYTES];
        let mut writer = BlockWriter::new(&mut buffer);
        tracker.restate(part, &mut |message| writer.push(0, &message).unwrap());
        bytes = bytes.max(writer.bytes().len());
        let block = writer.bytes().to_vec();
        play_block(&mut midi, &block, banks, &mut []);
    }
    (midi, bytes)
}

#[test]
fn s7_49_a_restatement_brings_a_fresh_synth7_to_the_state() {
    let first: Vec<Patch> = (0..4).map(|index| sine(|voice| voice.transpose = 20 + index)).collect();
    let bank = build_bank(&first).unwrap();
    let images = [bank.as_slice()];
    let banks = Banks::new(&images);
    let mut tracker = Tracker::new(&banks);
    let mut heard = started(&banks);
    let dump = pack_patch(&distinct(), 1);
    let function = |parameter, value, channel| {
        parameter_change(ParameterChange { channel, parameter: Parameter::Function(parameter), value }).unwrap()
    };
    let voice = |parameter, value, channel| {
        parameter_change(ParameterChange { channel, parameter: Parameter::Voice(parameter), value }).unwrap()
    };
    let sysex: Vec<Vec<u8>> = vec![
        dump.to_vec(),
        voice(3, 11, 1).to_vec(),
        voice(155, 0b10_1010, 1).to_vec(),
        function(number::MONO_POLY, 1, 2).to_vec(),
        function(number::PITCH_BEND_RANGE, 9, 2).to_vec(),
        function(number::AFTER_TOUCH_ASSIGN, 5, 2).to_vec(),
        voice(16, 50, 3).to_vec(),
    ];
    let mut messages: Vec<Message<'_>> = vec![
        channel(status::PROGRAM_CHANGE, 0, 2, 0),
        channel(status::PROGRAM_CHANGE, 3, 1, 0),
        channel(status::CONTROL_CHANGE, 2, 1, 33),
        channel(status::CONTROL_CHANGE, 2, 2, 44),
        channel(status::CONTROL_CHANGE, 2, 4, 55),
        channel(status::CONTROL_CHANGE, 2, 7, 66),
        channel(status::CONTROL_CHANGE, 2, 64, 127),
        channel(status::CONTROL_CHANGE, 2, 65, 0),
        channel(status::CONTROL_CHANGE, 2, 5, 100),
        channel(status::CHANNEL_PRESSURE, 2, 77, 0),
        channel(status::PITCH_BEND, 2, 5, 90),
    ];
    messages.extend(sysex.iter().map(|bytes| Message::SystemExclusive(after_start(bytes))));
    for message in &messages {
        tracker.take(message, &banks);
        give(&mut heard, message, &banks);
    }
    let (joined, longest) = restated(&tracker, &banks);
    assert!(longest <= 332, "a part's restatement is {longest} bytes");
    for part in 0..16 {
        assert_eq!(joined.rack().voice(part), heard.rack().voice(part), "voice of part {part}");
        // A part whose voice was edited is restated by a dump in place of
        // its program change (S7-49 item 4 (a)), which carries no program
        // number: parts 1 and 3.
        if part != 1 && part != 3 {
            assert_eq!(joined.rack().program(part), heard.rack().program(part), "program of part {part}");
        }
        assert_eq!(joined.rack().functions(part), heard.rack().functions(part), "functions of part {part}");
        assert_eq!(joined.rack().performance(part), heard.rack().performance(part), "performance of part {part}");
        assert_eq!(joined.rack().bend_and_sustain(part), heard.rack().bend_and_sustain(part), "bend of part {part}");
        assert_eq!(joined.rack().portamento_switch(part), heard.rack().portamento_switch(part), "65 of part {part}");
        assert_eq!(joined.common().channel(part).volume, heard.common().channel(part).volume, "7 of part {part}");
    }
    // The order of S7-49 item 4 on part 2: the program change, the three
    // function parameters in ascending order, then bend, pressure and the
    // controllers.
    let mut order = Vec::new();
    tracker.restate(2, &mut |message| {
        order.push(match message {
            Message::Channel(message) => (message.status, message.data1),
            Message::SystemExclusive(bytes) => (0xF0, bytes[3]),
            Message::RealTime(byte) => panic!("a restatement holds no real-time message: {byte:#04x}"),
        });
    });
    assert_eq!(
        order,
        [
            (0xC2, 0),
            (0xF0, 64),
            (0xF0, 65),
            (0xF0, 69),
            (0xF0, 77),
            (0xE2, 5),
            (0xD2, 77),
            (0xB2, 1),
            (0xB2, 2),
            (0xB2, 4),
            (0xB2, 7),
            (0xB2, 64),
            (0xB2, 65)
        ]
    );
}

/// MIDI-97: a restatement played into a synth7 that holds its state
/// changes no sample.
#[test]
fn s7_49_a_restatement_is_inaudible_to_a_synth7_that_has_the_state() {
    let bank = build_bank(&[sine(|voice| voice.lfo_pitch_mod_depth = 40), sine(|voice| voice.transpose = 30)]).unwrap();
    let images = [bank.as_slice()];
    let banks = Banks::new(&images);
    let mut tracker = Tracker::new(&banks);
    let mut with = started(&banks);
    let edit = parameter_change(ParameterChange { channel: 0, parameter: Parameter::Voice(16), value: 80 }).unwrap();
    let setup = [
        channel(status::PROGRAM_CHANGE, 0, 1, 0),
        Message::SystemExclusive(after_start(&edit)),
        channel(status::CONTROL_CHANGE, 0, 1, 50),
        channel(status::NOTE_ON, 0, 64, 100),
    ];
    for message in &setup {
        tracker.take(message, &banks);
        give(&mut with, message, &banks);
    }
    let mut without = with.clone();
    render(&mut with, 1000);
    render(&mut without, 1000);
    let mut buffer = [0_u8; MOST_BLOCK_BYTES];
    let mut writer = BlockWriter::new(&mut buffer);
    tracker.restate(0, &mut |message| writer.push(0, &message).unwrap());
    let block = writer.bytes().to_vec();
    let mut a = vec![0_i16; 960];
    let mut b = vec![0_i16; 960];
    play_block(&mut with, &block, &banks, &mut a);
    play_block(&mut without, &[], &banks, &mut b);
    assert_eq!(a, b);
    a.resize(48_000, 0);
    b.resize(48_000, 0);
    with.render(&mut a);
    without.render(&mut b);
    assert_eq!(a, b);
}
