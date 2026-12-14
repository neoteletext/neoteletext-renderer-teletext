//! What the tests of synth808 share: an instrument with a patch, striking
//! a drum, reading each circuit's output from the probe, and the measures
//! the circuit reference uses (`synthesizer-reference/tr-808/validation/models/wavetools.py`):
//! peak to peak, decay to a tenth over 5 ms windows, and frequency, in
//! f64. Each test file includes it as a module; by itself it tests
//! nothing.

// Without the feature there is nothing here to test.
#![cfg(feature = "synth808")]
#![allow(
    dead_code,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::missing_panics_doc,
    clippy::trivially_copy_pass_by_ref,
    reason = "test support in f64, of which each test file uses a part"
)]

use neoteletext_audio_devices::SAMPLE_RATE;
use neoteletext_audio_devices::synth808::law::VOLT;
use neoteletext_audio_devices::synth808::{Circuit, Patch, Probe, synth808};

/// The output rate as f64.
pub const RATE: f64 = SAMPLE_RATE as f64;
/// MIDI status: note on.
pub const NOTE_ON: u8 = 0x90;
/// Note off.
pub const NOTE_OFF: u8 = 0x80;
/// Control change.
pub const CONTROL: u8 = 0xb0;
/// Program change.
pub const PROGRAM: u8 = 0xc0;
/// Pitch bend.
pub const PITCH_BEND: u8 = 0xe0;
/// The highest velocity that is not accented, and the lowest that is
/// (DEC-7774 item 6: accented from 100).
pub const PLAIN: u8 = 99;
/// See [`PLAIN`].
pub const ACCENTED: u8 = 100;
/// The top velocity.
pub const FULL_VELOCITY: u8 = 127;

/// One key of each of the sixteen drums (DEC-7774 item 6).
pub mod key {
    /// Bass drum, 36 Bass Drum 1.
    pub const BASS_DRUM: u8 = 36;
    /// Rim shot, 37 Side Stick.
    pub const RIM_SHOT: u8 = 37;
    /// Snare, 38 Acoustic Snare.
    pub const SNARE: u8 = 38;
    /// Hand clap, 39.
    pub const HAND_CLAP: u8 = 39;
    /// Low tom, 41 Low Floor Tom.
    pub const LOW_TOM: u8 = 41;
    /// Closed hi-hat, 42.
    pub const CLOSED_HAT: u8 = 42;
    /// Mid tom, 45 Low Tom.
    pub const MID_TOM: u8 = 45;
    /// Open hi-hat, 46.
    pub const OPEN_HAT: u8 = 46;
    /// High tom, 48 Hi-Mid Tom.
    pub const HIGH_TOM: u8 = 48;
    /// Cymbal, 49 Crash Cymbal 1.
    pub const CYMBAL: u8 = 49;
    /// Cowbell, 56.
    pub const COWBELL: u8 = 56;
    /// High conga, 62 Mute Hi Conga.
    pub const HIGH_CONGA: u8 = 62;
    /// Mid conga, 63 Open Hi Conga.
    pub const MID_CONGA: u8 = 63;
    /// Low conga, 64.
    pub const LOW_CONGA: u8 = 64;
    /// Maracas, 70.
    pub const MARACAS: u8 = 70;
    /// Claves, 75.
    pub const CLAVES: u8 = 75;
    /// Every one, with the circuit it strikes.
    pub const ALL: [u8; 16] = [
        BASS_DRUM, RIM_SHOT, SNARE, HAND_CLAP, LOW_TOM, CLOSED_HAT, MID_TOM, OPEN_HAT, HIGH_TOM, CYMBAL, COWBELL,
        HIGH_CONGA, MID_CONGA, LOW_CONGA, MARACAS, CLAVES,
    ];
}

/// Samples in so many seconds at the output rate.
#[must_use]
pub fn samples(seconds: f64) -> usize {
    (seconds * RATE).round() as usize
}

/// An instrument at rest with `patch`.
#[must_use]
pub fn instrument(patch: &Patch) -> synth808 {
    let mut synth808 = synth808::new();
    synth808.set_patch(patch);
    synth808
}

/// Renders so many seconds of the output, each sample over full scale.
pub fn render(synth808: &mut synth808, seconds: f64) -> Vec<f64> {
    let mut out = vec![0i16; samples(seconds)];
    synth808.render(&mut out);
    out.iter().map(|&sample| f64::from(sample) / 32_768.0).collect()
}

