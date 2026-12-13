//! What the effect path itself costs a pulled block (rdm DEC-7769,
//! `neoteletext-common/docs/audio/effects.md`, EFX-17; TODO-7797
//! item 14): the pass-through kernel, whose own work is a copy, rendered from
//! taps of 128 samples in four cases, timed, printed and held to a budget.

// Without the effect path there is nothing here to test.
#![cfg(feature = "effects")]
#![allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::unwrap_used,
    clippy::print_stdout,
    reason = "a test reports a failure by panicking, and a measurement prints its figures"
)]

use std::hint::black_box;
use std::time::Instant;

use neoteletext_audio_devices::effects::passthrough::DELAY_BLOCKS;
use neoteletext_audio_devices::effects::{AnyEffect, Family, PULLED_BLOCK_SAMPLES};
use neoteletext_audio_devices::midi::{ChannelMessage, Message, status};

/// A pulled block, as a length.
const BLOCK: usize = PULLED_BLOCK_SAMPLES;
/// A pulled block's time at 48,000 Hz, in microseconds: 2.67 ms.
const BLOCK_MICROSECONDS: f64 = 128.0 / 48_000.0 * 1_000_000.0;
/// Blocks timed in one run.
const BLOCKS: usize = 20_000;
/// Runs, of which the fastest is kept, as the writer measured (best of
/// five).
const RUNS: usize = 5;
/// The most the path may cost a block, in microseconds: 1 % of a block's
/// 2,667 µs. The writer measured at most 4.57 µs on oldvga (an Intel Core
/// i3-4130 of 2013, release with link-time optimisation, 5 December 2026;
/// TODO-7797 item 14); a newer machine is faster, so this leaves room of
/// about six times that, and it is still a small share of each design's
/// ceiling (25 µs the echo's, the least).
const BUDGET_MICROSECONDS: f64 = 26.7;

/// A control change on MIDI channel 0.
fn control(controller: u8, value: u8) -> Message<'static> {
    Message::Channel(ChannelMessage::new(status::CONTROL_CHANGE, 0, controller, value))
}

/// A pass-through on channel 3 with `blocks` of delay, given `controls`.
fn effect(blocks: u8, controls: &[(u8, u8)]) -> AnyEffect<Vec<i16>, Vec<i32>> {
    let setup = [ChannelMessage::new(status::CONTROL_CHANGE, 0, DELAY_BLOCKS, blocks)];
    let storage = Family::PassThrough.storage(&setup);
    let mut effect =
        AnyEffect::new(Family::PassThrough, &setup, vec![0; storage.cells], vec![0; storage.words]).unwrap();
    for &(controller, value) in controls {
        effect.midi(&control(controller, value));
    }
    effect
}

/// The fastest of [`RUNS`] runs of [`BLOCKS`] blocks of `effect` from
/// `taps`, per block, in microseconds.
fn cost(mut effect: AnyEffect<Vec<i16>, Vec<i32>>, taps: &[Vec<i16>; 3]) -> f64 {
    let taps = [&taps[0][..], &taps[1][..], &taps[2][..], &[][..]];
    let mut out = [0_i16; BLOCK];
    // Settle every slew first.
    for _ in 0..100 {
        effect.render(&taps, &mut out);
    }
    (0..RUNS)
        .map(|_| {
            let started = Instant::now();
            for _ in 0..BLOCKS {
                effect.render(black_box(&taps), &mut out);
                black_box(&out);
            }
            started.elapsed().as_secs_f64() * 1_000_000.0 / BLOCKS as f64
        })
        .fold(f64::INFINITY, f64::min)
}

// Verifies DEC-7769, effects.md EFX-17 (TODO-7797 item 14): the path's
// cost a pulled block, timed in four cases (nothing heard; silent taps on
// three heard channels, the idle path; three sounding channels as a send;
// the same as an insert at mix 64 behind a delay), each held to the budget
// and printed beside the writer's oldvga figures.
#[test]
#[cfg_attr(
    any(debug_assertions, all(target_os = "linux", not(target_arch = "x86_64"))),
    ignore = "it measures a release build run natively: run it with --release on the machine itself; the full gate runs the Arm and RISC-V Linux targets' tests under qemu-user (scripts/build-targets.sh), whose wall time measures the emulator"
)]
fn the_paths_cost_a_block() {
    let silent: [Vec<i16>; 3] = [vec![0; BLOCK], vec![0; BLOCK], vec![0; BLOCK]];
    let sounding: [Vec<i16>; 3] = core::array::from_fn(|channel| {
        (0..BLOCK).map(|sample| i16::try_from((sample * 211 + channel * 97) % 2_001).unwrap() - 1_000).collect()
    });
    let heard = [(20, 127), (21, 100), (22, 64)];
    // A vector: an effect of any family is held in place, and with every
    // family built it is kilobytes.
    let cases = vec![
        ("idle, nothing heard", effect(0, &[]), &silent, 0.035),
        ("silent taps on three heard channels", effect(0, &heard), &silent, 0.222),
        ("three sounding channels as a send", effect(0, &heard), &sounding, 4.27),
        (
            "the same as an insert at mix 64 with a delay",
            effect(3, &[(20, 127), (21, 100), (22, 64), (24, 7), (25, 64)]),
            &sounding,
            4.57,
        ),
    ];
    for (name, effect, taps, oldvga) in cases {
        let microseconds = cost(effect, taps);
        println!(
            "{name}: {microseconds:.3} µs a block ({:.3} % of the block's {BLOCK_MICROSECONDS:.0} µs); oldvga {oldvga} µs",
            microseconds / BLOCK_MICROSECONDS * 100.0
        );
        assert!(microseconds < BUDGET_MICROSECONDS, "{name}: {microseconds} µs");
    }
}
