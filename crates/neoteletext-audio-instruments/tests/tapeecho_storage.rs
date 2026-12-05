//! The tape echo's memory and its tape (DEC-7770;
//! `~/devel/synthesizer-reference/echo/design.md` sections 3, 6 and 9,
//! "design" below; DEC-7769, effects.md section 10; TODO-7797): the
//! storage its setup asks for and nothing else, the tape length read from
//! the setup block alone, and the tape coordinate's wrap on a long tape at
//! a short time.
//!
//! Every test here verifies REQ-7815, the effects of the audio profile, as
//! well as the record or figure its own comment names.

// Without the feature there is no echo.
#![cfg(feature = "tapeecho")]
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::print_stdout,
    reason = "a test reports a failure by panicking, on data it built to a known size, measured in f64, and prints its figures"
)]

mod tapeecho_support;

use neoteletext_audio_instruments::effects::tapeecho::{
    HISS_CONTROLLER, INERTIA, Setup, TAPE_LENGTH, TAPE_LENGTH_MOST,
};
use neoteletext_audio_instruments::effects::{AnyEffect, Family, Kernel, MOST_EFFECT_BYTES, Storage};
use neoteletext_audio_instruments::local::Local;
use neoteletext_audio_instruments::midi::block::BlockWriter;
use neoteletext_audio_instruments::midi::{ChannelMessage, MOST_BLOCK_BYTES, Message, Outcome, status};
use tapeecho_support::{Echo, PathEcho, STEADY, echo, heads, peak_near, run, samples_of, time, with};

/// Cells in a block of the tape, each block with one coordinate word
/// (design section 3: "for every 64 cells, the tape coordinate of the
/// block's first cell is kept").
const BLOCK_CELLS: usize = 64;

/// The words the spring adds to the storage where it is built (the
/// spring's build, engine commit aab7fa5d: 17,816 bytes).
const SPRING_WORDS: usize = if cfg!(feature = "spring") { 4_454 } else { 0 };

/// A setup block of the control changes given, as a page's local sound
/// carries it (RULE-60).
fn setup_block(settings: &[(u8, u8)]) -> Vec<u8> {
    let mut buffer = [0u8; MOST_BLOCK_BYTES];
    let mut setup = BlockWriter::new(&mut buffer);
    for &(controller, value) in settings {
        let change = ChannelMessage::new(status::CONTROL_CHANGE, 0, controller, value);
        setup.push(0, &Message::Channel(change)).expect("the setup block holds the setting");
    }
    setup.bytes().to_vec()
}

// Verifies DEC-7770, design sections 3, 6 and 9: the tape holds the tape
// length (controller 119: 0.5 s × (v + 1), v at most 32) times 48,000
// times 1.025 cells, which the build rounds up to whole blocks of 64 and
// gives one block more (the writer's departure, engine commit 2d215861:
// the longest time with its slowest wow never reaches the block being
// written); one coordinate word for every block, and the spring's words
// with the feature. Every value of controller 119 in the setup block,
// 0 to 127, gives that storage, those above 32 the longest tape's.
#[test]
fn the_storage_is_the_tape_length_times_1_025_in_whole_blocks() {
    for value in 0..=127_u8 {
        let held = usize::from(value.min(TAPE_LENGTH_MOST));
        // 0.5 s × (v + 1) × 48,000 × 1.025, exactly: 24,600 a unit.
        let tape = 24_600 * (held + 1);
        let cells = tape.div_ceil(BLOCK_CELLS) * BLOCK_CELLS + BLOCK_CELLS;
        let words = cells / BLOCK_CELLS + SPRING_WORDS;
        let from_family = Family::TapeEcho.storage(&setup_block(&[(TAPE_LENGTH, value)]));
        assert_eq!(from_family, Storage { cells, words }, "controller 119 at {value}");
        let mut setup = Setup::default();
        <Echo as Kernel>::setup(&mut setup, TAPE_LENGTH, value);
        assert_eq!(<Echo as Kernel>::storage(&setup), from_family, "controller 119 at {value}");
    }
    // The design's figures (section 9) and the build's one block more.
    let default = Family::TapeEcho.storage(&[]);
    assert_eq!(default.cells, 196_800 + BLOCK_CELLS, "the default 4.0 s tape");
    let longest = Family::TapeEcho.storage(&setup_block(&[(TAPE_LENGTH, 32)]));
    let design_bytes = 1_674_340;
    let bytes = longest.bytes().expect("a size within a word");
    println!("the longest tape: {bytes} bytes (design {design_bytes} without the spring)");
    // At most two blocks of cells and their words more: the rounding up to
    // a whole block and the block more.
    let block_bytes = BLOCK_CELLS * 2 + 4;
    assert!(bytes - SPRING_WORDS * 4 <= design_bytes + 2 * block_bytes, "{bytes} bytes");
}

