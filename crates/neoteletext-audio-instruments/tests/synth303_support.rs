//! What the tests of synth303 share: playing a patch and a few keys,
//! reading the voice's probe, and measuring what comes out, in f64. Each test file includes it as a
//! module; by itself it tests nothing.

// Without the feature there is nothing here to test.
#![cfg(feature = "synth303")]
#![allow(
    dead_code,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::missing_panics_doc,
    clippy::trivially_copy_pass_by_ref,
    reason = "test support in f64, of which each test file uses a part; a patch is passed as the instrument's own set_patch takes it"
)]

use neoteletext_audio_instruments::SAMPLE_RATE;
use neoteletext_audio_instruments::synth303::law::{OCTAVE, RATE as VOICE_RATE};
use neoteletext_audio_instruments::synth303::{Patch, Probe, Synth303};

/// The output rate as f64.
pub const RATE: f64 = SAMPLE_RATE as f64;
/// The voice's rate, four times the output's, as f64.
pub const VOICE: f64 = VOICE_RATE as f64;
/// MIDI status: note on.
pub const NOTE_ON: u8 = 0x90;
/// Note off.
pub const NOTE_OFF: u8 = 0x80;
/// Control change.
pub const CONTROL: u8 = 0xb0;
/// Pitch bend.
pub const PITCH_BEND: u8 = 0xe0;
/// A velocity below the accent's threshold, and one at the top.
pub const PLAIN: u8 = 80;
/// See [`PLAIN`].
pub const ACCENTED: u8 = 127;

/// Samples in so many seconds at the output rate.
#[must_use]
pub fn samples(seconds: f64) -> usize {
    (seconds * RATE).round() as usize
}

/// An instrument playing a patch, at rest.
#[must_use]
pub fn instrument(patch: &Patch) -> Synth303 {
    let mut synth303 = Synth303::new();
    synth303.set_patch(patch);
    synth303
}

/// Renders so many seconds as f64, each sample over full scale.
pub fn render(synth303: &mut Synth303, seconds: f64) -> Vec<f64> {
    let mut out = vec![0i16; samples(seconds)];
    synth303.render(&mut out);
    out.iter().map(|&sample| f64::from(sample) / 32_768.0).collect()
}

/// Renders so many seconds a sample at a time, giving the probe after
/// each sample.
pub fn probes(synth303: &mut Synth303, seconds: f64) -> Vec<Probe> {
    let mut one = [0i16; 1];
    (0..samples(seconds))
        .map(|_| {
            synth303.render(&mut one);
            synth303.probe()
        })
        .collect()
}

/// Renders so many seconds a sample at a time, giving each sample and
/// the probe after it.
pub fn probed(synth303: &mut Synth303, seconds: f64) -> (Vec<f64>, Vec<Probe>) {
    let mut one = [0i16; 1];
    (0..samples(seconds))
        .map(|_| {
            synth303.render(&mut one);
            (f64::from(one[0]) / 32_768.0, synth303.probe())
        })
        .unzip()
}

/// Plays one key of a patch for `held` seconds and `after` more with the
/// key up; gives both parts in one signal.
#[must_use]
pub fn play(patch: &Patch, key: u8, velocity: u8, held: f64, after: f64) -> Vec<f64> {
    let mut synth303 = instrument(patch);
    synth303.event(NOTE_ON, key, velocity);
    let mut signal = render(&mut synth303, held);
    synth303.event(NOTE_OFF, key, 0);
    signal.extend(render(&mut synth303, after));
    signal
}

/// The open filter: CUT OFF FREQ full, RESONANCE and ENV MOD at nothing,
/// the sawtooth, VOLUME full.
#[must_use]
pub fn open() -> Patch {
    Patch { cutoff: 127, resonance: 0, env_mod: 0, ..Patch::DEFAULT }
}

/// A value of the fixed point of octaves (24 bits of fraction) in
/// octaves.
#[must_use]
pub fn octaves(value: i32) -> f64 {
    f64::from(value) / f64::from(OCTAVE)
}

