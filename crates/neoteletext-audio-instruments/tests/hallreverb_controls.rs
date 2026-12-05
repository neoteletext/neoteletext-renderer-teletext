//! The hall reverb's controls, storage and silence (DEC-7771 version 3;
//! `~/devel/synthesizer-reference/reverb/design.md` sections 5 to 9):
//! the size held fixed at 0.80, so that controller 104 is taken and
//! changes nothing; the pre-delay and the early reflections at their times
//! to a sample (figure 4), and none of the early reflections sooner than
//! 16 ms after the input at any pre-delay, crossfades included (the second
//! live patent DEC-7771 version 3 keeps clear of); the storage; and exact
//! silence within the kernel's own tail bound for the longest tails, which
//! the fuzz target `audio_effects` cannot reach (its renders are shorter
//! than the reverb's tail).
//!
//! Every test here verifies REQ-7815, the effects of the audio profile, as
//! well as the record or figure its own comment names.

// Without the feature there is no reverb.
#![cfg(feature = "hallreverb")]
#![allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::print_stdout,
    reason = "a test reports a failure by panicking, on data it built to a known size, measured in f64, and prints its figures"
)]

mod hallreverb_support;

use hallreverb_support::{
    RATE, Reverb, bass_multiple, decay_seconds, impulse, last_sound, noise_burst, render, render_changing, reverb,
};
use neoteletext_audio_instruments::SAMPLE_RATE;
use neoteletext_audio_instruments::effects::hallreverb::design::{EARLIEST_TAP, PRE_DELAY_CELLS, TAPS, WORDS};
use neoteletext_audio_instruments::effects::hallreverb::laws;
use neoteletext_audio_instruments::effects::{FULL_SCALE, Kernel, Storage};
use neoteletext_audio_instruments::midi::{ChannelMessage, Outcome, status};

/// The output rate.
const RATE_USIZE: usize = SAMPLE_RATE as usize;

/// Samples in a millisecond.
const PER_MS: f64 = RATE / 1_000.0;

/// The fixed size.
///
/// Source: DEC-7771 version 3, "The size control" ("build with the size
/// fixed at its default, 0.80").
const SIZE: f64 = 0.80;

/// The early reflections' times after the pre-delay at full size, in
/// milliseconds, and their gains.
///
/// Source: design.md section 5 ("7.1, 11.9, 17.3, 23.9, 31.1, 41.3, 53.9
/// and 70.1 ms times the size, with gains 0.84, −0.71, 0.62, −0.55, 0.47,
/// −0.39, 0.33 and −0.27").
const TAP_MS: [f64; TAPS] = [7.1, 11.9, 17.3, 23.9, 31.1, 41.3, 53.9, 70.1];
/// See [`TAP_MS`].
const TAP_GAINS: [f64; TAPS] = [0.84, -0.71, 0.62, -0.55, 0.47, -0.39, 0.33, -0.27];

/// The earliest an early reflection may come after the input, in
/// milliseconds.
///
/// Source: DEC-7771 version 3, "The early reflections, and a second live
/// patent" ("no early tap comes sooner than 16 ms after the input").
const EARLIEST_MS: f64 = 16.0;

/// The longest pre-delay, in milliseconds.
///
/// Source: design.md section 6, controller 103 ("500 ms × (v ÷ 127)²").
const PRE_DELAY_MOST_MS: f64 = 500.0;

/// The pre-delay value `value` asks, in samples, by the design's law,
/// unrounded.
fn pre_delay_samples(value: u8) -> f64 {
    PRE_DELAY_MOST_MS * (f64::from(value) / 127.0).powi(2) * PER_MS
}

// Verifies DEC-7771, design.md section 7 and DEC-7771 version 3 ("less at
// the fixed size 0.80"): the reverb asks the same storage for every setup,
// the pre-delay line's 16-bit cells and the lines', their all-passes' and
// the diffusers' 32-bit words, 222,674 bytes, under the design's 265,080 at
// size 1 and far within the path's one bound; and refuses storage a cell
// or a word too few or too many.
#[test]
fn the_storage_is_fixed_at_size_four_fifths_and_refused_at_any_other_size() {
    let storage = Reverb::storage(&());
    assert_eq!(storage, Storage { cells: PRE_DELAY_CELLS as usize, words: WORDS as usize });
    assert_eq!(storage.bytes(), Some(222_674));
    assert!(storage.bytes().is_some_and(|bytes| bytes < 265_080));
    assert!(storage.bytes().is_some_and(|bytes| bytes <= neoteletext_audio_instruments::effects::MOST_EFFECT_BYTES));
    let (cells, words) = (storage.cells, storage.words);
    for (cells, words) in [(cells - 1, words), (cells + 1, words), (cells, words - 1), (cells, words + 1), (0, 0)] {
        assert!(Reverb::new(&(), vec![0; cells], vec![0; words]).is_none(), "{cells} cells and {words} words taken");
    }
    assert!(Reverb::new(&(), vec![0; cells], vec![0; words]).is_some());
}

