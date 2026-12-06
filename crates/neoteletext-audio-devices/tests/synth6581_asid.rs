//! synth6581 and synth8580 played through their adopted interface, ASID
//! (`neoteletext-common/docs/audio/synth6581-synth8580.md`, cited as
//! "S6581-n"): blocks of messages given to the family's front end at their
//! samples.

// Without synth6581's feature there is nothing here to test.
#![cfg(feature = "synth6581")]
#![allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    reason = "a test reports a failure by panicking, on data it built to a known size"
)]

use neoteletext_audio_devices::BLOCK_SAMPLES;
use neoteletext_audio_devices::midi::{Banks, ChannelMessage, Instrument, Message, Outcome, status};
use neoteletext_audio_devices::synth6581::interface::{self, FULL_UPDATE_IDS, MOST_MESSAGE_BYTES, RegisterData};
use neoteletext_audio_devices::synth6581::midi::Midi;
use neoteletext_audio_devices::synth6581::{ChipClock, ENVELOPE_3, Synth6581, Variant};

/// The ASID ID of the mode and volume register (S6581-11).
const MODE_VOLUME_ID: u8 = 21;
/// The address of the mode and volume register (S6581-27).
const MODE_VOLUME: u8 = 0x18;
/// The ASID IDs of voice 3's control register, its first and second write.
const VOICE_3_CONTROL: u8 = 24;
const VOICE_3_CONTROL_SECOND: u8 = 27;
/// Control bits (S6581-30).
const GATE: u8 = 0x01;
const SAWTOOTH: u8 = 0x20;

/// A sounding chip's opening update: voice 3 a gated sawtooth near 440 Hz
/// on the PAL clock (F = 7,493, S6581-28), attack and decay at their
/// fastest, sustain at 8 of 15, release at its fastest; voice 1 a pulse
/// through the low-pass filter; full volume.
fn opening() -> RegisterData {
    let mut values = [0_u8; FULL_UPDATE_IDS];
    let set = |values: &mut [u8; FULL_UPDATE_IDS], id: u8, value: u8| values[usize::from(id)] = value;
    set(&mut values, 0, 0x45); // voice 1 frequency
    set(&mut values, 1, 0x1D);
    set(&mut values, 3, 0x08); // voice 1 pulse width, a square
    set(&mut values, 5, 0xF0); // voice 1 sustain at the peak
    set(&mut values, 12, 0x45); // voice 3 frequency
    set(&mut values, 13, 0x1D);
    set(&mut values, 17, 0x80); // voice 3 sustain 8
    set(&mut values, 19, 0x40); // cutoff
    set(&mut values, 20, 0xF1); // resonance, voice 1 filtered
    set(&mut values, MODE_VOLUME_ID, 0x1F); // low-pass, full volume
    set(&mut values, 22, 0x41); // voice 1 pulse, gated
    set(&mut values, VOICE_3_CONTROL, SAWTOOTH | GATE);
    RegisterData::full(&values)
}

/// The bytes after `0xF0` of `data`.
fn sysex(data: &RegisterData) -> Vec<u8> {
    let mut out = [0; MOST_MESSAGE_BYTES];
    let length = data.write_midi(&mut out);
    out[1..length].to_vec()
}

/// One event of a block: the sample it lands before, and the message.
type Event<'a> = (usize, Message<'a>);

