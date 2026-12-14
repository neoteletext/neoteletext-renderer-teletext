//! synth808 as a page's local sound and as its rules read it
//! (`neoteletext-common/docs/page-rules.md` RULE-28 to RULE-31, RULE-60,
//! RULE-62; rdm TODO-7785): the local sound of family code 21, how soon a
//! hit is heard, what rendering every circuit costs, the meter, and the
//! 22 readable fields through the tracker. The families that hold keyboard
//! notes are tested together in `rules_meter.rs`, `local_first_sample.rs`
//! and `local_render_cost.rs`; synth808's drums are struck on the General
//! MIDI percussion keys and die away by themselves, so it is tested here.

#![cfg(all(feature = "synth808", feature = "interface"))]
#![allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    clippy::print_stdout,
    reason = "a test reports a failure by panicking, on data it built to a known size, and a measurement prints its figures"
)]

use std::time::{Duration, Instant};

use neoteletext_audio_instruments::local::Local;
use neoteletext_audio_instruments::midi::{
    Banks, ChannelMessage, Instrument, Message, MeterStage, Outcome, class, family, status,
};
use neoteletext_audio_instruments::synth808::interface::{MOST_BANK_IMAGE_BYTES, build_bank, patch_messages};
use neoteletext_audio_instruments::synth808::patch::{CONTROLLERS, byte};
use neoteletext_audio_instruments::synth808::{PATCH_BYTES, Patch};
use neoteletext_audio_instruments::watch::{Watched, fields};

/// The samples of one block of a local sound (RULE-62,
/// `neoteletext_audio_mix::LOCAL_BLOCK_SAMPLES`, which this crate does not
/// depend on).
const BLOCK: usize = 128;
/// The sample of a block by which a hit given before it is heard: the
/// bound `local_first_sample.rs` holds every other family to.
const FIRST_SAMPLE_BOUND: usize = 40;
/// The silences rendered before the hit, in samples, as
/// `local_first_sample.rs` renders them: none, whole device buffers of
/// 480, and lengths that are no multiple of the oversampling's 4.
const SILENCES: [usize; 8] = [0, 1, 480, 487, 960, 1_000, 1_337, 4_799];
/// One key of each of the eleven circuits on the drum map (DEC-7774 item
/// 6): bass drum, snare, low, mid and high tom, rim shot, hand clap,
/// cowbell, cymbal, open hi-hat, closed hi-hat.
const CIRCUIT_KEYS: [u8; 11] = [36, 38, 41, 45, 48, 37, 39, 56, 49, 46, 42];
/// The velocity of an accented hit: the accent's threshold (DEC-7774 item
/// 6) and more.
const ACCENTED: u8 = 127;
/// The device buffers measured, as `local_render_cost.rs` measures them.
const BUFFERS: [usize; 3] = [128, 256, 480];
/// The samples a second of a local sound (RULE-62).
const RATE: u64 = 48_000;
/// Buffers measured after the hits.
const MEASURED: usize = 200;

fn local() -> Local {
    let mut local = Local::new(family::synth808, 0, 0, 0).unwrap();
    local.start_with(&Banks::none(), &[]);
    local
}

/// RULE-60: a local sound of family code 21 is synth808, variant 0 alone.
// synth808.md S808-23.
#[test]
fn a_local_sound_of_family_code_21_is_synth808() {
    assert!(Local::new(family::synth808, 0, 0, 0).is_some());
    assert!(Local::new(family::synth808, 1, 0, 0).is_none());
    let mut local = local();
    let mut rest = vec![0_i16; 4_800];
    local.render(&mut rest);
    assert!(rest.iter().all(|sample| *sample == 0), "silent before any hit");
    // A key the drum map does not name is passed over (DEC-7774 item 6).
    assert_eq!(local.channel_message(status::NOTE_ON, 60, ACCENTED, &Banks::none()), Outcome::PassedOver);
}

/// RULE-62 (TODO-7785): a hit given before a block is heard within the
/// block's first 40 samples, on every circuit, wherever the block falls.
// synth808.md S808-23.
#[test]
fn a_hit_sounds_within_the_first_samples_of_its_block() {
    for key in CIRCUIT_KEYS {
        for silence in SILENCES {
            let mut local = local();
            let mut rest = vec![0_i16; silence];
            local.render(&mut rest);
            assert_eq!(local.channel_message(status::NOTE_ON, key, ACCENTED, &Banks::none()), Outcome::Applied);
            let mut block = [0_i16; BLOCK];
            local.render(&mut block);
            let first = block.iter().position(|sample| *sample != 0);
            assert!(
                first.is_some_and(|first| first < FIRST_SAMPLE_BOUND),
                "key {key} after {silence} samples of rest: first sample {first:?}"
            );
        }
    }
}

