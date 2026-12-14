//! synth808 played as a live player plays it (rdm TODO-7785): silence
//! before any hit, how soon a hit is heard, what rendering every circuit
//! costs, the meter, and the 22 settings. The families that hold keyboard
//! notes are tested together in `meter.rs`, `first_sample.rs` and
//! `render_cost.rs`; synth808's drums are struck on the General MIDI
//! percussion keys and die away by themselves, so it is tested here.

#![cfg(all(feature = "synth808", feature = "interface"))]
#![allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    clippy::print_stdout,
    reason = "a test reports a failure by panicking, on data it built to a known size, and a measurement prints its figures"
)]

use std::time::{Duration, Instant};

use neoteletext_audio_devices::SAMPLE_RATE;
use neoteletext_audio_devices::midi::{Banks, ChannelMessage, Instrument, Message, MeterStage, Outcome, status};
use neoteletext_audio_devices::synth808::interface::{PARAMETERS, parameter};
use neoteletext_audio_devices::synth808::patch::byte;
use neoteletext_audio_devices::synth808::{PATCH_BYTES, Patch, midi::Midi, synth808};

/// The samples of one block rendered at a time.
const BLOCK: usize = 128;
/// The sample of a block by which a hit given before it is heard: the
/// bound `first_sample.rs` holds every other family to.
const FIRST_SAMPLE_BOUND: usize = 40;
/// The silences rendered before the hit, in samples, as `first_sample.rs`
/// renders them: none, whole device buffers of 480, and lengths that are
/// no multiple of the oversampling's 4.
const SILENCES: [usize; 8] = [0, 1, 480, 487, 960, 1_000, 1_337, 4_799];
/// One key of each of the eleven circuits on the drum map (DEC-7774 item
/// 6): bass drum, snare, low, mid and high tom, rim shot, hand clap,
/// cowbell, cymbal, open hi-hat, closed hi-hat.
const CIRCUIT_KEYS: [u8; 11] = [36, 38, 41, 45, 48, 37, 39, 56, 49, 46, 42];
/// The velocity of an accented hit: the accent's threshold (DEC-7774 item
/// 6) and more.
const ACCENTED: u8 = 127;
/// The device buffers measured, as `render_cost.rs` measures them.
const BUFFERS: [usize; 3] = [128, 256, 480];
/// Buffers measured after the hits.
const MEASURED: usize = 200;

/// A new synth808, started with no banks.
fn drums() -> Midi {
    let mut drums = Midi::new(synth808::new());
    drums.start(&Banks::none());
    drums
}

/// Gives `drums` a note on of `key` at `velocity` on channel 0.
fn hit(drums: &mut Midi, key: u8, velocity: u8) -> Outcome {
    drums.midi(&Message::Channel(ChannelMessage::new(status::NOTE_ON, 0, key, velocity)), &Banks::none())
}

/// synth808 is silent before any hit, and passes over a key the drum map
/// does not name.
// synth808.md S808-23.
#[test]
fn silent_before_any_hit_and_unnamed_keys_passed_over() {
    let mut drums = drums();
    let mut rest = vec![0_i16; 4_800];
    drums.render(&mut rest);
    assert!(rest.iter().all(|sample| *sample == 0), "silent before any hit");
    // A key the drum map does not name is passed over (DEC-7774 item 6).
    assert_eq!(hit(&mut drums, 60, ACCENTED), Outcome::PassedOver);
}

/// TODO-7785: a hit given before a block is heard within the
/// block's first 40 samples, on every circuit, wherever the block falls.
// synth808.md S808-23.
#[test]
fn a_hit_sounds_within_the_first_samples_of_its_block() {
    for key in CIRCUIT_KEYS {
        for silence in SILENCES {
            let mut drums = drums();
            let mut rest = vec![0_i16; silence];
            drums.render(&mut rest);
            assert_eq!(hit(&mut drums, key, ACCENTED), Outcome::Applied);
            let mut block = [0_i16; BLOCK];
            drums.render(&mut block);
            let first = block.iter().position(|sample| *sample != 0);
            assert!(
                first.is_some_and(|first| first < FIRST_SAMPLE_BOUND),
                "key {key} after {silence} samples of rest: first sample {first:?}"
            );
        }
    }
}

