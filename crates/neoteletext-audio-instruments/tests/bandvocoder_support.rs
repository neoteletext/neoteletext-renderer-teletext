//! What the tests of the channel vocoder `bandvocoder` share (DEC-7772;
//! `~/devel/synthesizer-reference/vocoder/design.md`, "design" below): a
//! vocoder made with its controls, blocks of taps rendered through it,
//! signals to feed it, and the measures, in f64: a band's response from its
//! impulse response, a tone's amplitude and phase, a spectrum. Each test
//! file includes it as a module; by itself it tests nothing.

// Without the feature there is no vocoder to measure.
#![cfg(feature = "bandvocoder")]
#![allow(
    dead_code,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    reason = "test support in f64, of which each test file uses a part"
)]

use core::f64::consts::PI;

use neoteletext_audio_instruments::SAMPLE_RATE;
use neoteletext_audio_instruments::effects::bandvocoder::tables::LAYOUTS;
use neoteletext_audio_instruments::effects::bandvocoder::{self, BandVocoder};
use neoteletext_audio_instruments::effects::{CHANNELS, FULL_SCALE, Inputs, Kernel, PULLED_BLOCK_SAMPLES};
use neoteletext_audio_instruments::midi::{ChannelMessage, Outcome, status};

/// The vocoder over no storage, which is all it takes (design section 9).
pub type Vocoder = BandVocoder<[i16; 0], [i32; 0]>;

/// The output rate as f64.
pub const RATE: f64 = SAMPLE_RATE as f64;
/// An effect's full scale as f64 (effects.md section 8).
pub const FULL: f64 = FULL_SCALE as f64;
/// A level's or a gain's one, Q28.
pub const ONE_Q28: f64 = (1_i64 << 28) as f64;

/// The band counts and, for each, the first value of controller 104 that
/// chooses it (design section 8: "0 to 21: 8; 22 to 42: 12; 43 to 63: 16;
/// 64 to 84: 20; 85 to 105: 24; 106 to 127: 32"), in the order of
/// [`LAYOUTS`].
pub const COUNTS: [(usize, u8); 6] = [(8, 0), (12, 22), (16, 43), (20, 64), (24, 85), (32, 106)];

/// The lowest band centre, hertz (design section 4).
pub const LOWEST: f64 = 100.0;
/// The highest band centre, hertz.
pub const HIGHEST: f64 = 8_000.0;

/// Band `index`'s centre of `count` bands (design section 4: centres
/// logarithmically spaced, ratio r = 80^(1/(N − 1))).
pub fn centre(count: usize, index: usize) -> f64 {
    LOWEST * ratio(count).powi(index as i32)
}

/// The ratio between neighbouring centres of `count` bands.
pub fn ratio(count: usize) -> f64 {
    (HIGHEST / LOWEST).powf(1.0 / (count - 1) as f64)
}

/// The index in [`LAYOUTS`] of `count` bands.
pub fn layout_index(count: usize) -> usize {
    COUNTS.iter().position(|&(bands, _)| bands == count).expect("a band count of the design")
}

/// A vocoder with `controls` applied in order before it sounds, so each
/// stands at once (the setup block's way).
pub fn vocoder(controls: &[(u8, u8)]) -> Vocoder {
    let mut vocoder = Vocoder::new(&(), [], []).expect("the vocoder takes no storage");
    for &(controller, value) in controls {
        assert_eq!(vocoder.control(controller, value), Outcome::Applied, "controller {controller} = {value}");
    }
    vocoder
}

/// A vocoder of `count` bands, with `controls` after the count.
pub fn vocoder_of(count: usize, controls: &[(u8, u8)]) -> Vocoder {
    let mut all = vec![(bandvocoder::BANDS, COUNTS[layout_index(count)].1)];
    all.extend_from_slice(controls);
    let made = vocoder(&all);
    assert_eq!(made.band_count(), count);
    made
}

/// A note on or off for the own carrier.
pub fn note(vocoder: &mut Vocoder, on: bool, key: u8) -> Outcome {
    let kind = if on { status::NOTE_ON } else { status::NOTE_OFF };
    vocoder.note(ChannelMessage::new(kind, 0, key, if on { 100 } else { 0 }))
}