// Verifies DEC-7771 version 3, "The size control" (proposed: "controller
// 104 is accepted and changes nothing"): set to every value before the
// first sample, controller 104 is applied and remembered, and the impulse
// response is the default's sample for sample.
#[test]
fn controller_104_at_any_value_is_taken_and_changes_no_sample() {
    let length = RATE_USIZE / 10;
    let plain = render(&mut reverb(&[]), &impulse(), length);
    assert!(plain.iter().any(|&sample| sample != 0), "the response sounds");
    for value in 0..=127 {
        let mut kernel = reverb(&[]);
        assert_eq!(kernel.control(laws::SIZE, value), Outcome::Applied);
        assert_eq!(kernel.setting(laws::SIZE), value);
        assert_eq!(render(&mut kernel, &impulse(), length), plain, "size {value} changed the sound");
    }
}

// Verifies DEC-7771 version 3, "The size control": turned while the reverb
// sounds, from one end to the other and back, controller 104 changes no
// sample, and leaves the early reflections' times as they were.
#[test]
fn controller_104_turned_under_a_sounding_tail_changes_no_sample() {
    let length = RATE_USIZE / 2;
    let burst = noise_burst(RATE_USIZE / 20);
    let plain = render(&mut reverb(&[]), &burst, length);
    let mut kernel = reverb(&[]);
    let times = kernel.early_times();
    let turned = render_changing(
        &mut kernel,
        &burst,
        length,
        &[(1_000, laws::SIZE, 0), (5_000, laws::SIZE, 127), (9_999, laws::SIZE, 64), (20_000, laws::SIZE, 1)],
    );
    assert_eq!(turned, plain);
    assert_eq!(kernel.early_times(), times);
}

/// The early reflections alone of an impulse at pre-delay value
/// `pre_delay`: the response with the early level at 127 less the response
/// with it at 0, which differ by the reflections and nothing else (they go
/// to the output only, design.md section 2 item 3).
fn early_reflections(pre_delay: u8) -> Vec<i32> {
    // Past the last tap (56.1 ms after the taps' start) by a few ms.
    let length = (laws::pre_delay(pre_delay) as usize).max(EARLIEST_TAP as usize) + 3 * RATE_USIZE / 50;
    let with = render(&mut reverb(&[(laws::PRE_DELAY, pre_delay), (laws::EARLY_LEVEL, 127)]), &impulse(), length);
    let without = render(&mut reverb(&[(laws::PRE_DELAY, pre_delay), (laws::EARLY_LEVEL, 0)]), &impulse(), length);
    with.iter().zip(&without).map(|(with, without)| with - without).collect()
}

// Verifies DEC-7771, design.md section 9 figure 4 (the early taps at their
// times to within one sample) and section 5 (their gains, alternating in
// sign), with DEC-7771 version 3's rule ("no early tap comes sooner than
// 16 ms after the input ... moving all eight taps later together when the
// pre-delay is short"): at every pre-delay value, the early reflections
// of an impulse are exactly eight samples, each within one sample of
// `max(pre-delay, 16 ms − 7.1 ms × 0.80) + t × 0.80` by the design's
// figures, each of its tap's gain within 1 %; and the whole response,
// network and reflections, is silent for the first 16 ms.
#[test]
fn at_every_pre_delay_the_eight_early_taps_are_at_their_times_and_none_before_16_ms() {
    let earliest_start = EARLIEST_MS * PER_MS - TAP_MS[0] * SIZE * PER_MS;
    for pre_delay in 0..=127 {
        let reflections = early_reflections(pre_delay);
        let heard: Vec<(usize, i32)> =
            reflections.iter().copied().enumerate().filter(|&(_, sample)| sample != 0).collect();
        assert_eq!(heard.len(), TAPS, "pre-delay {pre_delay}: {heard:?}");
        let start = pre_delay_samples(pre_delay).max(earliest_start);
        for ((place, sample), (ms, gain)) in heard.iter().zip(TAP_MS.iter().zip(TAP_GAINS)) {
            let expected = start + ms * SIZE * PER_MS;
            assert!(
                (*place as f64 - expected).abs() <= 1.0,
                "pre-delay {pre_delay}: a tap at {place}, the design's at {expected:.2}"
            );
            assert!(*place >= EARLIEST_TAP as usize, "pre-delay {pre_delay}: a tap at {place}");
            let measured = f64::from(*sample) / f64::from(FULL_SCALE);
            assert!((measured - gain).abs() <= 0.01 * gain.abs(), "pre-delay {pre_delay}: gain {measured}, not {gain}");
        }
        let whole = render(
            &mut reverb(&[(laws::PRE_DELAY, pre_delay), (laws::EARLY_LEVEL, 127)]),
            &impulse(),
            EARLIEST_TAP as usize,
        );
        assert!(whole.iter().all(|&sample| sample == 0), "pre-delay {pre_delay}: sound within 16 ms");
    }
}

