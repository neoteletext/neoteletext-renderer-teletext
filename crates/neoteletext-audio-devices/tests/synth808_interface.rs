//! synth808's interface module held against the instrument (DEC-7774 item
//! 6; DEC-7154 item 4, the pattern synth303 set;
//! `neoteletext-common/docs/audio/midi-architecture.md` MIDI-9, MIDI-84 to
//! MIDI-102): which messages it takes, every channel alike, a patch as its
//! control changes, and a lost block.

// Without the feature there is no instrument to hold the interface to.
#![cfg(feature = "synth808")]
#![allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    reason = "a test reports a failure by panicking, on data it built to a known size"
)]

use neoteletext_audio_devices::midi::common::Selected;
use neoteletext_audio_devices::midi::{
    Banks, ChannelMessage, Instrument, Message, Outcome, RPN_PITCH_BEND_SENSITIVITY, controller, status,
};
use neoteletext_audio_devices::synth808::Synth808;
use neoteletext_audio_devices::synth808::interface::{
    CONTROLLERS, MOST_BANK_IMAGE_BYTES, PATCH_BYTES, Patch, accepts, build_bank, drum_of_key,
};
use neoteletext_audio_devices::synth808::midi::Midi;

/// The samples rendered after a message to hear what it changed: 20 ms.
const HEARD: usize = 960;
/// The samples rendered after a refused message: 5 ms, in which a drum
/// it struck would be heard.
const SHORT: usize = 240;
/// The samples of a phrase: half a second.
const PHRASE: usize = 24_000;
/// The keys of the drum map (DEC-7774 item 6).
const MAPPED: [u8; 25] =
    [35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 56, 57, 59, 62, 63, 64, 70, 75];

fn on(channel: u8, kind: u8, data1: u8, data2: u8) -> Message<'static> {
    Message::Channel(ChannelMessage::new(kind, channel, data1, data2))
}

fn first(kind: u8, data1: u8, data2: u8) -> Message<'static> {
    on(0, kind, data1, data2)
}

fn cc(number: u8, value: u8) -> Message<'static> {
    first(status::CONTROL_CHANGE, number, value)
}

/// Patches unlike the default and each other in every byte.
fn bright() -> Patch {
    Patch::from_bytes(&(0..PATCH_BYTES).map(|place| (place as u8 * 5 + 3) % 128).collect::<Vec<_>>()).unwrap()
}

fn image(patches: &[Patch]) -> Vec<u8> {
    let mut out = [0; MOST_BANK_IMAGE_BYTES];
    let length = build_bank(patches, &mut out).unwrap();
    out[..length].to_vec()
}

fn started(banks: &Banks<'_>) -> Midi {
    let mut midi = Midi::new(Synth808::new());
    assert_eq!(midi.start(banks), Outcome::Applied);
    midi
}

fn render(midi: &mut Midi, length: usize) -> Vec<i16> {
    let mut out = vec![0; length];
    midi.render(&mut out);
    out
}

/// Where an instrument stands: its panel, its controller 7, and the
/// common layer's channel state (the bend, its range, controller 7, the
/// pedal and the parameter selected).
fn stands(midi: &Midi) -> (Patch, u8, u16, u16, u8, bool, Selected) {
    let state = midi.common().channel(0);
    (
        *midi.synth808().patch(),
        midi.synth808().volume(),
        state.bend,
        state.bend_range_cents,
        state.volume,
        state.sustain,
        state.selected,
    )
}

// --- accepts against the instrument --------------------------------------

/// Every channel message of every kind with data bytes that reach each
/// key, controller and program and bytes above 127; every controller at
/// three values; every key on and off, plain and accented.
fn every_message() -> Vec<Message<'static>> {
    let mut messages = Vec::new();
    for kind in (0..=0xF0_u8).step_by(0x10) {
        for (data1, data2) in [(0, 0), (36, 100), (60, 100), (127, 127), (128, 0), (0, 128), (36, 128)] {
            messages.push(on(3, kind, data1, data2));
        }
    }
    for number in 0..=127 {
        for value in [0, 64, 127] {
            messages.push(cc(number, value));
        }
    }
    for key in 0..=127 {
        for velocity in [0, 1, 99, 100, 127] {
            messages.push(first(status::NOTE_ON, key, velocity));
        }
        messages.push(first(status::NOTE_OFF, key, 64));
    }
    messages
}

