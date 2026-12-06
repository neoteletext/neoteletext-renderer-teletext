//! synth8's adopted interface as a player plays it
//! (`neoteletext-common/docs/audio/synth8.md`, cited "S8-n"): the messages
//! it takes and on which channels, the panel's controllers, program change
//! from the bank, the common behaviours, the bend depth by controller 41
//! and by registered parameter number 0, and a lost block.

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

use neoteletext_audio_devices::midi::{Banks, ChannelMessage, Instrument, Message, Outcome, status};
use neoteletext_audio_devices::synth8::interface::{accepts, build_bank};
use neoteletext_audio_devices::synth8::midi::Midi;
use neoteletext_audio_devices::synth8::{KeyMode, PATCH_BYTES, Param, Patch, Synth8};
use support::{A2, CONTROL, NOTE_OFF, NOTE_ON, PITCH_BEND, cents, pitch, rms, samples, square};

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

#[test]
fn s8_1_the_messages_synth8_takes_and_no_others() {
    // Every status from 0x80 to 0xEF on every channel, with data that a
    // taken message acts on: which are taken is S8-1's list.
    let image = bank(4);
    for status_byte in 0x80..=0xefu8 {
        let mut midi = started(KeyMode::Dual, &image);
        let kind = status_byte & 0xf0;
        let channel = status_byte & 0x0f;
        let (data1, data2) = match kind {
            0xb0 => (3, 20),
            0xc0 => (1, 0),
            _ => (60, 100),
        };
        let found = send(&mut midi, &image, &message(kind, channel, data1, data2));
        let half = channel < 2;
        let wanted = match kind {
            0x80 | 0x90 | 0xe0 => Outcome::Applied,
            0xb0 | 0xc0 if half => Outcome::Applied,
            _ => Outcome::PassedOver,
        };
        assert_eq!(found, wanted, "status {status_byte:#04x}");
        assert_eq!(accepts(&message(kind, channel, data1, data2)).is_ok(), wanted == Outcome::Applied);
    }
    // System exclusive is never taken (S8-29 (c)).
    let mut midi = started(KeyMode::Whole, &image);
    assert_eq!(send(&mut midi, &image, &Message::SystemExclusive(&[0x41, 0x10, 0xf7])), Outcome::PassedOver);
    assert!(accepts(&Message::SystemExclusive(&[0x41, 0xf7])).is_err());
}

#[test]
fn s8_2_notes_on_every_channel_play_one_keyboard() {
    let image = bank(1);
    let played = |channel: u8| {
        let mut midi = started(KeyMode::Whole, &image);
        let _ = send(&mut midi, &image, &message(status::NOTE_ON, channel, A2, 100));
        play(&mut midi, 0.2)
    };
    let first = played(0);
    for channel in 1..16 {
        assert_eq!(played(channel), first, "channel {}", channel + 1);
    }
}

#[test]
fn s8_2_panel_controllers_on_channel_1_move_the_upper_half_and_on_2_the_lower() {
    let image = bank(1);
    let mut midi = started(KeyMode::Dual, &image);
    let cutoff =
        |midi: &Midi| (midi.synth().patch().get(Param::VcfCutoff), midi.synth().lower_patch().get(Param::VcfCutoff));
    assert_eq!(cutoff(&midi), (127, 127));
    assert_eq!(send(&mut midi, &image, &message(CONTROL, 0, 3, 50)), Outcome::Applied);
    assert_eq!(cutoff(&midi), (50, 127));
    assert_eq!(send(&mut midi, &image, &message(CONTROL, 1, 3, 70)), Outcome::Applied);
    assert_eq!(cutoff(&midi), (50, 70));
    assert_eq!(send(&mut midi, &image, &message(CONTROL, 2, 3, 90)), Outcome::PassedOver);
    assert_eq!(cutoff(&midi), (50, 70));
    assert_eq!(midi.synth().ignored_events(), 1);
}

#[test]
fn s8_16_each_controller_moves_exactly_its_control() {
    for (channel, upper) in [(0u8, true), (1, false)] {
        for param in Param::ALL {
            let image = bank(1);
            let mut midi = started(KeyMode::Dual, &image);
            let before = (*midi.synth().patch(), *midi.synth().lower_patch());
            let value = if before.0.get(param) == 100 { 101 } else { 100 };
            assert_eq!(
                send(&mut midi, &image, &message(CONTROL, channel, param.controller(), value)),
                Outcome::Applied
            );
            let (moved, kept) = if upper {
                (*midi.synth().patch(), *midi.synth().lower_patch())
            } else {
                (*midi.synth().lower_patch(), *midi.synth().patch())
            };
            let original = if upper { before.0 } else { before.1 };
            assert_eq!(moved, original.with(param, value), "{param:?} on channel {}", channel + 1);
            assert_eq!(kept, if upper { before.1 } else { before.0 });
        }
    }
    // Controller 63 moves VCO-2 RANGE as 62 does, in either position of
    // the NORMAL / LOW FREQ switch.
    for low in [0u8, 127] {
        let image = bank(1);
        let mut by_62 = started(KeyMode::Whole, &image);
        let mut by_63 = started(KeyMode::Whole, &image);
        for midi in [&mut by_62, &mut by_63] {
            let _ = send(midi, &image, &message(CONTROL, 0, 57, low));
        }
        let _ = send(&mut by_62, &image, &message(CONTROL, 0, 62, 90));
        let _ = send(&mut by_63, &image, &message(CONTROL, 0, 63, 90));
        assert_eq!(by_62.synth().patch(), by_63.synth().patch());
        assert_eq!(by_63.synth().patch().vco2_range(), 26);
    }
    // Every controller no requirement names is counted.
    let named = |number: u8| {
        Param::of_controller(number).is_some()
            || [
                1, 5, 6, 7, 8, 11, 38, 41, 64, 96, 97, 98, 99, 100, 101, 111, 112, 113, 114, 115, 116, 117, 118, 120,
                121, 123, 124, 125, 126, 127,
            ]
            .contains(&number)
    };
    for number in (0..=127).filter(|&number| !named(number)) {
        let image = bank(1);
        let mut midi = started(KeyMode::Whole, &image);
        assert_eq!(send(&mut midi, &image, &message(CONTROL, 0, number, 64)), Outcome::PassedOver, "{number}");
        assert_eq!(*midi.synth().patch(), *started(KeyMode::Whole, &image).synth().patch());
    }
}