/// Plays `blocks` into a new chip of `model` on `clock`, each block
/// [`BLOCK_SAMPLES`] long and its events given at their samples, giving
/// every sample and how many of each block's messages were passed over.
fn play(model: Variant, clock: ChipClock, blocks: &[Vec<Event<'_>>]) -> (Vec<i16>, Vec<usize>) {
    let mut midi = Midi::new(model, clock);
    let banks = Banks::none();
    assert_eq!(midi.start(&banks), Outcome::Applied);
    let mut samples = Vec::new();
    let mut passed_over = Vec::new();
    for events in blocks {
        let mut out = [0_i16; BLOCK_SAMPLES];
        let mut done = 0;
        let mut passed = 0;
        for (at, message) in events {
            midi.render(&mut out[done..*at]);
            done = *at;
            if midi.midi(message, &banks) == Outcome::PassedOver {
                passed += 1;
            }
        }
        midi.render(&mut out[done..]);
        samples.extend_from_slice(&out);
        passed_over.push(passed);
    }
    (samples, passed_over)
}

/// [`play`] on synth6581 and the PAL clock.
fn play_pal(blocks: &[Vec<Event<'_>>]) -> (Vec<i16>, Vec<usize>) {
    play(Variant::Synth6581, ChipClock::Pal, blocks)
}

/// The opening update's bytes after `0xF0`.
fn opening_bytes() -> Vec<u8> {
    sysex(&opening())
}

/// The block of the opening update at sample 0, and `rest` silent blocks
/// after it.
fn opened(opening: &[u8], rest: usize) -> Vec<Vec<Event<'_>>> {
    let mut blocks = vec![vec![(0, Message::SystemExclusive(opening))]];
    blocks.extend(core::iter::repeat_n(Vec::new(), rest));
    blocks
}

/// Whether `samples` are not one constant level: the chip is sounding.
fn sounding(samples: &[i16]) -> bool {
    samples.iter().any(|&sample| sample != samples[0])
}

/// xorshift64 (Marsaglia, "Xorshift RNGs", 2003, the triple 13, 7, 17).
struct Random(u64);
impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn byte(&mut self) -> u8 {
        (self.next() >> 32) as u8
    }
}

// Verifies S6581-2, S6581-7 and S6581-26: no message but a register data
// message writes a register. A block of every other message (channel
// messages, a system exclusive message that is not ASID and every ASID
// command not taken) plays exactly as an empty block, and each is passed
// over.
#[test]
fn s6581_2_only_register_data_writes_a_register() {
    let mut others: Vec<Vec<u8>> = Vec::new();
    for command in (0..=0x7F_u8).filter(|&command| !matches!(command, 0x4C..=0x4E)) {
        others.push(vec![0x2D, command, 0xF7]);
    }
    // A further chip's register update in 0x4E's own form (S6581-20).
    let mut further = sysex(&RegisterData::full(&[0xFF; FULL_UPDATE_IDS]));
    further[1] = 0x50;
    others.push(further);
    // Not ASID: a manufacturer's message (S6581-7).
    others.push(vec![0x43, 0x10, 0x01, 0xF7]);
    let mut events: Vec<Event<'_>> = others.iter().map(|bytes| (0, Message::SystemExclusive(bytes))).collect();
    for kind in [
        status::NOTE_OFF,
        status::NOTE_ON,
        status::KEY_PRESSURE,
        status::CONTROL_CHANGE,
        status::PROGRAM_CHANGE,
        status::CHANNEL_PRESSURE,
        status::PITCH_BEND,
    ] {
        let one_byte = matches!(kind, status::PROGRAM_CHANGE | status::CHANNEL_PRESSURE);
        events.push((24, Message::Channel(ChannelMessage::new(kind, 0, 0x7F, if one_byte { 0 } else { 0x7F }))));
    }
    let count = events.len();
    let opening = opening_bytes();
    let mut with = opened(&opening, 0);
    with.push(events);
    let (heard, found) = play_pal(&with);
    let (plain, _) = play_pal(&opened(&opening, 1));
    assert!(sounding(&plain[BLOCK_SAMPLES..]));
    assert_eq!(heard, plain);
    assert_eq!(found[1], count);
}

// Verifies S6581-9: of a message of every command 0x00 to 0x7F, only 0x4E
// changes a register; 0x4C and 0x4D are not counted; every other is counted
// once.
#[test]
fn s6581_9_every_command_value() {
    let mut volume = RegisterData::empty();
    volume.set(MODE_VOLUME_ID, 0x0F);
    let register_data = sysex(&volume);
    let others: Vec<Vec<u8>> = (0..=0x7F_u8).map(|command| vec![0x2D, command, 0xF7]).collect();
    let events: Vec<Event<'_>> = (0..=0x7F_u8)
        .map(|command| {
            let bytes: &[u8] = if command == interface::command::REGISTER_DATA {
                &register_data
            } else {
                &others[usize::from(command)]
            };
            (0, Message::SystemExclusive(bytes))
        })
        .collect();
    let (heard, found) = play_pal(&[events]);
    assert_eq!(found[0], 125);
    // The one register data message set the volume: a silent synth6581
    // steps when its volume moves (S6581-34, S6581-38).
    let (silent, _) = play_pal(&[Vec::new()]);
    assert_ne!(heard, silent);
}

