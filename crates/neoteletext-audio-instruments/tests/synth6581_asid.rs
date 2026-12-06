//! synth6581 and synth8580 played through their adopted interface, ASID,
//! as the receiver plays them (`neoteletext-common/docs/audio/
//! synth6581-synth8580.md`, cited as "S6581-n"): blocks of timed events
//! given to the family's front end by the one block player every family
//! shares.

// Without synth6581's feature there is nothing here to test.
#![cfg(feature = "synth6581")]
#![allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    reason = "a test reports a failure by panicking, on data it built to a known size"
)]

use neoteletext_audio_instruments::BLOCK_SAMPLES;

use neoteletext_audio_instruments::midi::block::{BlockWriter, check};

use neoteletext_audio_instruments::midi::{Banks, Instrument, MOST_BLOCK_BYTES, Message, Played, play_block};

use neoteletext_audio_instruments::synth6581::interface::{
    self, Asid, FULL_UPDATE_IDS, MOST_MESSAGE_BYTES, MOST_REGISTER_DATA_A_BLOCK, RegisterData, Tracker,
};

use neoteletext_audio_instruments::synth6581::midi::Midi;

use neoteletext_audio_instruments::synth6581::{ChipClock, Variant};

/// The ASID ID of the mode and volume register (S6581-11).
const MODE_VOLUME_ID: u8 = 21;

/// The ASID IDs of voice 3's control register, its first and second write.
const VOICE_3_CONTROL: u8 = 24;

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

/// The bytes after `0xF0` of `data`, as a block's event carries them.
fn sysex(data: &RegisterData) -> Vec<u8> {
    let mut out = [0; MOST_MESSAGE_BYTES];
    let length = data.write_midi(&mut out);
    out[1..length].to_vec()
}

