//! What the tape echo's tests share (DEC-7770; the design
//! `~/devel/synthesizer-reference/echo/design.md`, "design" below): an echo
//! over storage of its own, driven as a kernel from a signal in f64, the
//! settings that leave a measurement to the part it measures, and the
//! measures. Each test file includes it as a module; by itself it tests
//! nothing.

// Without the feature there is no echo.
#![cfg(feature = "tapeecho")]
#![allow(
    dead_code,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::missing_panics_doc,
    reason = "test support in f64, of which each test file uses a part"
)]

use std::f64::consts::PI;

use neoteletext_audio_instruments::effects::tapeecho::{
    FEEDBACK, FLUTTER_DEPTH_CONTROLLER, HEAD_LEVEL_FIRST, INERTIA, LOW_CUT_CONTROLLER, SATURATION, Setup, TAPE_LENGTH,
    TIME_COARSE, TIME_FINE, TONE_CONTROLLER, TapeEcho, WOW_DEPTH_CONTROLLER,
};
use neoteletext_audio_instruments::effects::{CHANNELS, FULL_SCALE, Family, Inputs, Kernel, PULLED_BLOCK_SAMPLES};
use neoteletext_audio_instruments::local::Local;
use neoteletext_audio_instruments::midi::block::BlockWriter;
use neoteletext_audio_instruments::midi::{Banks, ChannelMessage, MOST_BLOCK_BYTES, Message, Outcome, status};

/// The output rate, in hertz.
pub const RATE: f64 = 48_000.0;
/// Full scale of the effect's signal (effects.md section 8), in f64.
pub const FULL: f64 = FULL_SCALE as f64;

/// An echo over storage of its own.
pub type Echo = TapeEcho<Vec<i16>, Vec<i32>>;

/// A control change: a controller and its value.
pub type Setting = (u8, u8);

/// The echo of tape length value `tape` (controller 119, design section 6)
/// given `settings` before its first sample, so that they stand at once.
#[must_use]
pub fn echo(tape: u8, settings: &[Setting]) -> Echo {
    let mut setup = Setup::default();
    <Echo as Kernel>::setup(&mut setup, TAPE_LENGTH, tape);
    let storage = <Echo as Kernel>::storage(&setup);
    let mut echo = <Echo as Kernel>::new(&setup, vec![0; storage.cells], vec![0; storage.words])
        .expect("the storage the echo asked for");
    for &(controller, value) in settings {
        assert_eq!(echo.control(controller, value), Outcome::Applied, "controller {controller} = {value}");
    }
    echo
}

/// The time's two controllers for `milliseconds` (design section 6: the
/// 14-bit value in milliseconds on 27 and 59).
#[must_use]
pub fn time(milliseconds: u16) -> [Setting; 2] {
    [(TIME_COARSE, (milliseconds >> 7) as u8), (TIME_FINE, (milliseconds & 0x7F) as u8)]
}

/// Heads 1 to 4 at the levels given (controllers 103 to 106).
#[must_use]
pub fn heads(levels: [u8; 4]) -> [Setting; 4] {
    [0u8, 1, 2, 3].map(|head| (HEAD_LEVEL_FIRST + head, levels[head as usize]))
}

/// The settings that leave the tape alone to be measured: no wow and no
/// flutter (107, 109 at 0), drive 1 (113 at 0: unity gain for small
/// signals), the tone at its 16 kHz (111 at 127) and the low cut at its
/// 20 Hz (112 at 0), feedback 0 and inertia 0 (design section 11 items 1
/// and 4).
pub const STEADY: [Setting; 7] = [
    (WOW_DEPTH_CONTROLLER, 0),
    (FLUTTER_DEPTH_CONTROLLER, 0),
    (SATURATION, 0),
    (TONE_CONTROLLER, 127),
    (LOW_CUT_CONTROLLER, 0),
    (FEEDBACK, 0),
    (INERTIA, 0),
];

/// `settings` after `first`, the later standing where both set one.
#[must_use]
pub fn with(first: &[Setting], settings: &[Setting]) -> Vec<Setting> {
    first.iter().chain(settings).copied().collect()
}

