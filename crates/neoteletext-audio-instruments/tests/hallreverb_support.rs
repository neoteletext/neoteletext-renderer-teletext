//! What the hall reverb's tests share: the kernel at given settings, fed
//! and rendered block by block as the effect path feeds it, and the
//! measures of `~/devel/synthesizer-reference/reverb/design.md` section 9
//! (decay time by band, echo density, the late tail's peakiness), written
//! here after the design session's prototype measures
//! (`provenance/designs/effects-bench/reverb_proto.py`: `band_t60`,
//! `echo_density`, `tail_peakiness`). Each `hallreverb_*.rs` includes this
//! as a module; by itself it tests nothing.

#![cfg(feature = "hallreverb")]
#![allow(
    dead_code,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::missing_panics_doc,
    reason = "test support, of which each test file uses a part"
)]

use std::f64::consts::PI;

use neoteletext_audio_instruments::SAMPLE_RATE;
use neoteletext_audio_instruments::effects::hallreverb::{HallReverb, laws};
use neoteletext_audio_instruments::effects::{CHANNELS, FULL_SCALE, Inputs, Kernel, PULLED_BLOCK_SAMPLES};

/// The output rate, as the measures count time.
pub const RATE: f64 = SAMPLE_RATE as f64;

/// The kernel over storage of its own.
pub type Reverb = HallReverb<Vec<i16>, Vec<i32>>;

/// A reverb with `settings` (controller, value) given before its first
/// sample, as a setup block gives them.
#[must_use]
pub fn reverb(settings: &[(u8, u8)]) -> Reverb {
    let storage = Reverb::storage(&());
    let mut kernel =
        Reverb::new(&(), vec![0; storage.cells], vec![0; storage.words]).expect("the storage the kernel asks for");
    for &(controller, value) in settings {
        let _ = kernel.control(controller, value);
    }
    kernel
}

/// The settings that leave the decay to the bands alone, as the design's
/// figure 1 asks ("bass and damping 1"), with the input's tone wide open
/// and no early reflections, so that an impulse response is the network's
/// own: bass 64 (1.0055), damping 0 (1), early level 0, high cut 127
/// (20 kHz), low cut 0 (20 Hz).
pub const FLAT: [(u8, u8); 5] =
    [(laws::BASS, 64), (laws::DAMPING, 0), (laws::EARLY_LEVEL, 0), (laws::HIGH_CUT, 127), (laws::LOW_CUT, 0)];

/// Renders `length` samples of `kernel` with `input` on channel 0 (silence
/// after its end), in the path's blocks of 128.
pub fn render(kernel: &mut Reverb, input: &[i32], length: usize) -> Vec<i32> {
    let mut out = vec![0; length];
    let mut channels = [[0_i32; PULLED_BLOCK_SAMPLES]; CHANNELS];
    for (index, block) in out.chunks_mut(PULLED_BLOCK_SAMPLES).enumerate() {
        let first = index * PULLED_BLOCK_SAMPLES;
        for (offset, sample) in channels[0].iter_mut().enumerate() {
            *sample = input.get(first + offset).copied().unwrap_or(0);
        }
        kernel.process(&Inputs::new(&channels, block.len()), block);
    }
    out
}

/// One full-scale sample: the impulse the design's figures are measured
/// from.
#[must_use]
pub fn impulse() -> Vec<i32> {
    vec![FULL_SCALE]
}

/// The next sample of white noise at full scale (Marsaglia, "Xorshift
/// RNGs", 2003, the 32-bit shifts 13, 17 and 5).
pub fn noise(state: &mut u32) -> i32 {
    *state ^= *state << 13;
    *state ^= *state >> 17;
    *state ^= *state << 5;
    // A word's top 24 bits, signed: the effect's full scale, 2²³.
    state.cast_signed() >> 8
}

/// `samples` of white noise at full scale.
#[must_use]
pub fn noise_burst(samples: usize) -> Vec<i32> {
    let mut state = 0x2545_f491;
    (0..samples).map(|_| noise(&mut state)).collect()
}

/// The decay time in seconds that decay value `value` sets, by the law
/// the kernel uses (design.md section 6: `0.1 s × 600^(v ÷ 126)`).
#[must_use]
pub fn decay_seconds(value: u8) -> f64 {
    f64::from(laws::samples_of(laws::decay_log2(value).expect("not freeze"))) / RATE
}