#[test]
fn s8_17_no_controller_is_another_s_fine_part() {
    let image = bank(1);
    let mut midi = started(KeyMode::Whole, &image);
    let _ = send(&mut midi, &image, &message(CONTROL, 0, 3, 40));
    let _ = send(&mut midi, &image, &message(CONTROL, 0, 35, 86));
    let patch = midi.synth().patch();
    assert_eq!((patch.get(Param::VcfCutoff), patch.get(Param::LfoWave)), (40, 86));
}

#[test]
fn s8_3_velocity_changes_nothing_and_velocity_0_is_a_note_off() {
    let image = bank(1);
    let chord = |velocity: u8| {
        let mut midi = started(KeyMode::Whole, &image);
        for key in [57, 61, 64] {
            let _ = send(&mut midi, &image, &message(status::NOTE_ON, 0, key, velocity));
        }
        play(&mut midi, 0.2)
    };
    assert_eq!(chord(1), chord(64));
    assert_eq!(chord(64), chord(127));
    let released = |off: Message<'static>| {
        let mut midi = started(KeyMode::Whole, &image);
        let _ = send(&mut midi, &image, &message(status::NOTE_ON, 0, A2, 100));
        play(&mut midi, 0.1);
        let _ = send(&mut midi, &image, &off);
        play(&mut midi, 0.2)
    };
    assert_eq!(released(message(status::NOTE_ON, 0, A2, 0)), released(message(status::NOTE_OFF, 0, A2, 64)));
}

#[test]
fn s8_12_program_change_chooses_a_patch_of_the_bank() {
    let image = bank(64);
    let mut midi = started(KeyMode::Dual, &image);
    // At the start both halves play program 0.
    assert_eq!(midi.synth().patch().get(Param::LfoRate), 0);
    for program in [0u8, 7, 8, 63] {
        assert_eq!(send(&mut midi, &image, &message(PROGRAM, 0, program, 0)), Outcome::Applied);
        assert_eq!(midi.synth().patch().get(Param::LfoRate), program);
        assert_eq!(send(&mut midi, &image, &message(PROGRAM, 1, program, 0)), Outcome::Applied);
        assert_eq!(midi.synth().lower_patch().get(Param::LfoRate), program);
    }
    // Channel 16 addresses no half.
    assert_eq!(send(&mut midi, &image, &message(PROGRAM, 15, 5, 0)), Outcome::PassedOver);
    assert_eq!(midi.synth().patch().get(Param::LfoRate), 63);
    // 64 and a program past the bank set the default and are counted.
    assert_eq!(send(&mut midi, &image, &message(PROGRAM, 0, 64, 0)), Outcome::PassedOver);
    assert_eq!(*midi.synth().patch(), Patch::DEFAULT);
    let small = bank(4);
    let mut midi = started(KeyMode::Whole, &small);
    assert_eq!(send(&mut midi, &small, &message(PROGRAM, 0, 4, 0)), Outcome::PassedOver);
    assert_eq!(*midi.synth().patch(), Patch::DEFAULT);
    // A faulty patch is refused and the default set (S8-23, MIDI-63).
    let mut faulty = bank(2);
    faulty[PATCH_BYTES + 3] = 0x80;
    let mut midi = started(KeyMode::Whole, &faulty);
    assert_eq!(send(&mut midi, &faulty, &message(PROGRAM, 0, 1, 0)), Outcome::PatchRefused);
    assert_eq!(*midi.synth().patch(), Patch::DEFAULT);
    // No bank at all: the default patch, no fault at the start.
    let mut midi = Midi::new(Synth8::new());
    assert_eq!(midi.start(&Banks::none()), Outcome::Applied);
    assert_eq!(*midi.synth().patch(), Patch::DEFAULT);
}

#[test]
fn s8_12_a_program_change_to_the_patch_playing_changes_nothing_heard() {
    let image = bank(8);
    let run = |again: bool| {
        let mut midi = started(KeyMode::Whole, &image);
        let _ = send(&mut midi, &image, &message(PROGRAM, 0, 5, 0));
        let _ = send(&mut midi, &image, &message(CONTROL, 1, 64, 127));
        let _ = send(&mut midi, &image, &message(PITCH_BEND, 0, 0, 80));
        for key in [57, 61, 64] {
            let _ = send(&mut midi, &image, &message(status::NOTE_ON, 0, key, 100));
        }
        let mut out = play(&mut midi, 0.3);
        if again {
            let _ = send(&mut midi, &image, &message(PROGRAM, 0, 5, 0));
        }
        out.extend(play(&mut midi, 0.3));
        out
    };
    assert_eq!(run(true), run(false));
}