/// Renders so many seconds a sample at a time, giving the probe after
/// each sample.
pub fn probes(synth808: &mut synth808, seconds: f64) -> Vec<Probe> {
    let mut one = [0i16; 1];
    (0..samples(seconds))
        .map(|_| {
            synth808.render(&mut one);
            synth808.probe()
        })
        .collect()
}

/// A probe's value in volts.
#[must_use]
pub fn volts(value: i32) -> f64 {
    f64::from(value) / f64::from(VOLT)
}

/// One circuit's output, in volts, from a run of probes.
#[must_use]
pub fn circuit(probes: &[Probe], circuit: Circuit) -> Vec<f64> {
    probes.iter().map(|probe| volts(probe.outputs[circuit.index()])).collect()
}

/// The circuit a key strikes.
#[must_use]
pub fn circuit_of(key: u8) -> Circuit {
    neoteletext_audio_devices::synth808::interface::drum_of_key(key).expect("a key of the drum map").circuit()
}

/// One key struck at `velocity` on an instrument at rest with `patch`;
/// its circuit's output for `seconds`, in volts.
#[must_use]
pub fn hit(patch: &Patch, key: u8, velocity: u8, seconds: f64) -> Vec<f64> {
    let mut synth808 = instrument(patch);
    synth808.event(NOTE_ON, key, velocity);
    circuit(&probes(&mut synth808, seconds), circuit_of(key))
}

/// The patch with one knob turned.
#[must_use]
pub fn with(place: usize, value: u8) -> Patch {
    Patch::DEFAULT.with(place, value)
}

/// The largest value less the smallest.
#[must_use]
pub fn peak_to_peak(signal: &[f64]) -> f64 {
    let (low, high) =
        signal.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), &value| (low.min(value), high.max(value)));
    if signal.is_empty() { 0.0 } else { high - low }
}

/// The largest magnitude.
#[must_use]
pub fn peak(signal: &[f64]) -> f64 {
    signal.iter().fold(0.0f64, |peak, &value| peak.max(value.abs()))
}

/// The root mean square.
#[must_use]
pub fn rms(signal: &[f64]) -> f64 {
    if signal.is_empty() {
        return 0.0;
    }
    (signal.iter().map(|value| value * value).sum::<f64>() / signal.len() as f64).sqrt()
}

/// The width of the windows the circuit reference measures decays over:
/// 5 ms (`wavetools.py`, `window_peak_to_peak`).
pub const WINDOW: f64 = 0.005;

/// Peak to peak in windows of `width` seconds, back to back from the
/// first sample.
#[must_use]
pub fn windows(signal: &[f64], width: f64) -> Vec<f64> {
    signal.chunks(samples(width).max(1)).map(peak_to_peak).collect()
}

/// The time from the first sample to the end of the last 5 ms window
/// whose peak to peak is at least a tenth of the largest window's, in
/// seconds: the circuit reference's "decay to 1/10"
/// (`wavetools.py`, `decay_to_tenth_windows`).
#[must_use]
pub fn decay_to_tenth(signal: &[f64]) -> f64 {
    let windows = windows(signal, WINDOW);
    let largest = windows.iter().copied().fold(0.0, f64::max);
    let last = windows.iter().rposition(|&window| window >= largest / 10.0).unwrap_or(0);
    (last + 1) as f64 * WINDOW
}

/// The frequency of the strongest component of `signal` between `low`
/// and `high` hertz: the peak of its Hann-windowed spectrum, searched in
/// steps of a tenth of a hertz.
#[must_use]
pub fn spectral_peak(signal: &[f64], low: f64, high: f64) -> f64 {
    let length = signal.len();
    let windowed: Vec<f64> = signal
        .iter()
        .enumerate()
        .map(|(index, value)| {
            let hann = 0.5 - 0.5 * (2.0 * std::f64::consts::PI * index as f64 / length as f64).cos();
            value * hann
        })
        .collect();
    let mut best = (low, 0.0);
    let mut hertz = low;
    while hertz <= high {
        let power = power_at(&windowed, hertz);
        if power > best.1 {
            best = (hertz, power);
        }
        hertz += 0.1;
    }
    best.0
}