/// The decay value nearest `seconds` by the design's law.
#[must_use]
pub fn decay_value(seconds: f64) -> u8 {
    (126.0 * (seconds / 0.1).ln() / 600_f64.ln()).round() as u8
}

/// The bass's multiple at `value` (design.md section 6: `0.5 ×
/// 4^(v ÷ 127)`).
#[must_use]
pub fn bass_multiple(value: u8) -> f64 {
    0.5 * 4_f64.powf(f64::from(value) / 127.0)
}

/// The damping's share at `value` (design.md section 6: `10^(−v ÷ 127)`).
#[must_use]
pub fn damping_share(value: u8) -> f64 {
    10_f64.powf(-f64::from(value) / 127.0)
}

/// A signal in the effect's units as fractions of full scale.
#[must_use]
pub fn float(signal: &[i32]) -> Vec<f64> {
    signal.iter().map(|&sample| f64::from(sample) / f64::from(FULL_SCALE)).collect()
}

/// A biquad section, direct form 1 (Bristow-Johnson, "Cookbook formulae
/// for audio equalizer biquad filter coefficients").
#[derive(Clone, Copy)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
}

impl Biquad {
    /// A low-pass (`high` false) or high-pass at `hertz` with quality `q`.
    fn pass(hertz: f64, q: f64, high: bool) -> Self {
        let omega = 2.0 * PI * hertz / RATE;
        let (sine, cosine) = omega.sin_cos();
        let alpha = sine / (2.0 * q);
        let a0 = 1.0 + alpha;
        let b = if high {
            [f64::midpoint(1.0, cosine), -(1.0 + cosine), f64::midpoint(1.0, cosine)]
        } else {
            [(1.0 - cosine) / 2.0, 1.0 - cosine, (1.0 - cosine) / 2.0]
        };
        Self { b: b.map(|value| value / a0), a: [-2.0 * cosine / a0, (1.0 - alpha) / a0] }
    }

    fn run(self, signal: &mut [f64]) {
        let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
        for sample in signal.iter_mut() {
            let x = *sample;
            let y = self.b[0] * x + self.b[1] * x1 + self.b[2] * x2 - self.a[0] * y1 - self.a[1] * y2;
            (x2, x1, y2, y1) = (x1, x, y1, y);
            *sample = y;
        }
    }
}

/// The qualities of a fourth-order Butterworth filter's two sections.
const BUTTERWORTH_FOURTH: [f64; 2] = [0.541_196_100_146_197, 1.306_562_964_876_376_5];

/// `signal` through an octave band about `centre` (edges at `centre ÷ √2`
/// and `centre × √2`, the upper held below 0.95 of the Nyquist frequency,
/// as the prototype's `band_t60` takes them), each edge a fourth-order
/// Butterworth, run forward and then backward so that the band adds no
/// delay (the prototype's `sosfiltfilt`).
#[must_use]
pub fn octave_band(signal: &[f64], centre: f64) -> Vec<f64> {
    let low = centre / 2_f64.sqrt();
    let high = (centre * 2_f64.sqrt()).min(RATE / 2.0 * 0.95);
    let sections: Vec<Biquad> =
        BUTTERWORTH_FOURTH.iter().flat_map(|&q| [Biquad::pass(low, q, true), Biquad::pass(high, q, false)]).collect();
    let mut band = signal.to_vec();
    for &section in &sections {
        section.run(&mut band);
    }
    band.reverse();
    for &section in &sections {
        section.run(&mut band);
    }
    band.reverse();
    band
}