/// Runs `input` (in full-scale units) through `echo` on channel 0, a
/// pulled block at a time, and gives its output in full-scale units.
pub fn run(echo: &mut Echo, input: &[f64]) -> Vec<f64> {
    let mut output = Vec::with_capacity(input.len());
    for chunk in input.chunks(PULLED_BLOCK_SAMPLES) {
        let mut channels = [[0_i32; PULLED_BLOCK_SAMPLES]; CHANNELS];
        for (slot, &sample) in channels[0].iter_mut().zip(chunk) {
            *slot = (sample * FULL).round() as i32;
        }
        let mut out = [0_i32; PULLED_BLOCK_SAMPLES];
        echo.process(&Inputs::new(&channels, chunk.len()), &mut out[..chunk.len()]);
        output.extend(out[..chunk.len()].iter().map(|&sample| f64::from(sample) / FULL));
    }
    output
}

/// Runs `samples` of silence through `echo`, its output exact.
pub fn run_silent(echo: &mut Echo, samples: usize) -> Vec<i32> {
    let mut output = Vec::with_capacity(samples);
    let channels = [[0_i32; PULLED_BLOCK_SAMPLES]; CHANNELS];
    let mut left = samples;
    while left > 0 {
        let length = left.min(PULLED_BLOCK_SAMPLES);
        let mut out = [0_i32; PULLED_BLOCK_SAMPLES];
        echo.process(&Inputs::new(&channels, length), &mut out[..length]);
        output.extend_from_slice(&out[..length]);
        left -= length;
    }
    output
}

/// Samples in `milliseconds`.
#[must_use]
pub fn samples_of(milliseconds: f64) -> usize {
    (milliseconds * RATE / 1_000.0).round() as usize
}

/// A sine of `amplitude` (of full scale) at `hz` for `count` samples.
#[must_use]
pub fn sine(amplitude: f64, hz: f64, count: usize) -> Vec<f64> {
    (0..count).map(|index| amplitude * (2.0 * PI * hz * index as f64 / RATE).sin()).collect()
}

/// The place of the largest magnitude of `samples` within `radius` of
/// `centre`, to a fraction of a sample by the parabola through it and its
/// neighbours.
#[must_use]
pub fn peak_near(samples: &[f64], centre: usize, radius: usize) -> f64 {
    let first = centre.saturating_sub(radius);
    let last = (centre + radius).min(samples.len() - 2);
    let at = (first..=last).max_by(|&a, &b| samples[a].abs().total_cmp(&samples[b].abs())).expect("a range");
    let (before, here, after) = (samples[at - 1].abs(), samples[at].abs(), samples[at + 1].abs());
    let curve = before - 2.0 * here + after;
    let offset = if curve == 0.0 { 0.0 } else { 0.5 * (before - after) / curve };
    at as f64 + offset
}

/// The complex amplitude of `samples` at `hz`, by correlation over all of
/// them (a whole number of cycles reads a sine's amplitude exactly):
/// (in-phase, quadrature), so that `a sin(ωt + φ)` gives `(a cos φ, a sin φ)`.
#[must_use]
pub fn component(samples: &[f64], hz: f64, rate: f64) -> (f64, f64) {
    let count = samples.len() as f64;
    let (mut sine_part, mut cosine_part) = (0.0, 0.0);
    for (index, &sample) in samples.iter().enumerate() {
        let angle = 2.0 * PI * hz * index as f64 / rate;
        sine_part += sample * angle.sin();
        cosine_part += sample * angle.cos();
    }
    (2.0 * sine_part / count, 2.0 * cosine_part / count)
}

/// The root mean square of `samples`.
#[must_use]
pub fn rms(samples: &[f64]) -> f64 {
    (samples.iter().map(|sample| sample * sample).sum::<f64>() / samples.len() as f64).sqrt()
}

/// The phase of `samples` against `sin(2π hz t)`, in radians, for each run
/// of `window` samples, a whole number of the tone's cycles, unwrapped.
#[must_use]
pub fn phases(samples: &[f64], hz: f64, window: usize) -> Vec<f64> {
    let mut phases: Vec<f64> = Vec::with_capacity(samples.len() / window);
    for (block, run) in samples.chunks_exact(window).enumerate() {
        let (mut sine_part, mut cosine_part) = (0.0, 0.0);
        for (offset, &sample) in run.iter().enumerate() {
            let angle = 2.0 * PI * hz * (block * window + offset) as f64 / RATE;
            sine_part += sample * angle.sin();
            cosine_part += sample * angle.cos();
        }
        let mut phase = cosine_part.atan2(sine_part);
        if let Some(&last) = phases.last() {
            phase += 2.0 * PI * ((last - phase) / (2.0 * PI)).round();
        }
        phases.push(phase);
    }
    phases
}