/// TODO-7785: the meter reads the
/// circuit struck last, in its decay, and counts the circuits sounding, 0
/// to 11; when every drum has died away it is idle.
// synth808.md S808-22.
#[test]
fn the_meter_counts_the_circuits_sounding() {
    let mut drums = drums();
    assert_eq!((drums.meter(0).stage, drums.meter(0).voices), (MeterStage::Idle, 0));
    let mut pcm = [0_i16; BLOCK];
    for (struck, key) in (1..).zip(CIRCUIT_KEYS) {
        hit(&mut drums, key, ACCENTED);
        drums.render(&mut pcm);
        let meter = drums.meter(0);
        assert_eq!((meter.stage, meter.voices), (MeterStage::Decay, struck), "key {key}");
        // Every part reads the one instrument.
        assert_eq!(drums.meter(15), meter);
    }
    // Ten seconds: longer than the accented cymbal's decay at the default
    // panel.
    for _ in 0..(10 * SAMPLE_RATE as usize / BLOCK) {
        drums.render(&mut pcm);
    }
    let meter = drums.meter(0);
    assert_eq!((meter.stage, meter.level, meter.voices), (MeterStage::Idle, 0, 0));
}

/// TODO-7785: every one of the eleven circuits struck at once,
/// accented, renders a device buffer in less than the buffer's own time.
/// It measures a release build.
// synth808.md S808-23.
#[test]
#[cfg_attr(
    any(debug_assertions, all(target_os = "linux", not(target_arch = "x86_64"))),
    ignore = "it measures a release build run natively: run it with --release on the machine itself, never under an emulator, whose wall time measures the emulator"
)]
fn every_circuit_struck_at_once_renders_within_the_buffers_time() {
    println!("circuits  frames  buffer(us)  mean(us)  longest(us)  mean share of the buffer");
    for frames in BUFFERS {
        let mut drums = drums();
        for key in CIRCUIT_KEYS {
            hit(&mut drums, key, ACCENTED);
        }
        let mut buffer = vec![0_i16; frames];
        let (mut total, mut longest) = (Duration::ZERO, Duration::ZERO);
        for _ in 0..MEASURED {
            let began = Instant::now();
            for block in buffer.chunks_mut(BLOCK) {
                drums.render(block);
            }
            std::hint::black_box(&buffer);
            let took = began.elapsed();
            total += took;
            longest = longest.max(took);
        }
        let mean = total / MEASURED as u32;
        let buffer_time = Duration::from_micros(frames as u64 * 1_000_000 / u64::from(SAMPLE_RATE));
        let circuits = drums.meter(0).voices;
        println!(
            "{circuits:8}  {frames:6}  {:10}  {:8.1}  {:11.1}  {:5.1} %",
            buffer_time.as_micros(),
            mean.as_secs_f64() * 1e6,
            longest.as_secs_f64() * 1e6,
            mean.as_secs_f64() / buffer_time.as_secs_f64() * 100.0
        );
        assert!(mean < buffer_time, "{frames} frames took {mean:?}, the buffer is {buffer_time:?}");
    }
}

/// TODO-7785: synth808's 22 settings are its knobs in the patch's byte
/// order, each 0 to 127, and read the patch as it stands.
// synth808.md S808-21.
#[test]
fn synth808s_settings_read_the_patch_as_it_stands() {
    let table = &PARAMETERS;
    let names: Vec<&str> = table.iter().map(|field| field.name).collect();
    assert_eq!(
        names,
        [
            "bd_level",
            "bd_tone",
            "bd_decay",
            "sd_level",
            "sd_tone",
            "sd_snappy",
            "lt_level",
            "lt_tuning",
            "mt_level",
            "mt_tuning",
            "ht_level",
            "ht_tuning",
            "rs_level",
            "cp_level",
            "cb_level",
            "cy_level",
            "cy_tone",
            "cy_decay",
            "oh_level",
            "oh_decay",
            "ch_level",
            "accent_level",
        ]
    );
    assert!(table.iter().all(|field| (field.least, field.greatest) == (0, 127) && field.values.is_empty()));

    let patch = (0..PATCH_BYTES).fold(Patch::DEFAULT, |patch, place| patch.with(place, place as u8 + 1));
    let patch = patch.with(byte::ACCENT_LEVEL, 100).with(byte::OH_DECAY, 5);
    let read: Vec<i32> = (0..PATCH_BYTES as u16).map(|number| parameter(&patch, number).unwrap()).collect();
    let bytes: Vec<i32> = patch.to_bytes().iter().map(|&byte| i32::from(byte)).collect();
    assert_eq!(read, bytes);
    assert_eq!(parameter(&patch, PATCH_BYTES as u16), None);
}