/// The power of `signal` at `hertz`: the square of its discrete Fourier
/// transform's magnitude there.
#[must_use]
pub fn power_at(signal: &[f64], hertz: f64) -> f64 {
    let step = 2.0 * std::f64::consts::PI * hertz / RATE;
    let (mut real, mut imaginary) = (0.0, 0.0);
    for (index, value) in signal.iter().enumerate() {
        let phase = step * index as f64;
        real += value * phase.cos();
        imaginary -= value * phase.sin();
    }
    real * real + imaginary * imaginary
}

/// The times of every crossing of zero, either way, each placed between
/// its two samples, in samples.
#[must_use]
pub fn crossings(signal: &[f64]) -> Vec<f64> {
    signal
        .windows(2)
        .enumerate()
        .filter(|(_, pair)| (pair[0] < 0.0) != (pair[1] < 0.0))
        .map(|(index, pair)| index as f64 + pair[0] / (pair[0] - pair[1]))
        .collect()
}

/// The frequency at `seconds` into `signal`, from the half cycle that
/// holds it: the reference's `half_cycle_frequencies`, read at a time.
#[must_use]
pub fn frequency_at(signal: &[f64], seconds: f64) -> f64 {
    let at = seconds * RATE;
    let crossings = crossings(signal);
    crossings
        .windows(2)
        .find(|pair| pair[0] <= at && at < pair[1])
        .map_or(f64::NAN, |pair| RATE / (2.0 * (pair[1] - pair[0])))
}

/// The mean frequency from the crossings of zero between `from` and `to`
/// seconds.
#[must_use]
pub fn frequency_between(signal: &[f64], from: f64, to: f64) -> f64 {
    let crossings: Vec<f64> =
        crossings(signal).into_iter().filter(|&time| time >= from * RATE && time < to * RATE).collect();
    match (crossings.first(), crossings.last()) {
        (Some(first), Some(last)) if crossings.len() > 2 => {
            (crossings.len() - 1) as f64 * RATE / (2.0 * (last - first))
        }
        _ => f64::NAN,
    }
}

/// `value` within `share` of `expected`, either way.
#[must_use]
pub fn near(value: f64, expected: f64, share: f64) -> bool {
    (value - expected).abs() <= expected.abs() * share
}

/// A level ratio in decibels.
#[must_use]
pub fn decibels(ratio: f64) -> f64 {
    20.0 * ratio.log10()
}

/// One cycle of a tone, between two rising crossings of zero.
#[derive(Clone, Copy, Debug)]
pub struct Cycle {
    /// Its middle, in seconds from the first sample.
    pub middle: f64,
    /// Its frequency, in hertz.
    pub hertz: f64,
    /// Its peak to peak.
    pub height: f64,
}

/// Every cycle of `signal` between rising crossings of zero: the
/// reference's `cycles`.
#[must_use]
pub fn cycles(signal: &[f64]) -> Vec<Cycle> {
    let rising: Vec<f64> = signal
        .windows(2)
        .enumerate()
        .filter(|(_, pair)| pair[0] < 0.0 && pair[1] >= 0.0)
        .map(|(index, pair)| index as f64 + pair[0] / (pair[0] - pair[1]))
        .collect();
    rising
        .windows(2)
        .map(|pair| {
            let span = &signal[pair[0].ceil() as usize..=(pair[1].floor() as usize).min(signal.len() - 1)];
            Cycle {
                middle: pair[0].midpoint(pair[1]) / RATE,
                hertz: RATE / (pair[1] - pair[0]),
                height: peak_to_peak(span),
            }
        })
        .collect()
}

/// The frequency of the cycle whose middle is nearest `seconds`: the
/// reference's `frequency_near`.
#[must_use]
pub fn cycle_frequency_near(signal: &[f64], seconds: f64) -> f64 {
    cycles(signal)
        .into_iter()
        .min_by(|first, second| (first.middle - seconds).abs().total_cmp(&(second.middle - seconds).abs()))
        .map_or(f64::NAN, |cycle| cycle.hertz)
}

/// The time to the middle of the last cycle whose peak to peak is at
/// least a tenth of the largest cycle's, in seconds: the reference's
/// `decay_to_tenth` over cycles.
#[must_use]
pub fn cycle_decay_to_tenth(signal: &[f64]) -> f64 {
    let cycles = cycles(signal);
    let largest = cycles.iter().map(|cycle| cycle.height).fold(0.0, f64::max);
    cycles.iter().filter(|cycle| cycle.height >= largest / 10.0).map(|cycle| cycle.middle).fold(0.0, f64::max)
}
