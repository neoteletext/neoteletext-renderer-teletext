//! synth303's interface module as the server uses it, held against the
//! instrument the receiver plays (`neoteletext-common/docs/audio/synth303.md`,
//! cited as "S303-n"; DEC-7154): which messages it takes, every channel
//! alike, the two velocity bands, a patch as its control changes, the bank,
//! the tracker's restatement and a lost block.

// Without the feature there is no instrument to hold the interface to.
#![cfg(feature = "synth303")]
#![allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    reason = "a test reports a failure by panicking, on data it built to a known size"
)]

use neoteletext_audio_instruments::midi::common::{ChannelState, Selected};

use neoteletext_audio_instruments::midi::{Banks, ChannelMessage, Instrument, Message, Outcome, status};

use neoteletext_audio_instruments::synth303::Synth303;

use neoteletext_audio_instruments::synth303::interface::{
    Base, CONTROLLERS, MOST_BANK_IMAGE_BYTES, PATCH_BYTES, Patch, Tracker, Waveform, accepts, build_bank,
    patch_messages,
};

use neoteletext_audio_instruments::synth303::law::ACCENT_VELOCITY;

use neoteletext_audio_instruments::synth303::midi::Midi;

/// The first velocity of an accented note (S303-3).
const ACCENTED_FROM: u8 = 100;

const _: () = assert!(ACCENT_VELOCITY == ACCENTED_FROM);

/// The most patches a bank holds, and the bytes of each (S303-21).
const MOST_PATCHES: usize = 128;

const _: () = assert!(MOST_BANK_IMAGE_BYTES == MOST_PATCHES * PATCH_BYTES);

/// A message on `channel`.
fn on(channel: u8, kind: u8, data1: u8, data2: u8) -> Message<'static> {
    Message::Channel(ChannelMessage::new(kind, channel, data1, data2))
}

/// A message on channel 1.
fn first(kind: u8, data1: u8, data2: u8) -> Message<'static> {
    on(0, kind, data1, data2)
}

fn cc(number: u8, value: u8) -> Message<'static> {
    first(status::CONTROL_CHANGE, number, value)
}

/// A patch unlike the default in every byte.
fn bright() -> Patch {
    Patch {
        tuning: 70,
        cutoff: 100,
        resonance: 110,
        env_mod: 90,
        decay: 30,
        accent: 120,
        waveform: Waveform::Square,
        volume: 100,
    }
}

/// A patch unlike both the default and [`bright`] in every byte.
fn dark() -> Patch {
    Patch {
        tuning: 60,
        cutoff: 20,
        resonance: 10,
        env_mod: 5,
        decay: 127,
        accent: 0,
        waveform: Waveform::Sawtooth,
        volume: 80,
    }
}

/// A bank image of `patches`.
fn image(patches: &[Patch]) -> Vec<u8> {
    let mut out = [0; MOST_BANK_IMAGE_BYTES];
    let length = build_bank(patches, &mut out).unwrap();
    out[..length].to_vec()
}

/// The receiver's instrument, started with `banks`.
fn started(banks: &Banks<'_>) -> Midi {
    let mut midi = Midi::new(Synth303::new());
    assert_eq!(midi.start(banks), Outcome::Applied);
    midi
}

/// What of the common layer's channel synth303 acts on: the pedal, the
/// slide switch, the bend, its range, controller 7 and the parameter
/// selected. The rest it keeps for no purpose of synth303's (channel
/// pressure, the bytes of a parameter number not selected).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Common {
    sustain: bool,
    portamento: bool,
    bend: u16,
    bend_range_cents: u16,
    volume: u8,
    selected: Selected,
}

impl From<&ChannelState> for Common {
    fn from(state: &ChannelState) -> Self {
        Self {
            sustain: state.sustain,
            portamento: state.portamento,
            bend: state.bend,
            bend_range_cents: state.bend_range_cents,
            volume: state.volume,
            selected: state.selected,
        }
    }
}

/// Where an instrument stands: its panel, its bend, its pedal, its slide
/// switch, its controller 7, and what synth303 acts on of the common
/// layer's channel.
fn stands(midi: &Midi) -> (Patch, u16, bool, bool, u8, Common) {
    let synth303 = midi.synth303();
    (
        *synth303.patch(),
        synth303.pitch_bend(),
        synth303.pedal(),
        synth303.slide(),
        synth303.volume(),
        Common::from(midi.common().channel(0)),
    )
}

// --- S303-22: the restatement -------------------------------------------

