//! What a family costs to render (rdm REQ-6527, TODO-6551 step 3): for
//! every family that plays notes, the time to render a device buffer in
//! blocks of 128 samples with eight notes held, as a live player renders
//! it. The test prints the figures and holds each to the buffer's own
//! time, past which a live player would fall behind.

// Without every family there is nothing here to test.
#![cfg(all(
    feature = "synth6581",
    feature = "synth7",
    feature = "synth106",
    feature = "synthd",
    feature = "synth53",
    feature = "synth8",
    feature = "synth80",
    feature = "synth303",
    feature = "synth808"
))]
#![allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    clippy::print_stdout,
    reason = "a test reports a failure by panicking, on data it built to a known size, and a measurement prints its figures"
)]

#[path = "families_support.rs"]
mod support;

use std::time::{Duration, Instant};

use neoteletext_audio_devices::SAMPLE_RATE;
use neoteletext_audio_devices::midi::{Banks, Instrument};
use support::{instrument, note_kinds, note_on};

/// The samples of one block rendered at a time.
const BLOCK: usize = 128;
/// The frames of the device buffers measured: two small buffers of a live
/// player and the usual 10 ms one.
const BUFFERS: [usize; 3] = [128, 256, 480];
/// The notes held: eight, two octaves of a chord.
const KEYS: [u8; 8] = [48, 52, 55, 60, 64, 67, 72, 76];
/// Buffers rendered before the measurement, so that every envelope has
/// reached the level it holds.
const WARM_UP: usize = 200;
/// Buffers measured.
const MEASURED: usize = 500;

/// The mean and the longest time to render one buffer of `frames`, in
/// blocks of [`BLOCK`], of `played` as it stands.
fn cost(played: &mut dyn Instrument, frames: usize) -> (Duration, Duration) {
    let mut buffer = vec![0_i16; frames];
    let mut render = |played: &mut dyn Instrument| {
        for block in buffer.chunks_mut(BLOCK) {
            played.render(block);
        }
        std::hint::black_box(&buffer);
    };
    for _ in 0..WARM_UP {
        render(played);
    }
    let (mut total, mut longest) = (Duration::ZERO, Duration::ZERO);
    for _ in 0..MEASURED {
        let began = Instant::now();
        render(played);
        let took = began.elapsed();
        total += took;
        longest = longest.max(took);
    }
    (total / MEASURED as u32, longest)
}

/// REQ-6527 and TODO-6551 step 3: each family renders a device buffer of
/// eight held notes in less than the buffer's own time, the bound past
/// which a live player falls behind. It measures a release build: a debug
/// build is some tens of times slower.
#[test]
#[cfg_attr(
    any(debug_assertions, all(target_os = "linux", not(target_arch = "x86_64"))),
    ignore = "it measures a release build run natively: run it with --release on the machine itself, never under an emulator, whose wall time measures the emulator"
)]
fn each_family_renders_eight_held_notes_within_the_buffers_time() {
    println!("family     voices  frames  buffer(us)  mean(us)  longest(us)  mean share of the buffer");
    for kind in note_kinds() {
        let banks = Banks::none();
        let mut played = instrument(kind);
        played.start(&banks);
        for key in KEYS {
            let _ = played.midi(&note_on(0, key, 100).message(), &banks);
        }
        for frames in BUFFERS {
            let (mean, longest) = cost(played.as_mut(), frames);
            // A family with fewer voices than eight holds as many as it has.
            let voices = played.meter(0).voices;
            let buffer = Duration::from_micros(frames as u64 * 1_000_000 / u64::from(SAMPLE_RATE));
            println!(
                "{:9}  {voices:6}  {frames:6}  {:10}  {:8.1}  {:11.1}  {:5.1} %",
                kind.name,
                buffer.as_micros(),
                mean.as_secs_f64() * 1e6,
                longest.as_secs_f64() * 1e6,
                mean.as_secs_f64() / buffer.as_secs_f64() * 100.0
            );
            assert!(voices >= 1, "{}: no note is held", kind.name);
            assert!(mean < buffer, "{}: {frames} frames took {mean:?}, the buffer is {buffer:?}", kind.name);
        }
    }
}