/// One block of `events`, each a tick and the bytes after `0xF0` of a
/// system exclusive message or a channel message.
fn block(events: &[(u8, Message<'_>)]) -> Vec<u8> {
    let mut buffer = [0_u8; MOST_BLOCK_BYTES];
    let mut writer = BlockWriter::new(&mut buffer);
    for (tick, message) in events {
        writer.push(*tick, message).unwrap();
    }
    writer.bytes().to_vec()
}

/// Plays `blocks` into a new chip of `model` on `clock`, giving every
/// sample and what each block's playing found.
fn play(model: Variant, clock: ChipClock, blocks: &[Vec<u8>]) -> (Vec<i16>, Vec<Played>) {
    let mut midi = Midi::new(model, clock);
    let banks = Banks::none();
    assert_eq!(midi.start(&banks), neoteletext_audio_instruments::midi::Outcome::Applied);
    let mut samples = Vec::new();
    let mut found = Vec::new();
    for bytes in blocks {
        let mut out = [0_i16; BLOCK_SAMPLES];
        found.push(play_block(&mut midi, bytes, &banks, &mut out));
        samples.extend_from_slice(&out);
    }
    (samples, found)
}

/// [`play`] on synth6581 and the PAL clock.
fn play_pal(blocks: &[Vec<u8>]) -> (Vec<i16>, Vec<Played>) {
    play(Variant::Synth6581, ChipClock::Pal, blocks)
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

// Verifies S6581-42: a block's 21st register data message changes nothing
// and is counted, as is a second start message; the next block's budget is
// whole again.
#[test]
fn s6581_42_twenty_register_updates_a_block() {
    let mut off = RegisterData::empty();
    off.set(MODE_VOLUME_ID, 0);
    let mut on = RegisterData::empty();
    on.set(MODE_VOLUME_ID, 0x0F);
    let (off, on) = (sysex(&off), sysex(&on));
    let start = [0x2D, 0x4C, 0xF7];
    let mut events: Vec<(u8, Message<'_>)> =
        (0..MOST_REGISTER_DATA_A_BLOCK).map(|_| (0, Message::SystemExclusive(&off))).collect();
    events.push((0, Message::SystemExclusive(&on)));
    events.push((0, Message::SystemExclusive(&start)));
    events.push((0, Message::SystemExclusive(&start)));
    let full = block(&events);
    let next = block(&[(0, Message::SystemExclusive(&on))]);
    let (heard, found) = play_pal(&[full.clone(), next.clone()]);
    assert_eq!(found[0].passed_over, 2);
    assert_eq!(found[1].passed_over, 0);
    let (silent, _) = play_pal(&[Vec::new(), next]);
    assert_eq!(heard, silent);
    assert_ne!(heard[BLOCK_SAMPLES..], silent[..BLOCK_SAMPLES]);
}

// Verifies S6581-43: twenty register data messages of all 28 IDs and one
// start and one stop message are a block every check takes whole, within
// the family's 874 bytes. Only one delta time can take two bytes within a
// block's 200 ticks, so this block, at tick 128, is 853.
#[test]
fn s6581_43_the_largest_block() {
    let all = sysex(&RegisterData::from_values(&[Some(0xA5); 28]));
    let start = [0x2D, 0x4C, 0xF7];
    let stop = [0x2D, 0x4D, 0xF7];
    let mut events: Vec<(u8, Message<'_>)> =
        (0..MOST_REGISTER_DATA_A_BLOCK).map(|_| (128, Message::SystemExclusive(&all))).collect();
    events.push((128, Message::SystemExclusive(&start)));
    events.push((128, Message::SystemExclusive(&stop)));
    let largest = block(&events);
    assert_eq!(largest.len(), interface::MOST_BLOCK_BYTES - 21);
    assert_eq!(check(&largest), Ok(22));
    let (_, found) = play_pal(&[largest]);
    assert_eq!(found[0].passed_over, 0);
}

// Verifies S6581-47: a tune played with a full register update of the
// registers' present values inserted at a seeded tick of every block plays
// sample for sample as without.
#[test]
fn s6581_47_a_restatement_is_inaudible() {
    let mut random = Random(0x0047_6581);
    let first = sysex(&opening());
    let mut tracker = Tracker::new();
    tracker.take(&Asid::RegisterData(opening()));
    let mut plain = vec![block(&[(0, Message::SystemExclusive(&first))])];
    let mut restated = plain.clone();
    for _ in 0..40 {
        // Up to four partial updates a block, of random IDs and values,
        // the gates among them.
        let mut updates: Vec<(u8, Vec<u8>)> = Vec::new();
        let mut tick = 0_u8;
        for _ in 0..random.next() % 5 {
            tick = tick.saturating_add((random.next() % 50) as u8).min(199);
            let mut data = RegisterData::empty();
            for _ in 0..=random.next() % 4 {
                data.set((random.next() % 28) as u8, random.byte());
            }
            updates.push((tick, sysex(&data)));
        }
        let at = (random.next() % 200) as u8;
        let mut with: Vec<(u8, Vec<u8>)> = Vec::new();
        let mut inserted = false;
        for (time, bytes) in &updates {
            if !inserted && *time >= at {
                with.push((at, sysex(&tracker.restatement())));
                inserted = true;
            }
            tracker.take(&interface::read(bytes).unwrap());
            with.push((*time, bytes.clone()));
        }
        if !inserted {
            with.push((at, sysex(&tracker.restatement())));
        }
        let messages = |list: &[(u8, Vec<u8>)]| -> Vec<u8> {
            let events: Vec<(u8, Message<'_>)> =
                list.iter().map(|(time, bytes)| (*time, Message::SystemExclusive(bytes))).collect();
            block(&events)
        };
        plain.push(messages(&updates));
        restated.push(messages(&with));
    }
    for model in [Variant::Synth6581, Variant::Synth8580] {
        let heard = play(model, ChipClock::Pal, &plain).0;
        assert!(sounding(&heard));
        assert_eq!(heard, play(model, ChipClock::Pal, &restated).0);
    }
}