// Verifies DEC-7771, design.md section 9 figure 4 (the pre-delay at its
// time to within one sample): the pre-delay law gives every value's time
// to the nearest sample of `500 ms × (v ÷ 127)²`; and with the modulation
// still (depth 0) and no early reflections, so that the network is time
// invariant, an impulse response at a pre-delay is the response at none,
// later by exactly that many samples, sample for sample, and silent
// before.
#[test]
fn the_pre_delay_delays_the_network_by_its_time_exactly() {
    for value in 0..=127 {
        let samples = f64::from(laws::pre_delay(value));
        assert!((samples - pre_delay_samples(value)).abs() <= 0.5, "pre-delay {value}: {samples} samples");
    }
    let length = RATE_USIZE / 2;
    let still = [(laws::DEPTH, 0), (laws::EARLY_LEVEL, 0)];
    let at = |pre_delay: u8, length: usize| {
        let mut settings = still.to_vec();
        settings.push((laws::PRE_DELAY, pre_delay));
        render(&mut reverb(&settings), &impulse(), length)
    };
    let none = at(0, length);
    assert!(none.iter().any(|&sample| sample != 0), "the response sounds");
    for value in [1, 10, 25, 64, 127] {
        let delay = laws::pre_delay(value) as usize;
        let delayed = at(value, length + delay);
        assert!(delayed[..delay].iter().all(|&sample| sample == 0), "pre-delay {value}: sound before its time");
        assert_eq!(delayed[delay..], none[..], "pre-delay {value}");
    }
}

/// The pre-delay values the crossfade test moves between: both ends, the
/// default, and those about the 16 ms rule's edge (17 to 19 put the first
/// tap either side of 16 ms by the design's law alone).
const CROSSFADE_VALUES: [u8; 9] = [0, 5, 12, 17, 18, 19, 25, 40, 127];

// Verifies DEC-7771 version 3 ("no early tap comes sooner than 16 ms
// after the input") through the pre-delay's crossfade (design.md section
// 6: every change moves over 5 ms, here from the old read to the new):
// with the early level at 127 and the reverb already sounding, an impulse,
// and the pre-delay moved from each of a set of values to each other, at
// times from 5 ms before the impulse to just before 16 ms after it, so
// that the impulse is in the line during the crossfade, nothing is heard
// until 16 ms after the impulse (768 samples), and the reflections do come
// after.
#[test]
fn no_early_tap_comes_within_16_ms_of_the_input_while_the_pre_delay_crossfades() {
    let lead = RATE_USIZE / 50;
    let length = lead + EARLIEST_TAP as usize;
    let mut input = vec![0; lead];
    input.push(FULL_SCALE);
    let offsets: Vec<isize> = (-240..760).step_by(40).chain([767]).collect();
    let mut cases = 0;
    for &from in &CROSSFADE_VALUES {
        for &to in CROSSFADE_VALUES.iter().filter(|&&to| to != from) {
            for &offset in &offsets {
                let change = (lead.cast_signed() + offset).cast_unsigned();
                let mut kernel = reverb(&[(laws::PRE_DELAY, from), (laws::EARLY_LEVEL, 127)]);
                let out = render_changing(&mut kernel, &input, length, &[(change, laws::PRE_DELAY, to)]);
                assert!(
                    out.iter().all(|&sample| sample == 0),
                    "from {from} to {to} at {offset} samples: sound at {:?}, within 16 ms of the impulse",
                    out.iter().position(|&sample| sample != 0).map(|place| place - lead)
                );
                cases += 1;
            }
        }
    }
    // Not vacuous: the reflections come once 16 ms have passed.
    let mut kernel = reverb(&[(laws::PRE_DELAY, 0), (laws::EARLY_LEVEL, 127)]);
    let out = render_changing(&mut kernel, &input, length + 1, &[(lead, laws::PRE_DELAY, 17)]);
    assert_ne!(out[length], 0, "no reflection at 16 ms");
    println!("{cases} crossfades, none heard within 16 ms of the impulse");
}