#[test]
fn s8_13_reset_all_controllers_is_rp_015_and_leaves_what_the_list_leaves() {
    let image = bank(1);
    // Set everything the list names; reset on channel 5; then compare
    // with an instrument that had the left controls set alone.
    let set = |midi: &mut Midi, all: bool| {
        let _ = send(midi, &image, &message(CONTROL, 0, 3, 40));
        let _ = send(midi, &image, &message(CONTROL, 0, 7, 90));
        let _ = send(midi, &image, &message(CONTROL, 0, 8, 100));
        let _ = send(midi, &image, &message(CONTROL, 0, 5, 30));
        let _ = send(midi, &image, &message(CONTROL, 0, 118, 127));
        let _ = send(midi, &image, &message(CONTROL, 0, 41, 127));
        if all {
            let _ = send(midi, &image, &message(CONTROL, 0, 1, 127));
            let _ = send(midi, &image, &message(CONTROL, 0, 11, 30));
            let _ = send(midi, &image, &message(PITCH_BEND, 0, 0, 0));
            let _ = send(midi, &image, &message(CONTROL, 3, 101, 0));
            let _ = send(midi, &image, &message(CONTROL, 3, 100, 0));
        }
    };
    let mut reset = started(KeyMode::Dual, &image);
    set(&mut reset, true);
    assert_eq!(send(&mut reset, &image, &message(CONTROL, 4, 121, 0)), Outcome::Applied);
    let mut plain = started(KeyMode::Dual, &image);
    set(&mut plain, false);
    assert_eq!(reset.synth().patch(), plain.synth().patch());
    assert_eq!(reset.synth().performance(), plain.synth().performance());
    assert_eq!(reset.synth().performance().bend_vco, 1_200);
    for midi in [&mut reset, &mut plain] {
        let _ = send(midi, &image, &message(status::NOTE_ON, 0, A2, 100));
    }
    assert_eq!(play(&mut reset, 0.3), play(&mut plain, 0.3), "wheel, expression and bender put back");
    // The selection of channel 4 is none: a data entry there changes
    // nothing.
    assert_eq!(send(&mut reset, &image, &message(CONTROL, 3, 6, 2)), Outcome::PassedOver);
    assert_eq!(reset.synth().performance().bend_vco, 1_200);
    // The hold goes off and lets go what it held; keys held stay.
    let mut held = started(KeyMode::Whole, &image);
    let _ = send(&mut held, &image, &message(CONTROL, 0, 64, 127));
    let _ = send(&mut held, &image, &message(status::NOTE_ON, 0, 60, 100));
    let _ = send(&mut held, &image, &message(status::NOTE_OFF, 0, 60, 0));
    let _ = send(&mut held, &image, &message(status::NOTE_ON, 0, 67, 100));
    play(&mut held, 0.2);
    assert_eq!(held.synth().sounding_voices(), 2);
    let _ = send(&mut held, &image, &message(CONTROL, 0, 121, 0));
    play(&mut held, 0.3);
    assert_eq!(held.synth().sounding_voices(), 1);
}

#[test]
fn s8_13_all_notes_off_and_the_mode_messages_release_the_keys() {
    let image = bank(1);
    for number in [123u8, 124, 125, 126, 127] {
        let mut midi = started(KeyMode::Whole, &image);
        let _ = send(&mut midi, &image, &message(CONTROL, 0, 64, 127));
        let _ = send(&mut midi, &image, &message(status::NOTE_ON, 0, 60, 100));
        let _ = send(&mut midi, &image, &message(status::NOTE_OFF, 0, 60, 0));
        for key in [64, 67] {
            let _ = send(&mut midi, &image, &message(status::NOTE_ON, 0, key, 100));
        }
        play(&mut midi, 0.1);
        assert_eq!(send(&mut midi, &image, &message(CONTROL, 9, number, 0)), Outcome::Applied);
        play(&mut midi, 0.3);
        // As note offs: the hold holds them all, until it goes off
        // (MIDI-85).
        assert_eq!(midi.synth().sounding_voices(), 3, "controller {number}");
        let _ = send(&mut midi, &image, &message(CONTROL, 0, 64, 0));
        play(&mut midi, 0.3);
        assert_eq!(midi.synth().sounding_voices(), 0, "controller {number}");
        // Without the hold, the keys under fingers are let go.
        for key in [64, 67] {
            let _ = send(&mut midi, &image, &message(status::NOTE_ON, 0, key, 100));
        }
        play(&mut midi, 0.1);
        let _ = send(&mut midi, &image, &message(CONTROL, 9, number, 0));
        play(&mut midi, 0.3);
        assert_eq!(midi.synth().sounding_voices(), 0, "controller {number}");
        let _ = send(&mut midi, &image, &message(CONTROL, 0, 64, 127));
        let _ = send(&mut midi, &image, &message(status::NOTE_ON, 0, 60, 100));
        play(&mut midi, 0.1);
        // All sound off silences them all within 1,024 samples.
        let _ = send(&mut midi, &image, &message(CONTROL, 0, 120, 0));
        let mut out = vec![0i16; 2_048];
        midi.render(&mut out);
        assert!(out[1_024..].iter().all(|&sample| sample == 0), "controller {number}");
        assert_eq!(midi.synth().sounding_voices(), 0);
    }
}

