//! The engine's part of the timing clock, start, continue and stop for the
//! arpeggiators (MIDI-8, MIDI-23, MIDI-93 as amended on 6 December 2026 by
//! DEC-7910; TODO-7932; `script-api.md` gap M5) and of the pressures a
//! rule or a script sends a local sound (RULE-21 as amended by DEC-7904
//! item 8; gap M1).
// The arpeggiators are synth8's and synth60's; the other families show
// that the messages change nothing elsewhere.
#![cfg(all(
    feature = "synth6581",
    feature = "synth7",
    feature = "synth106",
    feature = "synthd",
    feature = "synth53",
    feature = "synth8",
    feature = "synth80",
    feature = "synth303",
    feature = "synth808",
    feature = "interface"
))]
#![allow(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test reports a failure by panicking, on data it built to a known size"
)]

use neoteletext_audio_instruments::local::Local;
use neoteletext_audio_instruments::midi::block::BlockWriter;
use neoteletext_audio_instruments::midi::{
    Banks, ChannelMessage, Instrument, MOST_BLOCK_BYTES, Message, Outcome, family, play_block, status,
};
use neoteletext_audio_instruments::synth8::interface as synth8;
use neoteletext_audio_instruments::synth106::interface as synth106;
use neoteletext_audio_instruments::watch::accepts;

/// The samples of one block (MIDI-5).
const BLOCK: usize = 960;
/// The four real-time messages a block carries (MIDI-8).
const CARRIED: [u8; 4] = [status::TIMING_CLOCK, status::START, status::CONTINUE, status::STOP];
/// A controller's value that sets a switch on (S8-21, S106-24).
const ON: u8 = 127;

fn control(number: u8, value: u8) -> Message<'static> {
    Message::Channel(ChannelMessage::new(status::CONTROL_CHANGE, 0, number, value))
}

fn note_on(key: u8) -> Message<'static> {
    Message::Channel(ChannelMessage::new(status::NOTE_ON, 0, key, 100))
}