fn is_data_entry(message: &Message<'_>) -> bool {
    let Message::Channel(message) = message else { return false };
    message.kind() == status::CONTROL_CHANGE
        && matches!(
            message.data1,
            controller::DATA_ENTRY
                | controller::DATA_ENTRY_FINE
                | controller::DATA_INCREMENT
                | controller::DATA_DECREMENT
        )
}

fn ready(banks: &Banks<'_>, before: &[Message<'_>]) -> Midi {
    let mut midi = started(banks);
    for message in before {
        assert_eq!(midi.midi(message, banks), Outcome::Applied, "{message:?}");
    }
    midi
}

// Verifies DEC-7774 item 6 for synth808: the interface's check,
// `accepts`, agrees with the instrument for every status,
// every controller and every key, mapped and unmapped: what it refuses
// the instrument passes over and is changed by in nothing heard, and what
// it takes the instrument applies. The controllers taken are the 22
// knobs and those of the common layer, exactly; the keys taken are the
// drum map's 25, on and off.
// synth808.md S808-1.
#[test]
fn dec_7774_accepts_agrees_with_the_instrument_for_every_status_controller_and_key() {
    let bank = image(&[Patch::DEFAULT; 128]);
    let banks = Banks::new(&[&bank]);
    let bend_range_selected = [cc(controller::RPN_COARSE, 0), cc(controller::RPN_FINE, 0)];
    let (mut controllers, mut keys) = (Vec::new(), Vec::new());
    for message in every_message() {
        let before: &[Message<'_>] = if is_data_entry(&message) { &bend_range_selected } else { &[] };
        let mut midi = ready(&banks, before);
        let mut reference = ready(&banks, before);
        let outcome = midi.midi(&message, &banks);
        let accepted = accepts(&message);
        assert_eq!(
            outcome == Outcome::Applied,
            accepted,
            "{message:?}: accepts {accepted}, the instrument {outcome:?}"
        );
        let Message::Channel(channel) = message else { unreachable!() };
        if accepted {
            match channel.kind() {
                status::CONTROL_CHANGE => controllers.push(channel.data1),
                status::NOTE_ON | status::NOTE_OFF => keys.push(channel.data1),
                _ => {}
            }
        } else {
            assert_eq!(outcome, Outcome::PassedOver, "{message:?}");
            assert_eq!(stands(&midi), stands(&reference), "{message:?} changed the instrument");
            assert_eq!(midi.synth808().sounding(), 0, "{message:?} struck a drum");
            assert_eq!(render(&mut midi, SHORT), render(&mut reference, SHORT), "{message:?} changed the sound");
        }
    }
    controllers.sort_unstable();
    controllers.dedup();
    let mut named: Vec<u8> = CONTROLLERS.to_vec();
    named.extend([6, 7, 38, 64, 96, 97, 98, 99, 100, 101, 120, 121, 123, 124, 125, 126, 127]);
    named.sort_unstable();
    assert_eq!(controllers, named);
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys, MAPPED.to_vec());
    assert!(MAPPED.iter().all(|&key| drum_of_key(key).is_some()));
    // System exclusive is never taken.
    for bytes in [&[0x7D, 0x01, 0xF7][..], &[0x41, 0x10, 0x00, 0xF7], &[]] {
        let message = Message::SystemExclusive(bytes);
        assert!(!accepts(&message));
        assert_eq!(started(&banks).midi(&message, &banks), Outcome::PassedOver);
    }
}