/// The bend depth an instrument has, in cents, measured by a full bend
/// down of the square's A.
fn bent_cents(midi: &mut Midi, image: &[u8]) -> f64 {
    let _ = send(midi, image, &message(PITCH_BEND, 0, 0, 0));
    let _ = send(midi, image, &message(status::NOTE_ON, 0, A2, 100));
    let found = pitch(&play(midi, 0.8)[samples(0.2)..]);
    let _ = send(midi, image, &message(CONTROL, 0, 120, 0));
    play(midi, 0.05);
    -cents(440.0, found)
}

#[test]
fn s8_14_controller_41_sets_the_vco_bend_depth() {
    let image = bank(1);
    for (value, wanted) in [(0u8, 0u16), (64, 605), (127, 1_200)] {
        let mut midi = started(KeyMode::Whole, &image);
        let _ = send(&mut midi, &image, &message(CONTROL, 6, 41, value));
        assert_eq!(midi.synth().performance().bend_vco, wanted, "{value}");
        let found = bent_cents(&mut midi, &image);
        assert!((found - f64::from(wanted)).abs() < 2.0, "{value}: {found} cents");
    }
    // The last of controller 41 and registered parameter number 0 holds.
    let mut midi = started(KeyMode::Whole, &image);
    let _ = send(&mut midi, &image, &message(CONTROL, 0, 41, 64));
    for (number, value) in [(101u8, 0u8), (100, 0), (6, 3)] {
        let _ = send(&mut midi, &image, &message(CONTROL, 2, number, value));
    }
    assert_eq!(midi.synth().performance().bend_vco, 300);
    assert!((bent_cents(&mut midi, &image) - 300.0).abs() < 2.0);
    let _ = send(&mut midi, &image, &message(CONTROL, 0, 41, 127));
    assert_eq!(midi.synth().performance().bend_vco, 1_200);
    // Neither a program change nor reset all controllers changes it.
    let _ = send(&mut midi, &image, &message(PROGRAM, 0, 0, 0));
    let _ = send(&mut midi, &image, &message(CONTROL, 0, 121, 0));
    assert_eq!(midi.synth().performance().bend_vco, 1_200);
}

#[test]
fn s8_31_registered_parameter_number_0_sets_the_bend_range() {
    let image = bank(1);
    let mut midi = started(KeyMode::Whole, &image);
    let select = |midi: &mut Midi, coarse: u8, fine: u8| {
        let _ = send(midi, &image, &message(CONTROL, 0, 101, coarse));
        let _ = send(midi, &image, &message(CONTROL, 0, 100, fine));
    };
    select(&mut midi, 0, 0);
    for (semitones, wanted) in [(1u8, 100u16), (7, 700), (24, 1_200)] {
        assert_eq!(send(&mut midi, &image, &message(CONTROL, 0, 6, semitones)), Outcome::Applied);
        assert_eq!(midi.synth().performance().bend_vco, wanted);
    }
    let _ = send(&mut midi, &image, &message(CONTROL, 0, 6, 2));
    let _ = send(&mut midi, &image, &message(CONTROL, 0, 38, 50));
    assert_eq!(midi.synth().performance().bend_vco, 250);
    assert!((bent_cents(&mut midi, &image) - 250.0).abs() < 2.0);
    // Cents above 99 are 99; increment and decrement move a cent.
    let _ = send(&mut midi, &image, &message(CONTROL, 0, 38, 120));
    assert_eq!(midi.synth().performance().bend_vco, 299);
    let _ = send(&mut midi, &image, &message(CONTROL, 0, 96, 0));
    assert_eq!(midi.synth().performance().bend_vco, 300);
    let _ = send(&mut midi, &image, &message(CONTROL, 0, 97, 0));
    let _ = send(&mut midi, &image, &message(CONTROL, 0, 97, 0));
    assert_eq!(midi.synth().performance().bend_vco, 298);
    // The null number selects none: data entry changes nothing and is
    // counted; so with a non-registered number, which synth8 has none of.
    select(&mut midi, 127, 127);
    assert_eq!(send(&mut midi, &image, &message(CONTROL, 0, 6, 5)), Outcome::PassedOver);
    let _ = send(&mut midi, &image, &message(CONTROL, 0, 99, 1));
    let _ = send(&mut midi, &image, &message(CONTROL, 0, 98, 2));
    assert_eq!(send(&mut midi, &image, &message(CONTROL, 0, 6, 5)), Outcome::PassedOver);
    assert_eq!(midi.synth().performance().bend_vco, 298);
}

#[test]
fn s8_9_expression_multiplies_the_volume_by_the_one_law() {
    let image = bank(1);
    let level = |volume: u8, expression: u8| {
        let mut midi = started(KeyMode::Whole, &image);
        let _ = send(&mut midi, &image, &message(CONTROL, 0, 7, volume));
        let _ = send(&mut midi, &image, &message(CONTROL, 0, 11, expression));
        let _ = send(&mut midi, &image, &message(status::NOTE_ON, 0, A2, 100));
        rms(&play(&mut midi, 0.4)[samples(0.1)..])
    };
    let full = level(127, 127);
    let law = |value: f64| (value * value) / (127.0 * 127.0);
    for (volume, expression) in [(64u8, 127u8), (127, 64), (64, 64)] {
        let found = level(volume, expression) / full;
        let wanted = law(f64::from(volume)) * law(f64::from(expression));
        assert!((found / wanted - 1.0).abs() < 0.01, "{volume} {expression}: {found} for {wanted}");
    }
    assert!(level(0, 127) < 1.0e-6 && level(127, 0) < 1.0e-6);
}

