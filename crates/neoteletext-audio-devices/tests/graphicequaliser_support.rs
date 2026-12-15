//! What the tests of the graphic equaliser `graphicequaliser` share
//! (`neoteletext-common/docs/audio/graphicequaliser.md`, GEQ-n; DEC-8301
//! item 2): an equaliser made with its bands, blocks rendered through its
//! kernel, signals to feed it, the design's response in f64 and a tone's
//! measured amplitude. Each test file includes it as a module; by itself it
//! tests nothing.

// Without the feature there is no equaliser to measure.
#![cfg(feature = "graphicequaliser")]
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

use core::f64::consts::{LN_2, PI};

use neoteletext_audio_devices::SAMPLE_RATE;
use neoteletext_audio_devices::effects::graphicequaliser::{self, BAND_FIRST, BANDS, CENTRE};
use neoteletext_audio_devices::effects::{CHANNELS, FULL_SCALE, Inputs, Kernel, PULLED_BLOCK_SAMPLES};
use neoteletext_audio_devices::midi::Outcome;

/// The equaliser over no storage, which is all it takes (GEQ-8).
pub type Equaliser = graphicequaliser::graphicequaliser<[i16; 0], [i32; 0]>;

/// The output rate as f64.
pub const RATE: f64 = SAMPLE_RATE as f64;
/// An effect's full scale as f64 (effects.md EFX-11).
pub const FULL: f64 = FULL_SCALE as f64;

/// Band `band`'s exact centre in hertz: 1,000 Hz × 10^(3x ÷ 10), x from −5
/// (GEQ-3).
pub fn centre(band: usize) -> f64 {
    1_000.0 * 10f64.powf(0.3 * (band as f64 - 5.0))
}

/// The design's gain in decibels at `hertz` of band `band` set to
/// `decibels`: equation 10.19 of Zavalishin's book through the bilinear
/// transform prewarped at the band's centre (GEQ-4), in f64.
pub fn designed(band: usize, decibels: i32, hertz: f64) -> f64 {
    let g = (PI * centre(band) / RATE).tan();
    let r = (LN_2 / 2.0).sinh();
    let m = 10f64.powf(-f64::from(decibels) / 40.0);
    // s = (1 / g) (z − 1) / (z + 1) on the unit circle is j tan(ω / 2) / g.
    let s = (PI * hertz / RATE).tan() / g;
    // H(js) = (1 − s² + j 2R s / M) / (1 − s² + j 2R M s).
    let real = 1.0 - s * s;
    let numerator = real.hypot(2.0 * r * s / m);
    let denominator = real.hypot(2.0 * r * m * s);
    20.0 * (numerator / denominator).log10()
}

/// An equaliser with each band of `bands`, (band, decibels), set before it
/// sounds, so each stands at once (the setup's way, GEQ-3).
pub fn equaliser(bands: &[(usize, i32)]) -> Equaliser {
    let mut equaliser = Equaliser::new(&(), [], []).expect("the equaliser takes no storage");
    for &(band, decibels) in bands {
        assert_eq!(equaliser.control(controller(band), value(decibels)), Outcome::Applied, "band {band}");
    }
    equaliser
}

/// Band `band`'s controller, 102 to 111 (GEQ-3).
pub fn controller(band: usize) -> u8 {
    assert!(band < BANDS);
    BAND_FIRST + band as u8
}

/// The controller value of `decibels`: 64 plus them (GEQ-3).
pub fn value(decibels: i32) -> u8 {
    u8::try_from(i32::from(CENTRE) + decibels).expect("a controller value")
}

/// Renders `length` samples: `input(channel, sample)` gives each channel's
/// tap sample (already at its input level, effects.md EFX-2 and EFX-11), in
/// blocks of `block` samples (at most [`PULLED_BLOCK_SAMPLES`]); after each
/// block `after` sees the equaliser and the number of samples rendered.
pub fn render_with(
    equaliser: &mut Equaliser,
    length: usize,
    block: usize,
    mut input: impl FnMut(usize, usize) -> i32,
    mut after: impl FnMut(&Equaliser, usize),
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
        equaliser.process(&Inputs::new(&channels, samples), &mut block_out[..samples]);
        out.extend_from_slice(&block_out[..samples]);
        done += samples;
        after(equaliser, done);
    }
    out
}