/// The decay time (T60) in seconds of `signal` in the octave band about
/// `centre`: Schroeder's backward integral of its energy, in decibels,
/// fitted by least squares between −5 and −35 dB and taken to −60 (the
/// prototype's `band_t60`). `None` where the curve never reaches −35 dB.
#[must_use]
pub fn band_t60(signal: &[f64], centre: f64) -> Option<f64> {
    let band = octave_band(signal, centre);
    let mut remaining: Vec<f64> = band.iter().map(|sample| sample * sample).collect();
    for index in (0..remaining.len().saturating_sub(1)).rev() {
        remaining[index] += remaining[index + 1];
    }
    let total = *remaining.first()?;
    let decibels = |energy: f64| 10.0 * (energy / total + 1e-300).log10();
    let start = remaining.iter().position(|&energy| decibels(energy) <= -5.0)?;
    let end = remaining.iter().position(|&energy| decibels(energy) <= -35.0)?;
    if end <= start + 1 {
        return None;
    }
    let count = (end - start) as f64;
    let (mut times, mut levels, mut squares, mut products) = (0.0, 0.0, 0.0, 0.0);
    for (index, &energy) in remaining.iter().enumerate().take(end).skip(start) {
        let (t, d) = (index as f64 / RATE, decibels(energy));
        times += t;
        levels += d;
        squares += t * t;
        products += t * d;
    }
    let slope = (count * products - times * levels) / (count * squares - times * times);
    Some(-60.0 / slope)
}

/// The share of a Gaussian's samples beyond one standard deviation:
/// erfc(1 ÷ √2).
pub const GAUSSIAN_OUTSIDE: f64 = 0.3173;

/// The normalised echo density of `signal` (Abel and Huang's measure, as
/// the prototype's `echo_density` takes it): in Hann windows of 20 ms
/// stepped by a quarter of a window, the weighted share of samples beyond
/// the window's own standard deviation, over a Gaussian's share. Gives
/// each window's value and the time of its centre in seconds.
#[must_use]
pub fn echo_density(signal: &[f64]) -> Vec<(f64, f64)> {
    let width = (0.020 * RATE) as usize;
    let mut window: Vec<f64> =
        (0..width).map(|index| 0.5 - 0.5 * (2.0 * PI * index as f64 / (width - 1) as f64).cos()).collect();
    let weight: f64 = window.iter().sum();
    for value in &mut window {
        *value /= weight;
    }
    let mut values = Vec::new();
    let mut start = 0;
    while start + width < signal.len() {
        let segment = &signal[start..start + width];
        let deviation = segment.iter().zip(&window).map(|(sample, w)| w * sample * sample).sum::<f64>().sqrt();
        let density = if deviation == 0.0 {
            0.0
        } else {
            segment.iter().zip(&window).filter(|(sample, _)| sample.abs() > deviation).map(|(_, w)| w).sum::<f64>()
                / GAUSSIAN_OUTSIDE
        };
        values.push((density, (start as f64 + width as f64 / 2.0) / RATE));
        start += width / 4;
    }
    values
}

/// The time in seconds of the first window whose echo density reaches
/// `level`.
#[must_use]
pub fn density_reaches(signal: &[f64], level: f64) -> Option<f64> {
    echo_density(signal).into_iter().find(|&(density, _)| density >= level).map(|(_, time)| time)
}

/// The magnitudes squared of the discrete Fourier transform of `samples`,
/// a power of two long, under a Hann window (as the prototype's
/// `tail_peakiness` windows its segment), for the bins below half.
#[must_use]
pub fn power_spectrum(samples: &[f64]) -> Vec<f64> {
    let count = samples.len();
    assert!(count.is_power_of_two());
    let mut real: Vec<f64> = samples
        .iter()
        .enumerate()
        .map(|(index, &sample)| sample * (0.5 - 0.5 * (2.0 * PI * index as f64 / count as f64).cos()))
        .collect();
    let mut imaginary = vec![0.0; count];
    let bits = count.trailing_zeros();
    for index in 0..count {
        let reversed = index.reverse_bits() >> (usize::BITS - bits);
        if reversed > index {
            real.swap(index, reversed);
        }
    }
    let mut span = 2;
    while span <= count {
        let angle = -2.0 * PI / span as f64;
        for start in (0..count).step_by(span) {
            for offset in 0..span / 2 {
                let (sine, cosine) = (angle * offset as f64).sin_cos();
                let (low, high) = (start + offset, start + offset + span / 2);
                let (re, im) =
                    (real[high] * cosine - imaginary[high] * sine, real[high] * sine + imaginary[high] * cosine);
                real[high] = real[low] - re;
                imaginary[high] = imaginary[low] - im;
                real[low] += re;
                imaginary[low] += im;
            }
        }
        span *= 2;
    }
    (0..count / 2).map(|bin| real[bin] * real[bin] + imaginary[bin] * imaginary[bin]).collect()
}