#[test]
fn s8_10_the_balance_does_nothing_in_whole() {
    let image = bank(1);
    let run = |balance: u8| {
        let mut midi = started(KeyMode::Whole, &image);
        let _ = send(&mut midi, &image, &message(CONTROL, 0, 8, balance));
        for key in [57, 61, 64, 69, 72] {
            let _ = send(&mut midi, &image, &message(status::NOTE_ON, 0, key, 100));
        }
        play(&mut midi, 0.2)
    };
    let centre = run(64);
    for balance in [0u8, 32, 96, 127] {
        assert_eq!(run(balance), centre, "balance {balance}");
    }
}

/// The key mode controller (S8-18 as amended, DEC-7904 item 11).
const KEY_MODE: u8 = 111;
/// The split point controller.
const SPLIT_POINT: u8 = 112;

// Verifies S8-18 as amended by DEC-7904 item 11: controller 111 sets the
// key mode by the bands of a selector of three in the order of S8-18's
// codes, and controller 112 the split point, on every channel.
#[test]
fn s8_18_controllers_111_and_112_set_the_key_mode_and_the_split_point() {
    use neoteletext_audio_devices::midi::MeterStage;
    let image = bank(1);
    let mut midi = started(KeyMode::Whole, &image);
    let bands = [
        (0, KeyMode::Whole),
        (42, KeyMode::Whole),
        (43, KeyMode::Dual),
        (85, KeyMode::Dual),
        (86, KeyMode::Split),
        (127, KeyMode::Split),
    ];
    for (value, wanted) in bands {
        for channel in [0, 1, 9, 15] {
            let change = message(CONTROL, channel, KEY_MODE, value);
            assert!(accepts(&change).is_ok());
            assert_eq!(send(&mut midi, &image, &change), Outcome::Applied, "{value} on {channel}");
            assert_eq!(midi.synth().key_mode(), wanted, "{value} on {channel}");
        }
    }
    assert_eq!(midi.synth().split(), 60);
    assert_eq!(send(&mut midi, &image, &message(CONTROL, 6, SPLIT_POINT, 70)), Outcome::Applied);
    assert_eq!(midi.synth().split(), 70);
    // Key 65, below the new point, plays the lower half alone.
    let _ = send(&mut midi, &image, &message(NOTE_ON, 0, 65, 100));
    let _ = play(&mut midi, 0.01);
    assert_eq!(midi.synth().meter(0).stage, MeterStage::Idle);
    assert_ne!(midi.synth().meter(1).stage, MeterStage::Idle);
    assert_eq!(midi.synth().live().values[..2], [127, 70], "the value sent, as a patch keeps its controllers' (S8-21)");
}

// Verifies DEC-7904 item 11: a change of the key mode or, in split, of the
// split point lets the sounding notes go as their keys' going up would;
// the key mode or the point already standing changes nothing heard.
#[test]
fn s8_18_a_change_of_key_mode_releases_the_notes_and_the_same_one_changes_nothing() {
    let image = bank(1);
    // A held key, then a message at 0.1 s, then 0.4 s more.
    let run = |messages: &[Message<'static>]| {
        let mut midi = started(KeyMode::Whole, &image);
        let _ = send(&mut midi, &image, &message(NOTE_ON, 0, A2, 100));
        let mut out = play(&mut midi, 0.1);
        for each in messages {
            let _ = send(&mut midi, &image, each);
        }
        out.extend(play(&mut midi, 0.4));
        out
    };
    let to = |value| message(CONTROL, 3, KEY_MODE, value);
    let key_up = message(NOTE_OFF, 0, A2, 0);
    // Whole to dual, and whole to split: as the key's going up.
    assert_eq!(run(&[to(43)]), run(&[key_up, to(43)]));
    assert_eq!(run(&[to(100)]), run(&[key_up, to(100)]));
    assert_ne!(run(&[to(43)]), run(&[]));
    // Whole again: nothing.
    assert_eq!(run(&[to(20)]), run(&[]));
    // In split, a new split point lets go; the same one does not; in
    // whole, a split point divides nothing and lets nothing go.
    let in_split = |messages: &[Message<'static>]| {
        let mut midi = started(KeyMode::Split, &image);
        let _ = send(&mut midi, &image, &message(NOTE_ON, 0, A2, 100));
        let mut out = play(&mut midi, 0.1);
        for each in messages {
            let _ = send(&mut midi, &image, each);
        }
        out.extend(play(&mut midi, 0.4));
        out
    };
    let point = |key| message(CONTROL, 0, SPLIT_POINT, key);
    assert_eq!(in_split(&[point(72)]), in_split(&[key_up, point(72)]));
    assert_ne!(in_split(&[point(72)]), in_split(&[]));
    assert_eq!(in_split(&[point(60)]), in_split(&[]));
    assert_eq!(run(&[point(72)]), run(&[]));
}

#[test]
fn s8_15_controller_118_switches_portamento_and_65_is_counted() {
    let image = bank(1);
    let mut midi = started(KeyMode::Whole, &image);
    assert_eq!(send(&mut midi, &image, &message(CONTROL, 0, 65, 127)), Outcome::PassedOver);
    assert_eq!(send(&mut midi, &image, &message(CONTROL, 0, 118, 127)), Outcome::Applied);
    assert_eq!(midi.synth().performance().portamento, neoteletext_audio_devices::synth8::Portamento::On);
    assert_eq!(send(&mut midi, &image, &message(CONTROL, 0, 118, 63)), Outcome::Applied);
    assert_eq!(midi.synth().performance().portamento, neoteletext_audio_devices::synth8::Portamento::Off);
}

