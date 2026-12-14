//! synthD's rectangular waves on every key of a five-octave keyboard,
//! through a filter that follows the keys: each key sounds its pitch, at
//! the level of its neighbours, with no offset but the wave's own.
//!
//! The music player's HOLLOW sound (oscillator 1's square at 8', the
//! CUTOFF FREQUENCY dial at 1.5, EMPHASIS 1.5, both KEYBOARD CONTROL
//! switches on) sounded no B: on each, the cutoff stood a few units below
//! a whole octave, where the exponential converter wrapped to nothing, and
//! the ladder closed and held what it had (TODO-8182).

// Without the feature there is nothing here to test.
#![cfg(feature = "synthd")]
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "a test"
)]

#[path = "synthd_support.rs"]
mod support;

use neoteletext_audio_devices::synthd::{Patch, SynthD, Waveform, law};
use support::{NOTE_OFF, NOTE_ON, RATE, cents, instrument, render, rms, samples};

/// The keys played: C2 to C7, the five octaves the family document's
/// keyboard covers and more than the instrument modelled's 44 keys.
const KEYS: core::ops::RangeInclusive<u8> = 36..=96;
/// The key whose level and offset every other is held to.
const REFERENCE_KEY: u8 = law::PITCH_KEY;
/// How long the key below is held before the key measured, in seconds:
/// the filter is then moving, as it was in the music player when a B
/// followed another key.
const BEFORE: f64 = 0.25;
/// How long the key measured is held, and the part measured, in seconds:
/// after the loudness contour's decay of 200 ms has settled.
const HELD: f64 = 0.9;
const MEASURED_FROM: f64 = 0.4;
/// SD-5: every key within a cent of its equal-tempered MIDI pitch.
const CENTS_ALLOWED: f64 = 1.0;
/// How far a key's level may lie from the reference key's, in decibels:
/// the filter follows the keys wholly, so every key passes the same
/// share of its harmonics, and the oscillators' level does not change
/// with pitch. The fault left the Bs 30 dB down.
const LEVEL_ALLOWED: f64 = 3.0;
/// How far a key's mean may lie from the reference key's, as a share of
/// full scale. A wide or narrow wave has an offset of its own, which the
/// mixer's coupling takes away slowly and alike on every key; the fault
/// held the ladder still at about 0.063.
const OFFSET_ALLOWED: f64 = 0.01;

/// The HOLLOW sound with oscillator 1's waveform at `waveform`.
fn hollow(waveform: Waveform) -> Patch {
    let mut patch = Patch::DEFAULT;
    patch.oscillators[0].waveform = waveform;
    patch.cutoff = 150;
    patch.emphasis = 15;
    patch.keyboard_control = [true, true];
    patch.loudness_contour.decay = 200;
    patch.loudness_contour.sustain = 85;
    patch.decay_on = true;
    patch
}

/// The key's equal-tempered MIDI pitch (SD-5).
fn tuned(key: u8) -> f64 {
    440.0 * ((f64::from(key) - f64::from(law::PITCH_KEY)) / 12.0).exp2()
}

/// The frequency of a rectangular wave from the times of its rising
/// crossings of the middle between its lowest and highest, each placed
/// between two samples: a narrow wave spends little of its cycle above
/// its mean, so the mean is no place to count from. Nothing for a signal
/// that does not cross twice.
fn rectangle_pitch(signal: &[f64]) -> f64 {
    let lowest = signal.iter().copied().fold(f64::INFINITY, f64::min);
    let highest = signal.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let middle = f64::midpoint(lowest, highest);
    // A crossing counts only after the wave has been well below the
    // middle, so that ringing beside an edge does not count twice.
    let armed_below = lowest + (highest - lowest) / 4.0;
    let (mut first, mut last, mut count, mut armed) = (None, 0.0, 0usize, false);
    for (index, pair) in signal.windows(2).enumerate() {
        if pair[0] < armed_below {
            armed = true;
        }
        if armed && pair[0] < middle && pair[1] >= middle {
            armed = false;
            last = index as f64 + (middle - pair[0]) / (pair[1] - pair[0]);
            first.get_or_insert(last);
            count += 1;
        }
    }
    match first {
        Some(first) if count > 1 && last > first => (count - 1) as f64 * RATE / (last - first),
        _ => 0.0,
    }
}

/// What one key sounds, after the key below it: its pitch in hertz, its
/// level without its offset, and its offset.
fn sounded(patch: &Patch, key: u8) -> (f64, f64, f64) {
    let mut synthd: SynthD = instrument(patch);
    let below = key - 1;
    synthd.event(NOTE_ON, below, 100);
    let _ = render(&mut synthd, BEFORE);
    synthd.event(NOTE_OFF, below, 0);
    synthd.event(NOTE_ON, key, 100);
    let signal = render(&mut synthd, HELD);
    let part = &signal[samples(MEASURED_FROM)..];
    let mean = part.iter().sum::<f64>() / part.len() as f64;
    let alternating: Vec<f64> = part.iter().map(|value| value - mean).collect();
    (rectangle_pitch(part), rms(&alternating), mean)
}

/// Every key of [`KEYS`] on one waveform, held to its pitch, the
/// reference key's level and its offset; gives each fault found.
fn faults(waveform: Waveform) -> Vec<String> {
    let patch = hollow(waveform);
    let (_, reference_level, reference_offset) = sounded(&patch, REFERENCE_KEY);
    let mut faults = Vec::new();
    for key in KEYS {
        let (found, level, offset) = sounded(&patch, key);
        let error = cents(tuned(key), found);
        let level_change = 20.0 * (level / reference_level).log10();
        let offset_change = offset - reference_offset;
        println!(
            "{waveform:?} key {key}: {found:.3} Hz for {:.3}, {error:+.3} cents, level {level_change:+.2} dB, offset {offset:+.5}",
            tuned(key)
        );
        if !(error.abs() <= CENTS_ALLOWED
            && level_change.abs() <= LEVEL_ALLOWED
            && offset_change.abs() <= OFFSET_ALLOWED)
        {
            faults.push(format!(
                "key {key}: {error:+.3} cents, level {level_change:+.2} dB, offset {offset_change:+.5} from key {REFERENCE_KEY}'s"
            ));
        }
    }
    faults
}

#[test]
fn every_key_of_the_square_sounds_its_pitch_through_a_filter_that_follows_the_keys() {
    let faults = faults(Waveform::Square);
    assert!(faults.is_empty(), "{faults:#?}");
}

#[test]
fn every_key_of_the_wide_rectangle_sounds_its_pitch_through_a_filter_that_follows_the_keys() {
    let faults = faults(Waveform::Wide);
    assert!(faults.is_empty(), "{faults:#?}");
}

#[test]
fn every_key_of_the_narrow_rectangle_sounds_its_pitch_through_a_filter_that_follows_the_keys() {
    let faults = faults(Waveform::Narrow);
    assert!(faults.is_empty(), "{faults:#?}");
}