/// Renders `length` samples in whole blocks of channel 0's `input`.
pub fn render(equaliser: &mut Equaliser, length: usize, mut input: impl FnMut(usize) -> i32) -> Vec<i32> {
    render_with(
        equaliser,
        length,
        PULLED_BLOCK_SAMPLES,
        |channel, sample| if channel == 0 { input(sample) } else { 0 },
        |_, _| {},
    )
}

/// A sine at `hertz` of amplitude `amplitude`, sample `n`, in the effect's
/// signal.
pub fn sine(hertz: f64, amplitude: f64, n: usize) -> i32 {
    (amplitude * (2.0 * PI * hertz * n as f64 / RATE).sin()).round() as i32
}

/// The amplitude of the tone at `hertz` in `samples`, by a least-squares
/// fit of a sine, a cosine and a constant, which is exact for a pure tone
/// whatever the number of its cycles the samples hold.
pub fn amplitude(samples: &[i32], hertz: f64) -> f64 {
    // The normal equations of the three columns sin, cos and 1.
    let mut matrix = [[0.0f64; 3]; 3];
    let mut right = [0.0f64; 3];
    for (n, &sample) in samples.iter().enumerate() {
        let phase = 2.0 * PI * hertz * n as f64 / RATE;
        let column = [phase.sin(), phase.cos(), 1.0];
        for row in 0..3 {
            for other in 0..3 {
                matrix[row][other] += column[row] * column[other];
            }
            right[row] += column[row] * f64::from(sample);
        }
    }
    let [a, b, _] = solve(matrix, right);
    a.hypot(b)
}

/// The solution of three linear equations, by Gaussian elimination with
/// partial pivoting.
fn solve(mut matrix: [[f64; 3]; 3], mut right: [f64; 3]) -> [f64; 3] {
    for column in 0..3 {
        let pivot = (column..3).max_by(|&a, &b| matrix[a][column].abs().total_cmp(&matrix[b][column].abs())).unwrap();
        matrix.swap(column, pivot);
        right.swap(column, pivot);
        for row in column + 1..3 {
            let factor = matrix[row][column] / matrix[column][column];
            let pivot_row = matrix[column];
            for (target, source) in matrix[row].iter_mut().zip(pivot_row).skip(column) {
                *target -= factor * source;
            }
            right[row] -= factor * right[column];
        }
    }
    let mut solution = [0.0f64; 3];
    for row in (0..3).rev() {
        let known: f64 = (row + 1..3).map(|other| matrix[row][other] * solution[other]).sum();
        solution[row] = (right[row] - known) / matrix[row][row];
    }
    solution
}

/// Decibels of a ratio of amplitudes.
pub fn decibels(ratio: f64) -> f64 {
    20.0 * ratio.log10()
}

/// The samples a band's section takes to settle within a thousandth of a
/// decibel's error at its centre: forty time constants of its slowest
/// setting, +12 dB, whose envelope decays as e^(−R M ω t) (Zavalishin,
/// equation 10.19's denominator, damping 2RM), with a floor of a second.
pub fn settling(band: usize) -> usize {
    let g = (PI * centre(band) / RATE).tan();
    let least_damping = 2.0 * (LN_2 / 2.0).sinh() * 10f64.powf(-12.0 / 40.0);
    let time_constant = 1.0 / (least_damping * g);
    ((40.0 * time_constant) as usize).max(SAMPLE_RATE as usize)
}

/// White noise from a seed (Marsaglia, "Xorshift RNGs", 2003, the 32-bit
/// shifts 13, 17 and 5), each sample within ±`amplitude`.
pub struct Noise(pub u32);

impl Noise {
    /// The next sample.
    pub fn next(&mut self, amplitude: i32) -> i32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        let unit = f64::from(self.0) / f64::from(u32::MAX) * 2.0 - 1.0;
        (unit * f64::from(amplitude)).round() as i32
    }
}