#[test]
fn s8_26_a_lost_block_releases_every_voice_and_clears_the_selection() {
    let image = bank(1);
    let mut midi = started(KeyMode::Whole, &image);
    let _ = send(&mut midi, &image, &message(CONTROL, 0, 101, 0));
    let _ = send(&mut midi, &image, &message(CONTROL, 0, 100, 0));
    let _ = send(&mut midi, &image, &message(CONTROL, 0, 64, 127));
    let _ = send(&mut midi, &image, &message(CONTROL, 0, 3, 77));
    let _ = send(&mut midi, &image, &message(status::NOTE_ON, 0, 60, 100));
    play(&mut midi, 0.1);
    midi.lost();
    play(&mut midi, 0.3);
    assert_eq!(midi.synth().sounding_voices(), 0);
    // The panel stays; a data entry after the loss changes nothing.
    assert_eq!(midi.synth().patch().get(Param::VcfCutoff), 77);
    assert_eq!(send(&mut midi, &image, &message(CONTROL, 0, 6, 9)), Outcome::PassedOver);
    assert_eq!(midi.synth().performance().bend_vco, 200);
    // The hold is off: a key released is released.
    let _ = send(&mut midi, &image, &message(status::NOTE_ON, 0, 60, 100));
    let _ = send(&mut midi, &image, &message(status::NOTE_OFF, 0, 60, 0));
    play(&mut midi, 0.3);
    assert_eq!(midi.synth().sounding_voices(), 0);
}