/// Samples of the late tail the peakiness is measured over: 2¹⁶, 1.37 s
/// (the prototype took 1 s, 48,000 samples; a power of two lets the
/// transform here be the plain radix-two one, and the running mean below
/// keeps the prototype's width in hertz).
pub const TAIL_SAMPLES: usize = 1 << 16;

/// The late tail's peakiness of `signal` decaying with time `t60` seconds
/// (design.md section 9, the prototype's `tail_peakiness`): the tail from
/// `start` seconds, [`TAIL_SAMPLES`] long, made steady by undoing its
/// decay, its power spectrum from 200 Hz to 6 kHz divided by its own
/// running mean over 201 Hz, and of that the second moment over the
/// square of the mean, the ends left out by 200 Hz. White noise gives 2.
#[must_use]
pub fn peakiness(signal: &[f64], t60: f64, start: f64) -> f64 {
    let first = (start * RATE) as usize;
    let segment: Vec<f64> = signal[first..first + TAIL_SAMPLES]
        .iter()
        .enumerate()
        .map(|(index, &sample)| sample * (index as f64 / RATE * 60.0 / 20.0 * 10_f64.ln() / t60).exp())
        .collect();
    let power = power_spectrum(&segment);
    let hertz = RATE / TAIL_SAMPLES as f64;
    let chosen: Vec<f64> = power
        .iter()
        .enumerate()
        .filter(|&(bin, _)| {
            let frequency = bin as f64 * hertz;
            frequency > 200.0 && frequency < 6_000.0
        })
        .map(|(_, &value)| value)
        .collect();
    let half = (100.0 / hertz).round() as usize;
    let mut prefix = vec![0.0; chosen.len() + 1];
    for (index, &value) in chosen.iter().enumerate() {
        prefix[index + 1] = prefix[index] + value;
    }
    let ratios: Vec<f64> = (half..chosen.len() - half)
        .map(|index| {
            let mean = (prefix[index + half + 1] - prefix[index - half]) / (2 * half + 1) as f64;
            chosen[index] / mean
        })
        .collect();
    let mean = ratios.iter().sum::<f64>() / ratios.len() as f64;
    let square = ratios.iter().map(|ratio| ratio * ratio).sum::<f64>() / ratios.len() as f64;
    square / (mean * mean)
}

/// The energy of `signal` in successive windows of `width` samples.
#[must_use]
pub fn window_energies(signal: &[f64], width: usize) -> Vec<f64> {
    signal.chunks(width).map(|window| window.iter().map(|sample| sample * sample).sum()).collect()
}

/// The level in decibels of the mean energy of `signal`.
#[must_use]
pub fn level(signal: &[f64]) -> f64 {
    let mean = signal.iter().map(|sample| sample * sample).sum::<f64>() / signal.len() as f64;
    10.0 * mean.log10()
}

/// The place of the last sample that is not zero.
#[must_use]
pub fn last_sound(signal: &[i32]) -> Option<usize> {
    signal.iter().rposition(|&sample| sample != 0)
}

/// Renders `length` samples of `kernel` with `input` on channel 0, giving
/// each control change of `changes` (sample, controller, value) just
/// before its sample, in blocks of at most 128 cut at the changes.
pub fn render_changing(kernel: &mut Reverb, input: &[i32], length: usize, changes: &[(usize, u8, u8)]) -> Vec<i32> {
    let mut out = vec![0; length];
    let mut channels = [[0_i32; PULLED_BLOCK_SAMPLES]; CHANNELS];
    let mut done = 0;
    while done < length {
        for &(at, controller, value) in changes {
            if at == done {
                let _ = kernel.control(controller, value);
            }
        }
        let next_change = changes.iter().map(|&(at, ..)| at).filter(|&at| at > done).min().unwrap_or(usize::MAX);
        let run = PULLED_BLOCK_SAMPLES.min(length - done).min(next_change - done);
        for (offset, sample) in channels[0].iter_mut().enumerate().take(run) {
            *sample = input.get(done + offset).copied().unwrap_or(0);
        }
        kernel.process(&Inputs::new(&channels, run), &mut out[done..done + run]);
        done += run;
    }
    out
}