// Verifies DEC-7771 design.md section 6 ("Note messages and program
// changes are passed over"): a note on, a note off and a pitch bend are
// passed over and change no sample; a controller past the reverb's own
// (111) and a value past 127 are passed over.
#[test]
fn notes_and_unknown_controllers_are_passed_over_and_change_nothing() {
    let length = RATE_USIZE / 10;
    let plain = render(&mut reverb(&[]), &impulse(), length);
    let mut kernel = reverb(&[]);
    for message in [
        ChannelMessage::new(status::NOTE_ON, 0, 60, 100),
        ChannelMessage::new(status::NOTE_OFF, 0, 60, 0),
        ChannelMessage::new(status::PITCH_BEND, 0, 0, 0),
    ] {
        assert_eq!(kernel.note(message), Outcome::PassedOver, "{message:?}");
    }
    assert_eq!(kernel.control(laws::LOW_CUT + 1, 64), Outcome::PassedOver);
    assert_eq!(kernel.control(laws::DECAY, 128), Outcome::PassedOver);
    assert_eq!(kernel.setting(laws::DECAY), laws::DEFAULTS[0]);
    assert_eq!(render(&mut kernel, &impulse(), length), plain);
}

// Verifies DEC-7771, design.md section 8 ("Idle ... no time limit is
// placed on a tail") and section 9 figure 6, for the longest tail the
// controls can make, which the fuzz target `audio_effects` cannot reach:
// decay 60 s with bass 2 (the low band 120 s), after ten seconds of
// full-scale noise. The kernel's own tail bound, read once the input has
// ended, is never passed: the last sample that is not zero comes before it
// (measured 1.06 slowest-band decay times, 128 s, against a bound of
// 5.04, 604 s), the kernel is then idle, and an idle reverb gives zeros.
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "it renders 3 minutes of reverb, too slow in a debug build: run it with --release"
)]
fn the_longest_tail_ends_at_exact_zero_within_its_bound_then_idles() {
    let burst_length = 10 * RATE_USIZE;
    let mut kernel = reverb(&[(laws::DECAY, 126), (laws::BASS, 127)]);
    let slowest = decay_seconds(126) * bass_multiple(127);
    let mut out = render(&mut kernel, &noise_burst(burst_length), burst_length);
    let bound = kernel.tail().expect("a finite decay has a tail") as usize;
    let mut rendered = 0;
    while !kernel.is_idle() && rendered <= bound {
        let block = render(&mut kernel, &[], RATE_USIZE);
        rendered += block.len();
        out.extend(block);
    }
    let last = last_sound(&out).expect("it sounded").saturating_sub(burst_length);
    println!(
        "slowest band {slowest:.0} s: last sound {:.1} s after the input ({:.2} decay times), the bound {:.1} s ({:.2})",
        last as f64 / RATE,
        last as f64 / RATE / slowest,
        bound as f64 / RATE,
        bound as f64 / RATE / slowest
    );
    assert!(kernel.is_idle(), "not idle {rendered} samples after the input");
    assert!(last <= bound, "sound {last} samples after the input, past the bound {bound}");
    assert!(render(&mut kernel, &[], RATE_USIZE).iter().all(|&sample| sample == 0), "an idle reverb sounds");
}

// Verifies DEC-7769 (the path's controller 120, `Kernel::clear`) for the
// reverb, and design.md section 8 ("Controller 120 empties every line"):
// cleared under a full tail, the reverb is idle at once and silent after,
// and then answers an impulse as a new reverb does.
#[test]
fn a_clear_empties_every_line_and_the_reverb_answers_as_new() {
    let length = RATE_USIZE / 2;
    let mut kernel = reverb(&[]);
    let _ = render(&mut kernel, &noise_burst(RATE_USIZE / 4), RATE_USIZE / 2);
    assert!(!kernel.is_idle());
    kernel.clear();
    assert!(kernel.is_idle());
    assert!(render(&mut kernel, &[], length).iter().all(|&sample| sample == 0));
    // A new reverb has not yet sounded, so its settings stand at once;
    // this one moves them, so compare it with one that has sounded too.
    let mut fresh = reverb(&[]);
    let _ = render(&mut fresh, &[], RATE_USIZE / 2 + length);
    assert_eq!(render(&mut kernel, &impulse(), length), render(&mut fresh, &impulse(), length));
}
