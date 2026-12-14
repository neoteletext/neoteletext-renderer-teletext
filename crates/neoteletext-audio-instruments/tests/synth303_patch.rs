//! synth303's patch and its receiver: the eight bytes of the panel read
//! and written back, every way bytes can be no patch, each controller
//! moving its own byte, the bank, program changes and the default patch
//! where a bank's bytes are none (DEC-7018, TODO-7019).

// Without the feature there is nothing here to test.
#![cfg(feature = "synth303")]
#![allow(
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "a test"
)]

#[path = "synth303_support.rs"]
mod support;

use neoteletext_audio_instruments::midi::{Banks, ChannelMessage, Instrument, Message, Outcome, status};

use neoteletext_audio_instruments::synth303::midi::Midi;

use neoteletext_audio_instruments::synth303::patch::{CONTROLLERS, byte};

use neoteletext_audio_instruments::synth303::synth303;

/// A channel message on channel 0.
fn message(kind: u8, data1: u8, data2: u8) -> Message<'static> {
    Message::Channel(ChannelMessage::new(kind, 0, data1, data2))
}

#[test]
fn the_receivers_controllers_move_the_panel_and_system_exclusive_is_passed_over() {
    let banks = Banks::none();
    let mut midi = Midi::new(synth303::new());
    for (place, &number) in CONTROLLERS.iter().enumerate() {
        let value = if place == byte::WAVEFORM { 127 } else { 5 + place as u8 };
        assert_eq!(midi.midi(&message(status::CONTROL_CHANGE, number, value), &banks), Outcome::Applied);
    }
    assert_eq!(midi.synth303().patch().to_bytes(), [5, 6, 7, 8, 9, 10, 1, 12]);
    assert_eq!(midi.midi(&message(status::CONTROL_CHANGE, 3, 9), &banks), Outcome::PassedOver);
    assert_eq!(midi.midi(&Message::SystemExclusive(&[0x7d, 1, 2]), &banks), Outcome::PassedOver);
    assert_eq!(midi.midi(&message(status::CHANNEL_PRESSURE, 100, 0), &banks), Outcome::PassedOver);
}