/// One step of what the server writes: a message, or an inline patch.
#[derive(Clone, Copy, Debug)]
enum Step {
    Send(Message<'static>),
    Inline(Patch),
}

/// The restatement of `tracker`, gathered.
fn restatement(tracker: &Tracker) -> Vec<ChannelMessage> {
    let mut out = Vec::new();
    tracker.restate(&mut |message| match message {
        Message::Channel(message) => out.push(message),
        Message::SystemExclusive(_) => panic!("synth303 restates no system exclusive message"),
        Message::RealTime(byte) => panic!("no real-time message here: {byte:#04x}"),
    });
    out
}

/// Gives `steps` to an instrument and to a tracker, then the tracker's
/// restatement to a fresh instrument, and answers both instruments and the
/// restatement.
fn restated(steps: &[Step], banks: &Banks<'_>) -> (Midi, Midi, Vec<ChannelMessage>) {
    let mut source = started(banks);
    let mut tracker = Tracker::new();
    for step in steps {
        match step {
            Step::Send(message) => {
                assert!(accepts(message), "{message:?}");
                source.midi(message, banks);
                tracker.take(message);
            }
            Step::Inline(patch) => {
                for message in patch_messages(patch, 0) {
                    source.midi(&message, banks);
                }
                tracker.inline_patch(patch);
            }
        }
    }
    let messages = restatement(&tracker);
    let mut fresh = started(banks);
    for message in &messages {
        assert_ne!(fresh.midi(&Message::Channel(*message), banks), Outcome::PassedOver, "{message:?}");
    }
    (source, fresh, messages)
}

// Verifies S303-22: a fresh instrument given a tracker's restatement
// stands where the instrument given the tracker's messages stands: after
// a program change, an inline patch, moved controls, a bend range, a
// parameter selection, a bend, controller 7, the pedal and the slide
// switch, each alone and all together, on any channel.
#[test]
fn s303_22_the_restatement_brings_a_fresh_instrument_to_where_the_tracker_stands() {
    let image = image(&[Patch::DEFAULT, bright(), dark()]);
    let banks = Banks::new(&[&image]);
    let send = |kind, data1, data2| Step::Send(on(5, kind, data1, data2));
    let control = |number, value| send(status::CONTROL_CHANGE, number, value);
    let program = send(status::PROGRAM_CHANGE, 2, 0);
    let moved = [control(CONTROLLERS[1], 33), control(CONTROLLERS[6], 100), control(CONTROLLERS[7], 3)];
    let range = [control(101, 0), control(100, 0), control(6, 7), control(38, 50)];
    let scenarios: Vec<(&str, Vec<Step>)> = vec![
        ("a program change", vec![program]),
        ("an inline patch", vec![Step::Inline(bright())]),
        ("controls moved", moved.to_vec()),
        ("controls moved after a program change", [&[program][..], &moved].concat()),
        ("controls moved after an inline patch", [&[Step::Inline(dark())][..], &moved].concat()),
        ("a program change after moved controls", [&moved[..], &[program]].concat()),
        ("a bend range", range.to_vec()),
        ("a bend range, then a non-registered parameter", [&range[..], &[control(99, 1), control(98, 2)]].concat()),
        ("a bend range, then none selected", [&range[..], &[control(101, 127), control(100, 127)]].concat()),
        ("a registered parameter selected", vec![control(101, 0), control(100, 3)]),
        ("a non-registered parameter selected", vec![control(99, 4), control(98, 9)]),
        ("a bend", vec![send(status::PITCH_BEND, 5, 100)]),
        ("controller 7", vec![control(7, 40)]),
        ("the pedal", vec![control(64, 100)]),
        ("the slide switch", vec![control(65, 64)]),
        (
            "the pedal and the slide switch up again",
            vec![control(64, 127), control(65, 127), control(64, 0), control(65, 0)],
        ),
    ];
    let mut everything = Vec::new();
    for (name, steps) in &scenarios {
        everything.extend_from_slice(steps);
        let (source, fresh, messages) = restated(steps, &banks);
        assert_eq!(stands(&fresh), stands(&source), "{name}: restated as {messages:?}");
        assert!(messages.iter().all(|message| message.channel() == 0), "{name}: on channel 1");
    }
    let (source, fresh, _) = restated(&everything, &banks);
    assert_eq!(stands(&fresh), stands(&source), "everything");
    // A fresh tracker restates nothing.
    assert_eq!(restatement(&Tracker::new()), []);
    assert_eq!(Tracker::new().base(), Base::Start);
}

// Verifies S303-22's order and form: the program change, the controls
// moved in the patch's order, the bend range's sequence, the selection,
// then the bend, controller 7, the pedal and the slide switch.
#[test]
fn s303_22_the_restatement_is_written_in_its_order() {
    let mut tracker = Tracker::new();
    let messages = [
        cc(65, 70),
        cc(64, 64),
        cc(7, 50),
        first(status::PITCH_BEND, 1, 2),
        cc(99, 3),
        cc(98, 4),
        cc(101, 0),
        cc(100, 0),
        cc(6, 3),
        cc(38, 25),
        cc(99, 3),
        cc(98, 4),
        cc(CONTROLLERS[7], 9),
        cc(CONTROLLERS[6], 64),
        cc(CONTROLLERS[0], 1),
        first(status::PROGRAM_CHANGE, 7, 0),
        cc(CONTROLLERS[5], 11),
        cc(CONTROLLERS[6], 90),
        cc(CONTROLLERS[2], 12),
    ];
    for message in &messages {
        tracker.take(message);
    }
    let expected: Vec<ChannelMessage> = [
        first(status::PROGRAM_CHANGE, 7, 0),
        cc(CONTROLLERS[2], 12),
        cc(CONTROLLERS[5], 11),
        cc(CONTROLLERS[6], 127),
        cc(101, 0),
        cc(100, 0),
        cc(6, 3),
        cc(38, 25),
        // The non-registered parameter 3 × 128 + 4, coarse then fine.
        cc(99, 3),
        cc(98, 4),
        first(status::PITCH_BEND, 1, 2),
        cc(7, 50),
        cc(64, 127),
        cc(65, 127),
    ]
    .iter()
    .map(|message| match message {
        Message::Channel(message) => *message,
        Message::SystemExclusive(_) => unreachable!(),
        Message::RealTime(byte) => panic!("no real-time message here: {byte:#04x}"),
    })
    .collect();
    assert_eq!(restatement(&tracker), expected);
    assert_eq!(tracker.base(), Base::Program(7));
    assert_eq!((tracker.moved(0), tracker.moved(6), tracker.moved(7), tracker.moved(8)), (None, Some(1), None, None));
}