// Verifies S6581-8 and S6581-14: a malformed register data message is
// dropped whole and passed over, writing none of its registers; a message
// of random bytes never panics.
#[test]
fn s6581_8_malformed_messages_write_nothing() {
    let good = sysex(&opening());
    // One data byte short: the count no longer matches the mask.
    let mut short = good.clone();
    short.remove(short.len() - 2);
    let mut high = good.clone();
    high[12] = 0x80;
    let blocks = vec![vec![(0, Message::SystemExclusive(&short)), (0, Message::SystemExclusive(&high))]];
    let (heard, found) = play_pal(&blocks);
    assert_eq!(found[0], 2);
    assert!(!sounding(&heard));
    // The same message whole sounds: what was dropped would have.
    assert!(sounding(&play_pal(&opened(&good, 0)).0));
    let mut random = Random(0x6581_8580);
    for _ in 0..500 {
        let length = (random.next() % 1_005) as usize;
        let mut bytes: Vec<u8> = (0..length).map(|_| random.byte()).collect();
        // Half the messages begin with the ASID head of a register data
        // message, so the decoder itself is reached.
        if random.next().is_multiple_of(2) && bytes.len() > 2 {
            bytes[..2].copy_from_slice(&[0x2D, interface::command::REGISTER_DATA]);
        }
        let (samples, _) = play_pal(&[vec![(0, Message::SystemExclusive(&bytes))]]);
        assert_eq!(samples.len(), BLOCK_SAMPLES);
    }
}

// Verifies S6581-15: one message clearing voice 3's gate by ID 24 and
// setting it by ID 27 makes both writes, so the sustaining envelope begins
// a new attack; the two exchanged release it.
#[test]
fn s6581_15_both_control_writes_are_made() {
    let sustain = 136; // sustain 8 × 17 (S6581-31)
    let mut retrigger = RegisterData::empty();
    retrigger.set(VOICE_3_CONTROL, SAWTOOTH);
    retrigger.set(VOICE_3_CONTROL_SECOND, SAWTOOTH | GATE);
    let mut release = RegisterData::empty();
    release.set(VOICE_3_CONTROL, SAWTOOTH | GATE);
    release.set(VOICE_3_CONTROL_SECOND, SAWTOOTH);
    for (message, rises) in [(retrigger, true), (release, false)] {
        let mut midi = Midi::new(Variant::Synth6581, ChipClock::Pal);
        let banks = Banks::none();
        let mut out = [0_i16; BLOCK_SAMPLES];
        assert_eq!(midi.midi(&Message::SystemExclusive(&opening_bytes()), &banks), Outcome::Applied);
        midi.render(&mut out);
        assert_eq!(midi.chip().read(ENVELOPE_3), sustain);
        let bytes = sysex(&message);
        let _ = midi.midi(&Message::SystemExclusive(&bytes), &banks);
        midi.render(&mut out[..24]);
        let level = midi.chip().read(ENVELOPE_3);
        assert_eq!(level > sustain, rises, "level {level}");
        assert_eq!(level < sustain, !rises, "level {level}");
    }
}

// Verifies S6581-18: a sounding chip plays sample for sample the same with
// and without start and stop messages in its blocks, and neither is
// passed over.
#[test]
fn s6581_18_start_and_stop_change_nothing() {
    let start = [0x2D, 0x4C, 0xF7];
    let stop = [0x2D, 0x4D, 0xF7];
    let opening = opening_bytes();
    let mut with = opened(&opening, 0);
    with.push(vec![(0, Message::SystemExclusive(&start)), (480, Message::SystemExclusive(&stop))]);
    let (heard, found) = play_pal(&with);
    let (plain, _) = play_pal(&opened(&opening, 1));
    assert_eq!(heard, plain);
    assert_eq!(found[1], 0);
    // A start or stop with a payload is malformed (S6581-18).
    let long = [0x2D, 0x4C, 0x00, 0xF7];
    let (_, found) = play_pal(&[vec![(0, Message::SystemExclusive(&long))]]);
    assert_eq!(found[0], 1);
}