/// A value in Q30 as f64.
#[must_use]
pub fn q30(value: i32) -> f64 {
    f64::from(value) / f64::from(1u32 << 30)
}

/// A value in Q28 as f64.
#[must_use]
pub fn q28(value: i32) -> f64 {
    f64::from(value) / f64::from(1u32 << 28)
}

/// A frequency step at the voice's rate, in hertz.
#[must_use]
pub fn hertz(step: u32) -> f64 {
    f64::from(step) * VOICE / 4_294_967_296.0
}

/// The frequency in hertz of a steady tone, from the times of its rising
/// crossings of its mean, each placed between two samples.
#[must_use]
pub fn pitch(signal: &[f64]) -> f64 {
    let mean = signal.iter().sum::<f64>() / signal.len() as f64;
    let smooth: Vec<f64> = signal.windows(4).map(|window| window.iter().sum::<f64>() / 4.0 - mean).collect();
    let peak = smooth.iter().fold(0.0f64, |peak, &value| peak.max(value.abs()));
    let (mut first, mut last, mut count, mut armed) = (None, 0.0, 0usize, false);
    for (index, pair) in smooth.windows(2).enumerate() {
        // A crossing counts only after the tone has been well below.
        if pair[0] < -0.3 * peak {
            armed = true;
        }
        if armed && pair[0] < 0.0 && pair[1] >= 0.0 {
            armed = false;
            last = index as f64 + pair[0] / (pair[0] - pair[1]);
            first.get_or_insert(last);
            count += 1;
        }
    }
    match first {
        Some(first) if count > 1 => (count - 1) as f64 * RATE / (last - first),
        _ => 0.0,
    }
}

/// The frequency in hertz of a periodic signal near `expected` hertz:
/// the lag, near `cycles` of its periods, at which the signal best
/// matches itself, placed between samples by a parabola through the three
/// best. It needs no crossing, so it holds for the instrument's
/// pulse-like low notes, which the filter's coupling leaves lopsided.
#[must_use]
pub fn frequency(signal: &[f64], expected: f64, cycles: usize) -> f64 {
    let period = RATE / expected;
    let centre = (period * cycles as f64).round() as usize;
    let reach = ((centre as f64) * 0.03).ceil() as usize;
    assert!(
        centre + reach + 2 * period as usize <= signal.len(),
        "too short a signal for {cycles} cycles of {expected} Hz"
    );
    let match_at = |lag: usize| -> f64 {
        signal.iter().zip(&signal[lag..]).map(|(a, b)| a * b).sum::<f64>() / (signal.len() - lag) as f64
    };
    let lags: Vec<usize> = (centre - reach..=centre + reach).collect();
    let scores: Vec<f64> = lags.iter().map(|&lag| match_at(lag)).collect();
    let best = (1..scores.len() - 1).max_by(|&a, &b| scores[a].total_cmp(&scores[b])).unwrap_or(1);
    let (before, at, after) = (scores[best - 1], scores[best], scores[best + 1]);
    let offset = 0.5 * (before - after) / (before - 2.0 * at + after);
    RATE * cycles as f64 / (lags[best] as f64 + offset)
}

/// The interval from one frequency to another in cents.
#[must_use]
pub fn cents(from: f64, to: f64) -> f64 {
    1200.0 * (to / from).log2()
}

/// The root mean square of a signal.
#[must_use]
pub fn rms(signal: &[f64]) -> f64 {
    (signal.iter().map(|value| value * value).sum::<f64>() / signal.len() as f64).sqrt()
}

/// The largest magnitude of a signal.
#[must_use]
pub fn peak(signal: &[f64]) -> f64 {
    signal.iter().fold(0.0f64, |peak, &value| peak.max(value.abs()))
}

/// The first index at or after `from` at which `values` falls to
/// `level` or below, placed between samples; `None` if it never does.
#[must_use]
pub fn falls_to(values: &[f64], from: usize, level: f64) -> Option<f64> {
    (from.max(1)..values.len())
        .find(|&index| values[index] <= level && values[index - 1] > level)
        .map(|index| index as f64 - 1.0 + (values[index - 1] - level) / (values[index - 1] - values[index]))
}