// Verifies DEC-7769, effects.md section 10, and DEC-7770 section 9: the
// echo's largest storage, the longest tape with the spring, is within
// MOST_EFFECT_BYTES (32 MiB), the one bound on effect memory, many times
// over.
#[test]
fn the_longest_tape_is_well_within_the_effect_memory() {
    let longest = Family::TapeEcho.storage(&setup_block(&[(TAPE_LENGTH, 127)]));
    let bytes = longest.bytes().expect("a size within a word");
    assert_eq!(MOST_EFFECT_BYTES, 32 << 20);
    assert!(bytes * 16 < MOST_EFFECT_BYTES, "{bytes} bytes");
}

// Verifies DEC-7769, effects.md section 10, and DEC-7770 section 9: the
// echo is made only over storage of exactly the size its setup asks for:
// a cell or a word too many or too few is refused, by the kernel, by the
// family and by the local sound.
#[test]
fn storage_of_any_other_size_is_refused() {
    for value in [0_u8, 7, 32] {
        let block = setup_block(&[(TAPE_LENGTH, value)]);
        let Storage { cells, words } = Family::TapeEcho.storage(&block);
        let mut setup = Setup::default();
        <Echo as Kernel>::setup(&mut setup, TAPE_LENGTH, value);
        for (cell_count, word_count, made) in [
            (cells, words, true),
            (cells + 1, words, false),
            (cells - 1, words, false),
            (cells, words + 1, false),
            (cells, words - 1, false),
        ] {
            let kernel = <Echo as Kernel>::new(&setup, vec![0; cell_count], vec![0; word_count]);
            assert_eq!(kernel.is_some(), made, "kernel, tape {value}: {cell_count} cells, {word_count} words");
            let family = AnyEffect::new(Family::TapeEcho, &block, vec![0i16; cell_count], vec![0i32; word_count]);
            assert_eq!(family.is_some(), made, "family, tape {value}: {cell_count} cells, {word_count} words");
            let local = Local::effect(Family::TapeEcho, &block, vec![0i16; cell_count], vec![0i32; word_count]);
            assert_eq!(local.is_some(), made, "local, tape {value}: {cell_count} cells, {word_count} words");
        }
    }
}

// Verifies DEC-7770, design section 6, controller 119 ("in the setup
// block only (later changes are passed over and counted)"): after the
// start a different tape length is passed over and changes nothing, the
// setup's own value is taken again without change, and the time stays
// held to the tape the echo was made with. Through the path: a 0.5 s
// tape whose time is asked for 2 s plays an impulse at 0.5 s, before and
// after controller 119 asks for 16.5 s.
#[test]
fn the_tape_length_is_fixed_at_the_start() {
    let mut kernel = echo(0, &time(2_000));
    assert_eq!(kernel.time(), 500, "the time is held to the 0.5 s tape");
    assert_eq!(kernel.control(TAPE_LENGTH, 32), Outcome::PassedOver);
    assert_eq!(kernel.control(TAPE_LENGTH, 7), Outcome::PassedOver);
    assert_eq!(kernel.control(TAPE_LENGTH, 0), Outcome::Applied, "its own value");
    assert_eq!(kernel.setup(), Setup { tape: 0 });
    assert_eq!(kernel.time(), 500);

    let mut path = PathEcho::new(&with(&with(&STEADY, &time(2_000)), &[(TAPE_LENGTH, 0)]));
    let period = samples_of(500.0) as f64;
    for asked in [None, Some(32_u8)] {
        if let Some(value) = asked {
            assert_eq!(path.control(TAPE_LENGTH, value), Outcome::PassedOver);
        }
        let mut input = vec![0i16; samples_of(1_500.0)];
        input[1_000] = 16_000;
        let output: Vec<f64> = path.run(&input).iter().map(|&sample| f64::from(sample)).collect();
        let expected = 1_000.0 + period + 128.0;
        let found = peak_near(&output, expected as usize, 300);
        println!("controller 119 asked {asked:?}: the impulse at {found:.2}, expected {expected}");
        assert!((found - expected).abs() <= 1.0, "{found} for {expected}");
    }
}