/// A block holding `messages`, each at its tick.
fn block(messages: &[(u8, Message<'_>)]) -> Vec<u8> {
    let mut buffer = [0_u8; MOST_BLOCK_BYTES];
    let mut writer = BlockWriter::new(&mut buffer);
    for (time, message) in messages {
        writer.push(*time, message).unwrap();
    }
    writer.bytes().to_vec()
}

/// What `code`'s local sound renders of `blocks`, with what each block's
/// reading counted: events given and events passed over.
fn played(code: u8, variant: u8, blocks: &[Vec<u8>]) -> (Vec<i16>, Vec<(u32, u32)>) {
    let banks = Banks::none();
    let mut local = Local::new(code, variant, 0, 60).unwrap();
    local.start_with(&banks, &[]);
    let mut samples = Vec::new();
    let mut counts = Vec::new();
    for each in blocks {
        let mut out = [0_i16; BLOCK];
        let found = play_block(&mut local, each, &banks, &mut out);
        counts.push((found.events, found.passed_over));
        samples.extend_from_slice(&out);
    }
    (samples, counts)
}

/// A chord held on an arpeggio that steps on MIDI's clock, then `clocks`
/// blocks of a start and a timing clock every 5 ticks (0.5 ms), or the
/// same blocks with the real-time events left out.
fn arpeggio_blocks(on: &[Message<'static>], with_clocks: bool) -> Vec<Vec<u8>> {
    let mut first: Vec<(u8, Message<'static>)> = on.iter().map(|message| (0, *message)).collect();
    first.extend([note_on(60), note_on(64), note_on(67)].map(|message| (0, message)));
    let mut blocks = vec![block(&first)];
    for index in 0..20 {
        let mut events = Vec::new();
        if with_clocks {
            if index == 0 {
                events.push((0, Message::RealTime(status::START)));
            }
            events.extend((0..40).map(|step| (step * 5, Message::RealTime(status::TIMING_CLOCK))));
        }
        blocks.push(block(&events));
    }
    blocks
}

// Verifies MIDI-23 as amended (TODO-7932): the same block of real-time
// events reaches a synth8 and a synth60 sound, which act on it, and in a
// sound of another family is counted with identical samples.
#[test]
fn midi_23_real_time_events_reach_the_arpeggiators_alone() {
    // synth8: the arpeggio on (S8-32, controller 113) stepping each
    // sixteenth of MIDI's clock (controller 117 at the top of its four).
    let synth8_on = [control(synth8::ARPEGGIO, ON), control(synth8::ARPEGGIO_CLOCK, ON)];
    // synth60: its arpeggio on (S106-42, controller 102), on MIDI's clock
    // (controller 106 at the top of its band).
    let synth60_on = [control(synth106::arpeggio::ON, ON), control(synth106::arpeggio::CLOCK, ON)];
    for (name, code, variant, on) in
        [("synth8", family::synth8, 0, &synth8_on[..]), ("synth60", family::synth106, 1, &synth60_on[..])]
    {
        let (clocked, counts) = played(code, variant, &arpeggio_blocks(on, true));
        let (still, _) = played(code, variant, &arpeggio_blocks(on, false));
        assert_eq!(counts[1], (41, 0), "{name}: every real-time event given, none passed over");
        assert_ne!(clocked, still, "{name}: the clock steps the arpeggio");
    }
    // synth303 and synth106 take none of the four: each is counted as
    // passed over, and the samples are those of the blocks without them.
    for (name, code, variant) in [("synth303", family::synth303, 0), ("synth106", family::synth106, 0)] {
        let (clocked, counts) = played(code, variant, &arpeggio_blocks(&[], true));
        let (still, _) = played(code, variant, &arpeggio_blocks(&[], false));
        assert_eq!(counts[1], (41, 41), "{name}");
        assert_eq!(clocked, still, "{name}");
    }
}

// Verifies MIDI-8 and MIDI-16 as amended: the server's check of a
// family (`watch::accepts`, SRV-24) takes the four for synth8 and synth60
// and refuses them for every other family, and refuses every other
// real-time message for all.
#[test]
fn midi_8_only_synth8_and_synth60_take_the_clock() {
    let kinds = [
        (family::synth6581, 0),
        (family::synth7, 0),
        (family::synth106, 0),
        (family::synth106, 1),
        (family::synthd, 0),
        (family::synth53, 0),
        (family::synth8, 0),
        (family::synth80, 0),
        (family::synth303, 0),
        (family::synth808, 0),
        (family::tapeecho, 0),
        (family::hallreverb, 0),
        (family::bandvocoder, 0),
        (family::graphicequaliser, 0),
    ];
    for (code, variant) in kinds {
        let arpeggiator = code == family::synth8 || (code == family::synth106 && variant == 1);
        for byte in CARRIED {
            assert_eq!(accepts(code, variant, &Message::RealTime(byte)), arpeggiator, "{code} {variant} {byte:#04x}");
        }
        assert!(!accepts(code, variant, &Message::RealTime(0xFE)), "{code} {variant}");
    }
}

// Verifies gap M5 of script-api.md section 3.5.13: a script's real-time
// message reaches a local sound as a block's does, and a byte a block never
// carries is passed over.
#[test]
fn a_local_sound_takes_the_four_real_time_messages() {
    let banks = Banks::none();
    let mut synth8 = Local::new(family::synth8, 0, 0, 60).unwrap();
    let mut synth303 = Local::new(family::synth303, 0, 0, 60).unwrap();
    for byte in CARRIED {
        assert_eq!(synth8.real_time(byte, &banks), Outcome::Applied, "{byte:#04x}");
        assert_eq!(synth303.real_time(byte, &banks), Outcome::PassedOver, "{byte:#04x}");
    }
    for byte in [0xF9, 0xFD, 0xFE, 0xFF, 0x90, 0x00] {
        assert_eq!(synth8.real_time(byte, &banks), Outcome::PassedOver, "{byte:#04x}");
    }
}

/// synth8's restatement, as messages with a real-time message as its byte.
fn synth8_restatement(tracker: &synth8::Tracker) -> Vec<Message<'static>> {
    let mut out = Vec::new();
    tracker.restate(&mut |message| {
        out.push(match message {
            Message::Channel(channel) => Message::Channel(channel),
            Message::RealTime(byte) => Message::RealTime(byte),
            Message::SystemExclusive(_) => panic!("synth8 restates no system exclusive message"),
        });
    });
    out
}

// Verifies S8-29 (e) and MIDI-93 as amended: synth8's restatement carries
// controllers 111 to 117 where each has moved from its value before any
// message (111 and 112 from the OBJECT's), in ascending order among the
// performance controls, and a stop where the last of start, continue and
// stop was stop; never a clock or a start.
#[test]
fn s8_29_the_restatement_carries_the_live_settings_and_a_stop() {
    // The OBJECT's key mode split at key 48: neither is restated unmoved.
    let mut tracker = synth8::Tracker::with_keys(2, 48);
    assert!(
        !synth8_restatement(&tracker)
            .iter()
            .any(|message| { matches!(message, Message::Channel(channel) if channel.data1 == synth8::KEY_MODE) })
    );
    for message in [
        control(synth8::SPLIT_POINT, 50),
        control(synth8::ARPEGGIO_RANGE, 100),
        control(synth8::ARPEGGIO, ON),
        control(118, ON),
        Message::RealTime(status::START),
        Message::RealTime(status::TIMING_CLOCK),
        Message::RealTime(status::STOP),
    ] {
        tracker.take(&message);
    }
    let restated = synth8_restatement(&tracker);
    let upper: Vec<(u8, u8)> = restated
        .iter()
        .filter_map(|message| match message {
            Message::Channel(channel) if channel.kind() == status::CONTROL_CHANGE && channel.channel() == 0 => {
                Some((channel.data1, channel.data2))
            }
            _ => None,
        })
        .collect();
    assert_eq!(upper, [(synth8::SPLIT_POINT, 50), (synth8::ARPEGGIO, ON), (synth8::ARPEGGIO_RANGE, 100), (118, 127)]);
    let real_time: Vec<usize> =
        (0..restated.len()).filter(|&at| matches!(restated[at], Message::RealTime(_))).collect();
    assert_eq!(real_time.len(), 1);
    assert_eq!(restated[real_time[0]], Message::RealTime(status::STOP));
    // The stop is after the upper half's controls, before the lower half's
    // program change.
    let lower = restated
        .iter()
        .position(|message| matches!(message, Message::Channel(channel) if channel.channel() == 1))
        .unwrap();
    assert_eq!(real_time[0], lower - 1);
    // A continue after the stop: no stop is restated.
    tracker.take(&Message::RealTime(status::CONTINUE));
    assert!(!synth8_restatement(&tracker).iter().any(|message| matches!(message, Message::RealTime(_))));
}

/// The restatement of a synth106-family tracker, channel messages and
/// real-time messages alone.
fn synth106_restatement(tracker: &synth106::Tracker) -> Vec<Message<'static>> {
    let mut out = Vec::new();
    tracker.restate(0, &mut |message| match message {
        Message::Channel(channel) => out.push(Message::Channel(channel)),
        Message::RealTime(byte) => out.push(Message::RealTime(byte)),
        Message::SystemExclusive(_) => {}
    });
    out
}

// Verifies S106-40 item 5 as amended: synth106 restates controllers 5 and
// 65 where they have moved, in ascending order; synth60 its arpeggio's
// controllers 102 to 106 and, after them, a stop where the last of start,
// continue and stop was stop; no clock and no start.
#[test]
fn s106_40_the_restatement_carries_the_live_settings_and_a_stop() {
    let banks = Banks::none();
    let mut synth106 = synth106::Tracker::new(synth106::Model::synth106);
    assert_eq!(synth106.start(&banks), Outcome::Applied);
    for message in [control(65, ON), control(5, 90)] {
        synth106.take(&message, &banks);
    }
    let restated = synth106_restatement(&synth106);
    assert_eq!(&restated[restated.len() - 2..], [control(5, 90), control(65, 64)]);

    let mut synth60 = synth106::Tracker::new(synth106::Model::synth60);
    assert_eq!(synth60.start(&banks), Outcome::Applied);
    let untouched = synth106_restatement(&synth60);
    for message in [
        control(synth106::arpeggio::RATE, 20),
        control(synth106::arpeggio::ON, ON),
        Message::RealTime(status::START),
        Message::RealTime(status::TIMING_CLOCK),
        Message::RealTime(status::STOP),
    ] {
        synth60.take(&message, &banks);
    }
    let restated = synth106_restatement(&synth60);
    assert_eq!(restated[..untouched.len()], untouched[..]);
    assert_eq!(
        restated[untouched.len()..],
        [control(synth106::arpeggio::ON, 64), control(synth106::arpeggio::RATE, 20), Message::RealTime(status::STOP)]
    );
    synth60.take(&Message::RealTime(status::START), &banks);
    assert!(!synth106_restatement(&synth60).iter().any(|message| matches!(message, Message::RealTime(_))));
}

// Verifies RULE-21 as amended by DEC-7904 item 8 (gap M1): a rule's key
// pressure and channel pressure reach a local sound; synth80 takes both
// (S80-5, S80-6; what each does to the sound is its patch's, which
// the devices' own tests hear), and a family with no pressure counts both as
// ignored, its samples unchanged.
#[test]
fn rule_21_the_pressures_reach_a_local_sound() {
    let banks = Banks::none();
    let render = |code: u8, pressures: &[(u8, u8, u8)]| -> (Vec<i16>, Vec<Outcome>) {
        let mut local = Local::new(code, 0, 0, 60).unwrap();
        local.start_with(&banks, &[]);
        local.channel_message(status::NOTE_ON, 60, 100, &banks);
        let mut pcm = vec![0_i16; BLOCK];
        local.render(&mut pcm);
        let outcomes =
            pressures.iter().map(|&(kind, data1, data2)| local.channel_message(kind, data1, data2, &banks)).collect();
        let mut rest = vec![0_i16; 20 * BLOCK];
        local.render(&mut rest);
        pcm.extend(rest);
        (pcm, outcomes)
    };
    let pressures = [(status::KEY_PRESSURE, 60, 127), (status::CHANNEL_PRESSURE, 127, 0)];
    for (kind, data1, data2) in pressures {
        let (pressed, outcomes) = render(family::synth80, &[(kind, data1, data2)]);
        assert_eq!(outcomes, [Outcome::Applied], "{kind:#04x}");
        assert_eq!(pressed.len(), 21 * BLOCK);
    }
    let (pressed, outcomes) = render(family::synth303, &pressures);
    assert_eq!(outcomes, [Outcome::PassedOver; 2]);
    assert_eq!(pressed, render(family::synth303, &[]).0);
}

// Verifies DEC-7888 (gap M6): a local sound gives its family's voices and
// takes the host's limit on them.
#[test]
fn dec_7888_a_local_sound_gives_its_voices() {
    let synth106 = Local::new(family::synth106, 0, 0, 60).unwrap();
    let synth8 = Local::new(family::synth8, 0, 0, 60).unwrap();
    assert_eq!(synth106.polyphony(), 6);
    assert_eq!(synth8.polyphony(), 8);
}

// Verifies gap M7 (DEC-7904 item 13; `script-api.md`'s
// `MOST_MESSAGE_BYTES`): synth7's largest message is its 32-voice dump of
// 4,104 bytes, every other family's 256; the dump is taken as a bank, and a
// dump whose frame is broken, or another family's message, is not.
#[test]
fn m7_synth7_takes_its_32_voice_dump_as_a_bank() {
    use neoteletext_audio_instruments::synth7::interface::{Patch, build_bank};
    use neoteletext_audio_instruments::watch::{bank_message, most_message_bytes};
    assert_eq!(most_message_bytes(family::synth7), 4_104);
    for code in [family::synth6581, family::synth106, family::synthd, family::synth53, family::synth8, family::synth80]
    {
        assert_eq!(most_message_bytes(code), 256, "{code}");
    }
    let dump = build_bank(&[Patch::default(); 32]).unwrap();
    assert_eq!(dump.len(), 4_104);
    assert!(bank_message(family::synth7, &dump));
    assert!(!bank_message(family::synth80, &dump));
    let mut broken = dump;
    broken[4_102] ^= 0x01;
    assert!(!bank_message(family::synth7, &broken), "a checksum that does not match");
    assert!(!bank_message(family::synth7, &dump[..4_103]));
}