/// The frequency of a tone near `hz` in `samples`, from the slope of its
/// phase over runs of `window` samples fitted by least squares.
#[must_use]
pub fn frequency_near(samples: &[f64], hz: f64, window: usize) -> f64 {
    let phases = phases(samples, hz, window);
    let count = phases.len() as f64;
    let mean_x = (count - 1.0) / 2.0;
    let mean_y = phases.iter().sum::<f64>() / count;
    let (mut numerator, mut denominator) = (0.0, 0.0);
    for (index, &phase) in phases.iter().enumerate() {
        let x = index as f64 - mean_x;
        numerator += x * (phase - mean_y);
        denominator += x * x;
    }
    let radians_per_window = numerator / denominator;
    hz + radians_per_window / (2.0 * PI) * RATE / window as f64
}

/// A ratio of frequencies in cents.
#[must_use]
pub fn cents(ratio: f64) -> f64 {
    1_200.0 * ratio.log2()
}

/// A level in decibels of full scale.
#[must_use]
pub fn dbfs(level: f64) -> f64 {
    20.0 * level.log10()
}

/// The frequency of each cycle of a tone in `samples`, from the times of
/// its rising zero crossings, each placed by a straight line between the
/// samples either side: (the cycle's middle in samples, its frequency in
/// hertz).
#[must_use]
pub fn cycle_frequencies(samples: &[f64]) -> Vec<(f64, f64)> {
    let crossings: Vec<f64> = samples
        .windows(2)
        .enumerate()
        .filter(|(_, pair)| pair[0] < 0.0 && pair[1] >= 0.0)
        .map(|(index, pair)| index as f64 + pair[0] / (pair[0] - pair[1]))
        .collect();
    crossings.windows(2).map(|pair| (f64::midpoint(pair[0], pair[1]), RATE / (pair[1] - pair[0]))).collect()
}

/// An echo through the effect path, as the receiver plays one: a local
/// sound of the family, its setup block hearing channel 0 at full with
/// the settings given, rendered from channel 0's taps one pulled block
/// late as the mixer gives them (effects.md section 2).
pub struct PathEcho {
    local: Local<Vec<i16>, Vec<i32>>,
    /// Channel 0's last block, its taps for the next.
    heard: Vec<i16>,
}

/// The input level from channel 0 (effects.md section 3).
pub const INPUT_LEVEL_FROM_CHANNEL_0: u8 = 20;

impl PathEcho {
    /// The echo with `settings` in its setup block.
    #[must_use]
    pub fn new(settings: &[Setting]) -> Self {
        let mut buffer = [0u8; MOST_BLOCK_BYTES];
        let mut setup = BlockWriter::new(&mut buffer);
        for &(controller, value) in [(INPUT_LEVEL_FROM_CHANNEL_0, 127)].iter().chain(settings) {
            let change = ChannelMessage::new(status::CONTROL_CHANGE, 0, controller, value);
            setup.push(0, &Message::Channel(change)).expect("the setup block holds the setting");
        }
        let setup = setup.bytes();
        let family = Family::from_name("tapeecho").expect("the build has the tape echo");
        let storage = family.storage(setup);
        let mut local = Local::effect(family, setup, vec![0i16; storage.cells], vec![0i32; storage.words])
            .expect("the storage the family asked for");
        let _ = local.start_with(&Banks::none(), setup);
        Self { local, heard: Vec::new() }
    }

    /// Plays `input` on channel 0, a pulled block at a time, and gives the
    /// effect's samples.
    pub fn run(&mut self, input: &[i16]) -> Vec<i16> {
        let mut output = Vec::with_capacity(input.len());
        let mut block = [0i16; PULLED_BLOCK_SAMPLES];
        for played in input.chunks(PULLED_BLOCK_SAMPLES) {
            let mut taps: [&[i16]; CHANNELS] = [&[]; CHANNELS];
            taps[0] = &self.heard;
            self.local.render_effect(&taps, &mut block[..played.len()]);
            output.extend_from_slice(&block[..played.len()]);
            self.heard = played.to_vec();
        }
        output
    }

    /// A control change, as a `LOCAL_MIDI` record or a script would send it.
    pub fn control(&mut self, controller: u8, value: u8) -> Outcome {
        self.local.channel_message(status::CONTROL_CHANGE, controller, value, &Banks::none())
    }

    /// Whether the effect is idle.
    #[must_use]
    pub fn is_idle(&self) -> bool {
        self.local.as_effect().expect("an effect").is_idle()
    }

    /// The effect's tail.
    #[must_use]
    pub fn tail(&self) -> Option<u32> {
        self.local.as_effect().expect("an effect").tail()
    }
}