/// RULE-31 (TODO-7785): through the local sound the meter reads the
/// circuit struck last, in its decay, and counts the circuits sounding, 0
/// to 11; when every drum has died away it is idle.
// synth808.md S808-22.
#[test]
fn the_local_sounds_meter_counts_the_circuits_sounding() {
    let banks = Banks::none();
    let mut local = local();
    assert_eq!((local.meter(0).stage, local.meter(0).voices), (MeterStage::Idle, 0));
    let mut pcm = [0_i16; BLOCK];
    for (struck, key) in (1..).zip(CIRCUIT_KEYS) {
        local.channel_message(status::NOTE_ON, key, ACCENTED, &banks);
        local.render(&mut pcm);
        let meter = local.meter(0);
        assert_eq!((meter.stage, meter.voices), (MeterStage::Decay, struck), "key {key}");
        // Every part reads the one instrument.
        assert_eq!(local.meter(15), meter);
    }
    // Ten seconds: longer than the accented cymbal's decay at the default
    // panel.
    for _ in 0..(10 * 48_000 / BLOCK) {
        local.render(&mut pcm);
    }
    let meter = local.meter(0);
    assert_eq!((meter.stage, meter.level, meter.voices), (MeterStage::Idle, 0, 0));
}

/// RULE-62 (TODO-7785): every one of the eleven circuits struck at once,
/// accented, renders a device buffer in less than the buffer's own time.
/// It measures a release build.
// synth808.md S808-23.
#[test]
#[cfg_attr(
    any(debug_assertions, all(target_os = "linux", not(target_arch = "x86_64"))),
    ignore = "it measures a release build run natively: run it with --release on the machine itself; the full gate runs the Arm and RISC-V Linux targets' tests under qemu-user (scripts/build-targets.sh), whose wall time measures the emulator"
)]
fn every_circuit_struck_at_once_renders_within_the_buffers_time() {
    let banks = Banks::none();
    println!("circuits  frames  buffer(us)  mean(us)  longest(us)  mean share of the buffer");
    for frames in BUFFERS {
        let mut local = local();
        for key in CIRCUIT_KEYS {
            local.channel_message(status::NOTE_ON, key, ACCENTED, &banks);
        }
        let mut buffer = vec![0_i16; frames];
        let (mut total, mut longest) = (Duration::ZERO, Duration::ZERO);
        for _ in 0..MEASURED {
            let began = Instant::now();
            for block in buffer.chunks_mut(BLOCK) {
                local.render(block);
            }
            std::hint::black_box(&buffer);
            let took = began.elapsed();
            total += took;
            longest = longest.max(took);
        }
        let mean = total / MEASURED as u32;
        let buffer_time = Duration::from_micros(frames as u64 * 1_000_000 / RATE);
        let circuits = local.meter(0).voices;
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

/// The 22 fields as the tracker reads them on `part`.
fn reads(watched: &Watched, banks: &Banks<'_>, part: u8) -> Vec<i32> {
    (0..PATCH_BYTES as u16).map(|number| watched.read(class::FIELD, part, number, banks)).collect()
}

fn bytes(patch: &Patch) -> Vec<i32> {
    patch.to_bytes().iter().map(|&byte| i32::from(byte)).collect()
}

fn give(watched: &mut Watched, banks: &Banks<'_>, message: ChannelMessage) {
    watched.take(&Message::Channel(message), banks);
}

/// RULE-28 and RULE-29 (TODO-7785): synth808's 22 fields are its knobs in
/// the patch's byte order, each 0 to 127, and read the patch as it stands:
/// program 0 of the bank at the start, a program's patch after a program
/// change, an inline patch's after its 22 control changes, a knob's new
/// place after its controller moves; on any part, since every channel is
/// the one instrument; and the default patch for a program the bank
/// lacks.
// synth808.md S808-21.
#[test]
fn synth808s_fields_read_the_patch_as_it_stands() {
    let table = fields(family::synth808, 0).unwrap();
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

    let first = Patch::DEFAULT.with(byte::BD_DECAY, 11).with(byte::CY_TONE, 22);
    let second = (0..PATCH_BYTES).fold(Patch::DEFAULT, |patch, place| patch.with(place, place as u8 + 1));
    let inline = second.with(byte::ACCENT_LEVEL, 100).with(byte::OH_DECAY, 5);
    let mut image = [0; MOST_BANK_IMAGE_BYTES];
    let length = build_bank(&[first, second], &mut image).unwrap();
    let images = [&image[..length]];
    let banks = Banks::new(&images);
    let mut watched = Watched::new(family::synth808, 0, &banks).unwrap();
    assert_eq!(reads(&watched, &banks, 0), bytes(&first), "program 0 at the start");
    give(&mut watched, &banks, ChannelMessage::new(status::PROGRAM_CHANGE, 4, 1, 0));
    for part in [0, 4, 15] {
        assert_eq!(reads(&watched, &banks, part), bytes(&second), "program 1, part {part}");
    }
    for message in patch_messages(&inline, 9) {
        watched.take(&message, &banks);
    }
    assert_eq!(reads(&watched, &banks, 0), bytes(&inline), "an inline patch");
    give(&mut watched, &banks, ChannelMessage::new(status::CONTROL_CHANGE, 2, CONTROLLERS[byte::SD_SNAPPY], 99));
    assert_eq!(reads(&watched, &banks, 0), bytes(&inline.with(byte::SD_SNAPPY, 99)), "a knob moved");
    give(&mut watched, &banks, ChannelMessage::new(status::PROGRAM_CHANGE, 0, 0, 0));
    assert_eq!(reads(&watched, &banks, 0), bytes(&first), "a program change sets every knob again");
    give(&mut watched, &banks, ChannelMessage::new(status::PROGRAM_CHANGE, 0, 2, 0));
    assert_eq!(reads(&watched, &banks, 0), bytes(&Patch::DEFAULT), "a program the bank lacks");
    assert_eq!(watched.field(0, PATCH_BYTES as u16, &banks), None);
}