// Verifies DEC-7770, design section 3: the tape coordinate is a 32-bit
// number that wraps, head 4 2³⁰ units behind the record head, a wrapping
// difference read as signed. At the shortest time, 20 ms, on the longest
// tape, 16.5 s, the coordinate wraps every 3,840 samples and the ring of
// 812,864 cells twice in 40 s: an impulse every second still plays from
// each head at its quarter of 20 ms, to a sample.
#[test]
fn a_short_time_on_a_long_tape_keeps_its_heads_through_every_wrap() {
    let mut kernel = echo(32, &with(&STEADY, &with(&time(20), &heads([127; 4]))));
    let second = samples_of(1_000.0);
    let mut input = vec![0.0; 40 * second];
    for impulse in (0..40).map(|index| index * second + 100) {
        input[impulse] = 0.5;
    }
    let output = run(&mut kernel, &input);
    let mut worst: f64 = 0.0;
    for impulse in (0..40).map(|index| index * second + 100) {
        for head in 1..=4_usize {
            let expected = impulse as f64 + (head * samples_of(20.0)) as f64 / 4.0;
            let found = peak_near(&output, expected as usize, 60);
            worst = worst.max((found - expected).abs());
            assert!((found - expected).abs() <= 1.0, "the impulse at {impulse}, head {head}: {found} for {expected}");
        }
    }
    println!("the farthest of 160 arrivals from its time: {worst:.2} samples");
}

// Verifies DEC-7770, design section 3, the heads' search ("Zavalishin and
// Parker's search by doubling then halving ... is used when a head is
// more than 8 cells behind its target"): on the longest tape, filled at
// 16 s, the time turned at once (inertia 0) to 20 ms, and back to 16 s:
// once each change has settled, an impulse plays at the new time, to a
// sample, from every head.
#[test]
fn a_jump_between_the_longest_and_the_shortest_time_finds_the_heads() {
    let mut kernel = echo(32, &with(&STEADY, &with(&time(16_000), &[(INERTIA, 0)])));
    for setting in heads([127; 4]) {
        let _ = kernel.control(setting.0, setting.1);
    }
    let _ = run(&mut kernel, &vec![0.25; samples_of(16_500.0)]);
    for (milliseconds, listen) in [(20_u16, 1_000.0), (16_000, 17_000.0)] {
        for setting in time(milliseconds) {
            let _ = kernel.control(setting.0, setting.1);
        }
        // The time settles by a 5 ms one-pole; a second of silence lets
        // the heads pass what was on the tape.
        let settle = samples_of(1_000.0);
        let mut input = vec![0.0; settle + samples_of(listen)];
        input[settle] = 0.5;
        let output = run(&mut kernel, &input);
        for head in 1..=4_usize {
            let expected = settle as f64 + (head * samples_of(f64::from(milliseconds))) as f64 / 4.0;
            let found = peak_near(&output, expected as usize, 60);
            println!("{milliseconds} ms, head {head}: {found:.2} for {expected}");
            assert!((found - expected).abs() <= 1.0, "{milliseconds} ms, head {head}: {found} for {expected}");
        }
    }
}

// Verifies DEC-7770, design section 10 and the kernel's tail (DEC-7769,
// effects.md section 10): hiss is always on the tape, so with hiss on the
// echo has no tail and never goes idle.
#[test]
fn hiss_keeps_the_echo_from_idling() {
    // Hiss at its loudest, −40 dBFS, so that the tape's 16-bit cells hold it.
    let mut kernel = echo(0, &[(HISS_CONTROLLER, 127)]);
    assert_eq!(kernel.tail(), None);
    let output = run(&mut kernel, &vec![0.0; samples_of(2_000.0)]);
    assert!(!kernel.is_idle(), "idle with hiss on");
    assert!(output.iter().any(|&sample| sample != 0.0), "no hiss heard");
}