#[test]
fn s8_25_panel_changes_on_both_channels_give_the_same_samples_however_rendering_is_cut() {
    let image = bank(4);
    let run = |cut: usize| {
        let mut midi = started(KeyMode::Dual, &image);
        let mut out = vec![0i16; 4_800 * 4];
        let script: [(usize, Message<'static>); 6] = [
            (0, message(status::NOTE_ON, 0, 60, 100)),
            (500, message(CONTROL, 0, 3, 90)),
            (1_000, message(CONTROL, 1, 3, 20)),
            (4_000, message(PROGRAM, 1, 2, 0)),
            (9_000, message(CONTROL, 0, 35, 64)),
            (12_000, message(status::NOTE_OFF, 0, 60, 0)),
        ];
        let mut done = 0;
        for (at, event) in script {
            let mut rendered = done;
            while rendered < at {
                let to = (rendered + cut).min(at);
                midi.render(&mut out[rendered..to]);
                rendered = to;
            }
            done = at;
            let _ = send(&mut midi, &image, &event);
        }
        let mut rendered = done;
        while rendered < out.len() {
            let to = (rendered + cut).min(out.len());
            midi.render(&mut out[rendered..to]);
            rendered = to;
        }
        out
    };
    let whole = run(4_800);
    for cut in [1, 7, 960] {
        assert_eq!(run(cut), whole, "calls of {cut}");
    }
}

#[test]
fn s8_13_messages_during_all_sound_off_wait_program_changes_among_them() {
    let image = bank(8);
    let mut midi = started(KeyMode::Whole, &image);
    let _ = send(&mut midi, &image, &message(status::NOTE_ON, 0, 60, 100));
    play(&mut midi, 0.1);
    let _ = send(&mut midi, &image, &message(CONTROL, 0, 120, 0));
    assert_eq!(send(&mut midi, &image, &message(PROGRAM, 0, 6, 0)), Outcome::Applied);
    assert_eq!(send(&mut midi, &image, &message(CONTROL, 0, 3, 99)), Outcome::Applied);
    // Not yet: the sound is still going out.
    assert_eq!(midi.synth().patch().get(Param::LfoRate), 0);
    play(&mut midi, 0.02);
    assert_eq!(midi.synth().patch().get(Param::LfoRate), 6);
    assert_eq!(midi.synth().patch().get(Param::VcfCutoff), 99);
    assert_eq!(midi.synth().patch().get(Param::Vco1Wave), square().get(Param::Vco1Wave));
    // NOTE_OFF names the constant the support defines.
    let _ = NOTE_OFF;
    let _ = NOTE_ON;
}

/// The arpeggio's controllers (DEC-7904 item 11), as their numbers.
const ARPEGGIO: u8 = 113;
const ARPEGGIO_MODE: u8 = 114;
const ARPEGGIO_RANGE: u8 = 115;
const ARPEGGIO_RATE: u8 = 116;
const ARPEGGIO_CLOCK: u8 = 117;

/// The lowest value of band `at` of a selector of four (S8-21 item 4).
fn band_of_four(at: u8) -> u8 {
    neoteletext_audio_devices::synth8::interface::canonical(at, 4)
}

/// The keys the arpeggio plays in its first `steps` steps on its own
/// clock, read at each instant it names.
fn arpeggiated(midi: &mut Midi, steps: usize) -> Vec<u8> {
    let mut keys: Vec<u8> = midi.synth().arpeggiator().sounding().into_iter().collect();
    while keys.len() < steps {
        let wait = midi.synth().arpeggiator().until().expect("the arpeggio is running");
        let before = midi.synth().arpeggiator().sounding();
        let mut out = vec![0i16; wait as usize];
        midi.render(&mut out);
        if let Some(key) = midi.synth().arpeggiator().sounding()
            && before.is_none()
        {
            keys.push(key);
        }
    }
    keys
}

/// synth8 in `key_mode` with its arpeggio set by `controls`, then on, and
/// `keys` pressed in order.
fn arpeggio(key_mode: KeyMode, controls: &[(u8, u8)], keys: &[u8]) -> (Midi, Vec<u8>) {
    let image = bank(1);
    let mut midi = started(key_mode, &image);
    for &(number, value) in controls.iter().chain(&[(ARPEGGIO, 127)]) {
        let control = message(CONTROL, 5, number, value);
        assert!(accepts(&control).is_ok());
        assert_eq!(send(&mut midi, &image, &control), Outcome::Applied);
    }
    for &key in keys {
        let _ = send(&mut midi, &image, &message(NOTE_ON, 0, key, 100));
    }
    (midi, image)
}

// Verifies DEC-7904 item 11: controllers 113 to 116 set the arpeggio,
// which plays the keys in the order they were played, eight at most, in
// each mode and over each range (owner's manual, printed pages 12 and
// 13).
#[test]
fn s8_arpeggio_plays_the_keys_in_the_order_played() {
    let (c, e, g) = (60, 64, 67);
    let cases: [(u8, u8, Vec<u8>); 5] = [
        (0, 1, vec![g, c, e, g, c, e]),
        (0, 2, vec![g, c, e, g + 12, c + 12, e + 12, g]),
        (1, 2, vec![e + 12, c + 12, g + 12, e, c, g, e + 12]),
        (2, 1, vec![g, c, e, c, g, c, e]),
        (1, 4, vec![e + 36, c + 36, g + 36, e + 24]),
    ];
    for (mode, octaves, wanted) in cases {
        let controls =
            [(ARPEGGIO_MODE, band_of_four(mode)), (ARPEGGIO_RANGE, band_of_four(octaves - 1)), (ARPEGGIO_RATE, 127)];
        let (mut midi, _) = arpeggio(KeyMode::Whole, &controls, &[g, c, e]);
        assert_eq!(arpeggiated(&mut midi, wanted.len()), wanted, "mode {mode}, range {octaves}");
    }
    // Random: only the keys held, over the range.
    let controls = [(ARPEGGIO_MODE, band_of_four(3)), (ARPEGGIO_RANGE, band_of_four(1)), (ARPEGGIO_RATE, 127)];
    let (mut midi, _) = arpeggio(KeyMode::Whole, &controls, &[c, e]);
    let found = arpeggiated(&mut midi, 60);
    for key in [c, e, c + 12, e + 12] {
        assert!(found.contains(&key), "{key}");
    }
    assert!(found.iter().all(|key| [c, e, c + 12, e + 12].contains(key)));
    // Eight keys at most: the ninth and tenth are not played.
    let keys: Vec<u8> = (40..50).collect();
    let (midi, _) = arpeggio(KeyMode::Whole, &[(ARPEGGIO_RANGE, 0)], &keys);
    assert_eq!(midi.synth().arpeggiator().keys(), &keys[..8]);
    // The default range is 4 octaves, as at the instrument's power-on.
    let (midi, _) = arpeggio(KeyMode::Whole, &[], &[c]);
    assert_eq!(midi.synth().arpeggiator().settings().octaves, 4);
}

// Verifies that in split the arpeggio takes the keys below the split
// point alone and plays them on the lower half, the upper half played by
// hand (owner's manual, printed page 13); and that its rate is its RATE
// knob's, 1 Hz at 0.
#[test]
fn s8_arpeggio_in_split_takes_the_lower_keys() {
    use neoteletext_audio_devices::midi::MeterStage;
    let controls = [(ARPEGGIO_RANGE, 0), (ARPEGGIO_RATE, 0)];
    let (mut midi, _) = arpeggio(KeyMode::Split, &controls, &[48, 72, 52]);
    assert_eq!(midi.synth().arpeggiator().keys(), [48, 52]);
    let _ = play(&mut midi, 0.25);
    assert_ne!(midi.synth().meter(0).stage, MeterStage::Idle, "the upper key sounds");
    assert_ne!(midi.synth().meter(1).stage, MeterStage::Idle, "the arpeggio sounds on the lower");
    assert_eq!(midi.synth().arpeggiator().sounding(), Some(48));
    // 1 step a second: the second key at 1 s, its first half sounding.
    let _ = play(&mut midi, 0.5);
    assert_eq!(midi.synth().arpeggiator().sounding(), None);
    let _ = play(&mut midi, 0.5);
    assert_eq!(midi.synth().arpeggiator().sounding(), Some(52));
}

// Verifies the arpeggio on the timing clock: controller 117's second band
// steps it each eighth note, 12 clocks of the 24 a quarter note (MIDI 1.0
// 4.2, printed page 30); stop halts it and lets its key go, continue goes
// on from where it stopped, start begins again.
#[test]
fn s8_arpeggio_follows_the_timing_clock() {
    let real = Message::RealTime;
    for (restart, next) in [(status::CONTINUE, 67), (status::START, 60)] {
        let (mut midi, image) =
            arpeggio(KeyMode::Whole, &[(ARPEGGIO_RANGE, 0), (ARPEGGIO_CLOCK, band_of_four(1))], &[60, 64, 67]);
        assert_eq!(midi.synth().arpeggiator().until(), None);
        let mut heard = Vec::new();
        for _ in 0..15 {
            assert_eq!(send(&mut midi, &image, &real(status::TIMING_CLOCK)), Outcome::Applied);
            heard.push(midi.synth().arpeggiator().sounding());
        }
        let wanted: Vec<Option<u8>> = [Some(60); 6].into_iter().chain([None; 6]).chain([Some(64); 3]).collect();
        assert_eq!(heard, wanted);
        assert_eq!(send(&mut midi, &image, &real(status::STOP)), Outcome::Applied);
        assert_eq!(midi.synth().arpeggiator().sounding(), None);
        let _ = send(&mut midi, &image, &real(status::TIMING_CLOCK));
        assert_eq!(midi.synth().arpeggiator().sounding(), None, "stopped");
        assert_eq!(send(&mut midi, &image, &real(restart)), Outcome::Applied);
        let mut first = None;
        for _ in 0..12 {
            let _ = send(&mut midi, &image, &real(status::TIMING_CLOCK));
            first = first.or(midi.synth().arpeggiator().sounding());
        }
        assert_eq!(first, Some(next), "{restart:#04x}");
    }
}

// Verifies the pedal with the arpeggio: it holds the arpeggio's keys after
// the fingers leave them, not the voices; turned off, the arpeggio gives
// the keys under the fingers back to the voices.
#[test]
fn s8_arpeggio_hold_and_turning_off() {
    let (mut midi, image) = arpeggio(KeyMode::Whole, &[(ARPEGGIO_RANGE, 0), (ARPEGGIO_RATE, 127)], &[]);
    let _ = send(&mut midi, &image, &message(CONTROL, 0, 64, 127));
    for key in [60, 64] {
        let _ = send(&mut midi, &image, &message(NOTE_ON, 0, key, 100));
    }
    for key in [60, 64] {
        let _ = send(&mut midi, &image, &message(NOTE_OFF, 0, key, 0));
    }
    assert_eq!(arpeggiated(&mut midi, 4), [60, 64, 60, 64]);
    let _ = send(&mut midi, &image, &message(CONTROL, 0, 64, 0));
    assert_eq!(midi.synth().arpeggiator().until(), None);
    let _ = send(&mut midi, &image, &message(NOTE_ON, 0, 67, 100));
    let _ = send(&mut midi, &image, &message(CONTROL, 0, ARPEGGIO, 0));
    assert_eq!(midi.synth().arpeggiator().sounding(), None);
    let _ = play(&mut midi, 0.5);
    assert_eq!(midi.synth().sounding_voices(), 1, "the finger's key, back with the voices");
}

// Verifies that the arpeggio off changes nothing: its controllers but
// 113, and every timing message, leave the samples as they were; the
// timing messages are taken, and no other real-time message is.
#[test]
fn s8_the_arpeggio_off_changes_nothing() {
    let image = bank(1);
    let run = |extra: bool| {
        let mut midi = started(KeyMode::Dual, &image);
        if extra {
            for (number, value) in
                [(ARPEGGIO_MODE, 127), (ARPEGGIO_RANGE, 0), (ARPEGGIO_RATE, 127), (ARPEGGIO_CLOCK, 127)]
            {
                let _ = send(&mut midi, &image, &message(CONTROL, 0, number, value));
            }
        }
        let _ = send(&mut midi, &image, &message(NOTE_ON, 0, 60, 100));
        let _ = send(&mut midi, &image, &message(NOTE_ON, 0, 64, 100));
        let mut out = play(&mut midi, 0.2);
        if extra {
            for byte in [status::START, status::TIMING_CLOCK, status::CONTINUE, status::STOP, status::TIMING_CLOCK] {
                assert_eq!(send(&mut midi, &image, &Message::RealTime(byte)), Outcome::Applied);
                assert!(accepts(&Message::RealTime(byte)).is_ok());
            }
        }
        let _ = send(&mut midi, &image, &message(NOTE_OFF, 0, 60, 0));
        out.extend(play(&mut midi, 0.3));
        out
    };
    assert_eq!(run(true), run(false));
    let mut midi = started(KeyMode::Whole, &image);
    for byte in [0xf9, 0xfd, 0xfe, 0xff] {
        assert_eq!(send(&mut midi, &image, &Message::RealTime(byte)), Outcome::PassedOver, "{byte:#04x}");
        assert!(accepts(&Message::RealTime(byte)).is_err());
    }
}

// Verifies S8-33 item 6: on the arpeggio's own clock start, continue and
// stop change nothing that is heard, wherever they fall in a step, and
// the timing clock steps nothing there.
#[test]
fn s8_33_start_continue_and_stop_on_its_own_clock_change_nothing() {
    let run = |transport: Option<u8>| {
        let (mut midi, image) =
            arpeggio(KeyMode::Whole, &[(ARPEGGIO_MODE, band_of_four(2)), (ARPEGGIO_RATE, 127)], &[60, 64, 67]);
        let mut out = Vec::new();
        for seconds in [0.013, 0.03, 0.021, 0.05, 0.1] {
            out.extend(play(&mut midi, seconds));
            if let Some(byte) = transport {
                assert_eq!(send(&mut midi, &image, &Message::RealTime(byte)), Outcome::Applied);
                assert_eq!(send(&mut midi, &image, &Message::RealTime(status::TIMING_CLOCK)), Outcome::Applied);
            }
        }
        out.extend(play(&mut midi, 0.2));
        out
    };
    let plain = run(None);
    for transport in [status::START, status::CONTINUE, status::STOP] {
        assert!(run(Some(transport)) == plain, "{transport:#04x}");
    }
}