/// A pitch bend of the own carrier, its 14-bit value.
pub fn bend(vocoder: &mut Vocoder, value: u16) -> Outcome {
    let data_max = u16::from(neoteletext_audio_instruments::midi::DATA_MAX);
    vocoder.note(ChannelMessage::new(status::PITCH_BEND, 0, (value & data_max) as u8, (value >> 7) as u8))
}

/// Renders `length` samples: `input(channel, sample)` gives each channel's
/// tap sample (already at its input level, effects.md section 8), in
/// blocks of `block` samples (at most [`PULLED_BLOCK_SAMPLES`]); after each
/// block `after` sees the vocoder and the number of samples rendered.
pub fn render_with(
    vocoder: &mut Vocoder,
    length: usize,
    block: usize,
    mut input: impl FnMut(usize, usize) -> i32,
    mut after: impl FnMut(&Vocoder, usize),
) -> Vec<i32> {
    assert!((1..=PULLED_BLOCK_SAMPLES).contains(&block));
    let mut out = Vec::with_capacity(length);
    let mut done = 0;
    while done < length {
        let samples = block.min(length - done);
        let mut channels = [[0_i32; PULLED_BLOCK_SAMPLES]; CHANNELS];
        for (channel, taps) in channels.iter_mut().enumerate() {
            for (sample, tap) in taps.iter_mut().take(samples).enumerate() {
                *tap = input(channel, done + sample);
            }
        }
        let mut block_out = [0_i32; PULLED_BLOCK_SAMPLES];
        vocoder.process(&Inputs::new(&channels, samples), &mut block_out[..samples]);
        out.extend_from_slice(&block_out[..samples]);
        done += samples;
        after(vocoder, done);
    }
    out
}

/// Renders `length` samples in whole blocks, with `input` as for
/// [`render_with`].
pub fn render(vocoder: &mut Vocoder, length: usize, input: impl FnMut(usize, usize) -> i32) -> Vec<i32> {
    render_with(vocoder, length, PULLED_BLOCK_SAMPLES, input, |_, _| {})
}

/// Samples in `seconds`.
pub fn samples(seconds: f64) -> usize {
    (seconds * RATE).round() as usize
}

/// A sine of `hertz` at `amplitude` of full scale, sample `n`.
pub fn sine(hertz: f64, amplitude: f64, n: usize) -> i32 {
    (amplitude * FULL * (2.0 * PI * hertz * n as f64 / RATE).sin()).round() as i32
}

/// A rising sawtooth of `hertz` from −`amplitude` to `amplitude` of full
/// scale, sample `n` (not band-limited: a test modulator).
pub fn sawtooth(hertz: f64, amplitude: f64, n: usize) -> i32 {
    let phase = (hertz * n as f64 / RATE).fract();
    (amplitude * FULL * (2.0 * phase - 1.0)).round() as i32
}

/// A small, repeatable generator of noise (xorshift).
pub struct Noise(u64);

impl Noise {
    /// The generator from `seed`.
    pub fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    /// The next value, uniform in −1 to 1.
    pub fn next_value(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1_u64 << 52) as f64 * 2.0 - 1.0
    }
}

/// A multisine with every whole frequency of `step` hertz from `low` to
/// `high`, each at a random phase, scaled so its peak over `length` samples
/// is `peak` of full scale: noise band-limited exactly to `low` to `high`.
pub fn band_noise(low: f64, high: f64, step: f64, peak: f64, length: usize, seed: u64) -> Vec<i32> {
    let mut noise = Noise::new(seed);
    let count = ((high - low) / step).floor() as u32 + 1;
    let tones: Vec<(f64, f64)> =
        (0..count).map(|index| low + step * f64::from(index)).map(|hertz| (hertz, PI * noise.next_value())).collect();
    let raw: Vec<f64> = (0..length)
        .map(|n| tones.iter().map(|&(hertz, phase)| (2.0 * PI * hertz * n as f64 / RATE + phase).sin()).sum())
        .collect();
    let most = raw.iter().fold(0.0_f64, |most, value| most.max(value.abs()));
    raw.iter().map(|value| (value / most * peak * FULL).round() as i32).collect()
}