// Verifies S6581-38: the same block played as each kind differs where it
// uses the filter.
#[test]
fn s6581_38_the_two_kinds_differ() {
    let opening = opening_bytes();
    let (synth6581, _) = play(Variant::Synth6581, ChipClock::Pal, &opened(&opening, 2));
    let (synth8580, _) = play(Variant::Synth8580, ChipClock::Pal, &opened(&opening, 2));
    assert_ne!(synth6581, synth8580);
}

// Verifies S6581-39: the same blocks play otherwise on the NTSC clock.
#[test]
fn s6581_39_the_clock_changes_the_sound() {
    let opening = opening_bytes();
    let (pal, _) = play(Variant::Synth6581, ChipClock::Pal, &opened(&opening, 2));
    let (ntsc, _) = play(Variant::Synth6581, ChipClock::Ntsc, &opened(&opening, 2));
    assert_ne!(pal, ntsc);
}

// Verifies S6581-40: a register data message takes effect immediately
// before the sample it is given at, at 200 places across a block: the
// samples equal those of the chip written by hand there.
#[test]
fn s6581_40_a_message_lands_on_its_sample() {
    let mut volume = RegisterData::empty();
    volume.set(MODE_VOLUME_ID, 0x0F);
    let bytes = sysex(&volume);
    for place in 0..200 {
        let at = place * BLOCK_SAMPLES / 200;
        let (heard, _) = play_pal(&[vec![(at, Message::SystemExclusive(&bytes))]]);
        let mut chip = Synth6581::new(Variant::Synth6581, ChipClock::Pal);
        let mut expected = [0_i16; BLOCK_SAMPLES];
        chip.render(&mut expected[..at]);
        chip.write(MODE_VOLUME, 0x0F);
        chip.render(&mut expected[at..]);
        assert_eq!(heard, expected, "sample {at}");
    }
    // Two messages at one sample writing one register: the later wins.
    let mut quiet = RegisterData::empty();
    quiet.set(MODE_VOLUME_ID, 0x03);
    let first = sysex(&quiet);
    let (both, _) = play_pal(&[vec![(240, Message::SystemExclusive(&first)), (240, Message::SystemExclusive(&bytes))]]);
    let (later, _) = play_pal(&[vec![(240, Message::SystemExclusive(&bytes))]]);
    assert_eq!(both, later);
}

// Verifies S6581-48: lost input leaves the registers sounding: the chip
// told input was lost renders as one given nothing.
#[test]
fn s6581_48_a_lost_block_sounds_on() {
    let banks = Banks::none();
    let mut lost = Midi::new(Variant::Synth6581, ChipClock::Pal);
    let mut kept = Midi::new(Variant::Synth6581, ChipClock::Pal);
    let mut out = [0_i16; BLOCK_SAMPLES];
    let opening = opening_bytes();
    for midi in [&mut lost, &mut kept] {
        assert_eq!(midi.midi(&Message::SystemExclusive(&opening), &banks), Outcome::Applied);
        midi.render(&mut out);
    }
    lost.lost();
    let mut concealed = [0_i16; BLOCK_SAMPLES];
    lost.render(&mut concealed);
    kept.render(&mut out);
    assert_eq!(concealed, out);
    assert!(concealed.iter().any(|&sample| sample != concealed[0]));
}

// Verifies S6581-50 through the front end: a patch, packed, plays as the
// full register update it is.
#[test]
fn s6581_50_a_patch_plays_as_its_update() {
    let mut patch = interface::Patch::default();
    for (id, value) in (0_u8..).zip(&mut patch.values) {
        *value = opening().get(id).unwrap();
    }
    let packed = interface::pack_patch(&patch);
    let (heard, _) = play_pal(&[vec![(0, Message::SystemExclusive(&packed[1..]))]]);
    assert!(sounding(&heard));
    assert_eq!(heard, play_pal(&opened(&opening_bytes(), 0)).0);
}