// Verifies MIDI-90 as synth808 takes it: a data entry, increment or
// decrement with no parameter, a non-registered parameter or a registered
// parameter other than 0 selected is passed over and leaves the range.
// synth808.md S808-6.
#[test]
fn dec_7774_a_data_entry_to_no_bend_range_is_passed_over() {
    let banks = Banks::none();
    let selections: [&[Message<'_>]; 3] = [
        &[],
        &[cc(controller::NRPN_COARSE, 0), cc(controller::NRPN_FINE, 0)],
        &[cc(controller::RPN_COARSE, 0), cc(controller::RPN_FINE, 1)],
    ];
    for selection in selections {
        for number in [
            controller::DATA_ENTRY,
            controller::DATA_ENTRY_FINE,
            controller::DATA_INCREMENT,
            controller::DATA_DECREMENT,
        ] {
            let mut midi = ready(&banks, selection);
            let before = stands(&midi);
            assert_eq!(midi.midi(&cc(number, 5), &banks), Outcome::PassedOver, "{selection:?} then {number}");
            assert_eq!(stands(&midi), before);
        }
    }
}

// --- every channel is the one instrument -----------------------------------

fn phrase(channel: u8) -> Vec<(usize, Message<'static>)> {
    let at = |kind, data1, data2| on(channel, kind, data1, data2);
    let control = |number, value| at(status::CONTROL_CHANGE, number, value);
    vec![
        (0, at(status::PROGRAM_CHANGE, 1, 0)),
        (0, at(status::NOTE_ON, 36, 90)),
        (900, control(CONTROLLERS[1], 30)),
        (1_500, at(status::NOTE_ON, 38, 120)),
        (2_400, at(status::NOTE_OFF, 36, 0)),
        (2_600, at(status::PITCH_BEND, 0, 80)),
        (3_500, control(controller::VOLUME, 90)),
        (3_600, at(status::NOTE_ON, 46, 100)),
        (4_800, at(status::NOTE_ON, 42, 30)),
        (6_000, control(CONTROLLERS[19], 127)),
        (7_500, at(status::NOTE_ON, 64, 1)),
        (9_000, at(status::NOTE_ON, 41, 127)),
    ]
}

fn played(events: &[(usize, Message<'_>)], banks: &Banks<'_>) -> Vec<i16> {
    let mut midi = started(banks);
    let mut out = Vec::new();
    for (at, message) in events {
        out.extend(render(&mut midi, at - out.len()));
        midi.midi(message, banks);
    }
    out.extend(render(&mut midi, PHRASE - out.len()));
    out
}

// Verifies DEC-7774 item 6 ("the family takes notes on its own channel as
// the other families do"): the same phrase on each of the sixteen
// channels gives the same samples.
// synth808.md S808-2.
#[test]
fn dec_7774_every_channel_plays_the_one_instrument() {
    let bank = image(&[Patch::DEFAULT, bright()]);
    let banks = Banks::new(&[&bank]);
    let heard = played(&phrase(0), &banks);
    assert!(heard.iter().any(|&sample| sample != 0));
    for channel in 1..16 {
        assert_eq!(played(&phrase(channel), &banks), heard, "channel {}", channel + 1);
    }
}

// --- a lost block -----------------------------------------------------------

// Verifies MIDI-102 as synth808 takes it: lost input lifts the pedal and
// clears the parameter selection, and leaves the panel, the bend, its
// range and controller 7; the voices ring on, as a struck drum does.
// synth808.md S808-20.
#[test]
fn dec_7774_a_lost_block_lifts_the_pedal_and_clears_the_selection_and_the_drums_ring_on() {
    let bank = image(&[Patch::DEFAULT, bright()]);
    let banks = Banks::new(&[&bank]);
    let mut midi = ready(
        &banks,
        &[
            first(status::PROGRAM_CHANGE, 1, 0),
            cc(CONTROLLERS[1], 40),
            cc(7, 60),
            cc(101, 0),
            cc(100, 0),
            cc(6, 5),
            first(status::PITCH_BEND, 0, 90),
            cc(64, 127),
            first(status::NOTE_ON, 46, 127),
        ],
    );
    render(&mut midi, HEARD);
    let before = stands(&midi);
    let mut uninterrupted = midi.clone();
    assert!(before.5 && midi.synth808().sounding() > 0);
    assert_eq!(before.6, Selected::Registered(RPN_PITCH_BEND_SENSITIVITY));
    midi.lost();
    let after = stands(&midi);
    assert!(!after.5, "the pedal is lifted");
    assert_eq!(after.6, Selected::None, "no parameter is selected");
    assert_eq!((after.0, after.1, after.2, after.3, after.4), (before.0, before.1, before.2, before.3, before.4));
    assert_eq!(after.3, 500);
    // The open hat rings on exactly as it would have.
    assert_eq!(render(&mut midi, HEARD), render(&mut uninterrupted, HEARD));
    assert_eq!(midi.midi(&cc(6, 2), &banks), Outcome::PassedOver);
}