/// The discrete-time Fourier transform of `signal` at `hertz`, as
/// (real, imaginary), by a rotating phasor.
pub fn transform(signal: &[f64], hertz: f64) -> (f64, f64) {
    let step = 2.0 * PI * hertz / RATE;
    let (step_cos, step_sin) = (step.cos(), step.sin());
    let (mut cos, mut sin) = (1.0_f64, 0.0_f64);
    let (mut real, mut imaginary) = (0.0, 0.0);
    for (index, &value) in signal.iter().enumerate() {
        real += value * cos;
        imaginary -= value * sin;
        let next_cos = cos * step_cos - sin * step_sin;
        sin = sin * step_cos + cos * step_sin;
        cos = next_cos;
        // The phasor drifts from the unit circle over long signals; it is
        // brought back every so often.
        if index % 4_096 == 4_095 {
            let norm = cos.hypot(sin);
            cos /= norm;
            sin /= norm;
        }
    }
    (real, imaginary)
}

/// The magnitude of `signal`'s transform at `hertz`.
pub fn magnitude(signal: &[f64], hertz: f64) -> f64 {
    let (real, imaginary) = transform(signal, hertz);
    real.hypot(imaginary)
}

/// The amplitude of the sine of `hertz` in `signal`, over a whole number
/// of its cycles at the end of the signal: what a steady tone measures.
pub fn tone_amplitude(signal: &[f64], hertz: f64) -> f64 {
    let period = RATE / hertz;
    let cycles = ((signal.len() as f64 / period).floor()).max(1.0);
    let length = (cycles * period).round() as usize;
    let tail = &signal[signal.len() - length.min(signal.len())..];
    2.0 * magnitude(tail, hertz) / tail.len() as f64
}

/// Decibels of an amplitude ratio.
pub fn decibels(ratio: f64) -> f64 {
    20.0 * ratio.log10()
}

/// The impulse response of band `band` of the analysis bank (`synthesis`
/// false) or the synthesis bank (true) of `count` bands, `length` samples,
/// to an impulse of full scale, in units of that impulse.
pub fn impulse_response(count: usize, synthesis: bool, band: usize, length: usize) -> Vec<f64> {
    let mut vocoder = vocoder_of(count, &[]);
    (0..length)
        .map(|n| {
            let input = if n == 0 { FULL_SCALE } else { 0 };
            f64::from(vocoder.band_sample(synthesis, band, input)) / FULL
        })
        .collect()
}

/// The samples a layout's slowest band takes to ring down
/// (`Layout::ring_samples`): long enough for a band's whole impulse
/// response.
pub fn ring_samples(count: usize) -> usize {
    LAYOUTS[layout_index(count)].ring_samples as usize
}

/// The frequency, between `low` and `high`, at which `response`'s
/// magnitude is greatest, by golden-section search on the logarithm of
/// the frequency.
pub fn peak_frequency(response: &[f64], low: f64, high: f64) -> f64 {
    let golden = (5.0_f64.sqrt() - 1.0) / 2.0;
    let (mut a, mut b) = (low.ln(), high.ln());
    let mut c = b - golden * (b - a);
    let mut d = a + golden * (b - a);
    let gain = |log: f64| magnitude(response, log.exp());
    let (mut gain_c, mut gain_d) = (gain(c), gain(d));
    for _ in 0..40 {
        if gain_c > gain_d {
            b = d;
            d = c;
            gain_d = gain_c;
            c = b - golden * (b - a);
            gain_c = gain(c);
        } else {
            a = c;
            c = d;
            gain_c = gain_d;
            d = a + golden * (b - a);
            gain_d = gain(d);
        }
    }
    f64::midpoint(a, b).exp()
}

/// A level in Q28 as f64 of one.
pub fn level(value: i32) -> f64 {
    f64::from(value) / ONE_Q28
}

