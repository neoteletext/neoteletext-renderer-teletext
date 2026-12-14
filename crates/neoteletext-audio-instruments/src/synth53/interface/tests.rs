//! The restatement of synth53's tracker (S53-46).

#![allow(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    reason = "test code: a panic is a failed test"
)]

use std::vec::Vec;

use super::*;
use crate::midi::status;

fn cc(number: u8, value: u8) -> Message<'static> {
    Message::Channel(ChannelMessage::new(status::CONTROL_CHANGE, 0, number, value))
}

fn program_change(number: u8) -> Message<'static> {
    Message::Channel(ChannelMessage::new(status::PROGRAM_CHANGE, 0, number, 0))
}

fn distinct(seed: u16) -> Program {
    let mut program = Program::default_for(Variant::synth53);
    let top = u16::from(KNOB_TOP) + 1;
    program.set(parameter::CUTOFF, (seed % top) as u8);
    program.set(parameter::OSC_A_FREQUENCY, (seed / top) as u8);
    program
}

fn bank(group: u8, count: u8) -> Vec<u8> {
    let programs: Vec<Program> = (0..count).map(|number| distinct(u16::from(group) * 40 + u16::from(number))).collect();
    let mut image = std::vec![0; programs.len() * PROGRAM_DUMP_BYTES];
    assert_eq!(build_bank(group, &programs, &mut image), Ok(image.len()));
    image
}

fn ten_banks() -> Vec<Vec<u8>> {
    (0..GROUPS).rev().map(|group| bank(group, GROUP_PROGRAMS)).collect()
}

/// into one that has been elsewhere, and checks the three agree.
fn restated(messages: &[Message<'_>], banks: &Banks<'_>) {
    let mut part = Tracker::new(Variant::synth53);
    part.start(banks);
    for message in messages {
        part.take(message, banks);
    }
    let mut writes: Vec<(Vec<u8>, Option<ChannelMessage>)> = Vec::new();
    part.restate(0, &mut |message| match message {
        Message::Channel(channel) => writes.push((Vec::new(), Some(channel))),
        Message::SystemExclusive(bytes) => writes.push((bytes.to_vec(), None)),
        Message::RealTime(_) => {}
    });
    let total: usize = writes.iter().map(|(bytes, channel)| if channel.is_some() { 3 } else { bytes.len() + 2 }).sum();
    assert!(total <= 200, "{total} bytes");
    // A part that went elsewhere in what a restatement carries, then lost
    // its input.
    let mut stray = Tracker::new(Variant::synth53);
    stray.start(banks);
    for message in [cc(32, 9), program_change(5), cc(73, 9), cc(64, 127)] {
        stray.take(&message, banks);
    }
    stray.lost();
    let mut fresh = Tracker::new(Variant::synth53);
    fresh.start(banks);
    for mut fresh in [fresh, stray] {
        for (bytes, channel) in &writes {
            let message = channel.map_or(Message::SystemExclusive(bytes), Message::Channel);
            fresh.take(&message, banks);
        }
        assert_eq!(fresh.part().program(), part.part().program());
        assert_eq!(fresh.part().group(), part.part().group());
        assert_eq!(fresh.part().bend_range_cents(), part.part().bend_range_cents());
        assert_eq!(fresh.part().bend(), part.part().bend());
        assert_eq!(fresh.part().volume(), part.part().volume());
        assert_eq!(fresh.part().modulation(), part.part().modulation());
        assert_eq!(fresh.part().sustain(), part.part().sustain());
        assert_eq!(fresh.part().brightness(), part.part().brightness());
    }
}

// Verifies S53-46: the restatement brings a fresh part, and one that has
// been elsewhere, to the same edit buffer, group and controllers.
#[test]
fn s53_46_the_restatement_restores_the_part() {
    let images = ten_banks();
    let slices: Vec<&[u8]> = images.iter().map(Vec::as_slice).collect();
    let banks = Banks::new(&slices);
    restated(&[], &banks);
    restated(&[cc(32, 4), program_change(7)], &banks);
    // The group moved after the program change: the dump stands for it.
    restated(&[cc(32, 4), program_change(7), cc(32, 6)], &banks);
    let mut moved = std::vec![cc(32, 2), program_change(12)];
    for number in [3, 9, 21, 22, 26, 27, 28, 29, 30, 31] {
        moved.push(cc(number, 64));
    }
    moved.extend([
        cc(101, 0),
        cc(100, 0),
        cc(6, 9),
        cc(38, 50),
        Message::Channel(ChannelMessage::new(status::PITCH_BEND, 3, 1, 100)),
        cc(7, 50),
        cc(1, 20),
        cc(64, 127),
        cc(74, 12),
    ]);
    restated(&moved, &banks);
    let dump = edit_buffer_dump(&distinct(77));
    restated(&[Message::SystemExclusive(&dump[1..])], &banks);
}