/// A radix-2 fast Fourier transform in place of `real` and `imaginary`,
/// whose length is a power of two.
pub fn fft(real: &mut [f64], imaginary: &mut [f64]) {
    let length = real.len();
    assert!(length.is_power_of_two() && imaginary.len() == length);
    let bits = length.trailing_zeros();
    for index in 0..length {
        let reversed = index.reverse_bits() >> (usize::BITS - bits);
        if reversed > index {
            real.swap(index, reversed);
            imaginary.swap(index, reversed);
        }
    }
    let mut size = 2;
    while size <= length {
        let angle = -2.0 * PI / size as f64;
        for start in (0..length).step_by(size) {
            for offset in 0..size / 2 {
                let (sin, cos) = (angle * offset as f64).sin_cos();
                let (even, odd) = (start + offset, start + offset + size / 2);
                let odd_real = real[odd] * cos - imaginary[odd] * sin;
                let odd_imaginary = real[odd] * sin + imaginary[odd] * cos;
                real[odd] = real[even] - odd_real;
                imaginary[odd] = imaginary[even] - odd_imaginary;
                real[even] += odd_real;
                imaginary[even] += odd_imaginary;
            }
        }
        size *= 2;
    }
}

/// The magnitude spectrum of `signal` (a power of two long) under a
/// four-term Blackman-Harris window, whose side lobes are 92 dB down: one
/// value a bin, to half the rate.
pub fn spectrum(signal: &[f64]) -> Vec<f64> {
    let length = signal.len();
    let terms = [0.358_75, 0.488_29, 0.141_28, 0.011_68];
    let mut real: Vec<f64> = signal
        .iter()
        .enumerate()
        .map(|(n, &value)| {
            let x = 2.0 * PI * n as f64 / length as f64;
            let window = terms[0] - terms[1] * x.cos() + terms[2] * (2.0 * x).cos() - terms[3] * (3.0 * x).cos();
            value * window
        })
        .collect();
    let mut imaginary = vec![0.0; length];
    fft(&mut real, &mut imaginary);
    real.iter().zip(&imaginary).take(length / 2).map(|(re, im)| re.hypot(*im)).collect()
}

/// The gain of band `band` of the analysis bank (`synthesis` false) or the
/// synthesis bank (true) of `count` bands at `hertz`: a sine of full scale
/// run through the kernel's band until its transient has died, then the
/// amplitude of its output over whole cycles, in units of the input's.
/// A steady sine is measured rather than the impulse response's transform
/// because a band left silent stands a fraction of a sample's unit from
/// zero (the integrators' floors, `bank.rs`), a constant that the
/// transform of a long response would add at low frequencies.
pub fn band_gain(count: usize, synthesis: bool, band: usize, hertz: f64) -> f64 {
    /// Of the slowest section's twenty time constants
    /// (`Layout::ring_samples`), the share run before measuring: twelve,
    /// past which the transient is e^-12, 104 dB down.
    const SETTLE_SHARE: f64 = 0.6;
    /// The shortest stretch measured.
    const MEASURED: usize = 4_096;
    let mut vocoder = vocoder_of(count, &[]);
    let settle = (ring_samples(count) as f64 * SETTLE_SHARE) as usize;
    let period = RATE / hertz;
    let cycles = (MEASURED as f64 / period).ceil();
    let measured = (cycles * period).round() as usize;
    let output: Vec<f64> = (0..settle + measured)
        .map(|n| f64::from(vocoder.band_sample(synthesis, band, sine(hertz, 1.0, n))) / FULL)
        .collect();
    let tail = &output[settle..];
    2.0 * magnitude(tail, hertz) / tail.len() as f64
}

/// The frequency between `inside` (where `gain` is above `target`) and
/// `outside` (where it is below) at which `gain` crosses `target`, by
/// bisection on the logarithm of the frequency.
pub fn crossing(mut inside: f64, mut outside: f64, target: f64, gain: impl Fn(f64) -> f64) -> f64 {
    /// Steps of bisection: the octave or so searched is narrowed to 2^-20
    /// of itself.
    const STEPS: usize = 20;
    for _ in 0..STEPS {
        let middle = (inside * outside).sqrt();
        if gain(middle) > target {
            inside = middle;
        } else {
            outside = middle;
        }
    }
    (inside * outside).sqrt()
}
