//! Stretches a voice-like sound to WAV files at the rates 0.5, 1.5 and 2.0,
//! so that a person can listen to the time stretcher (DEC-8301 item 1.5),
//! and prints what each rate cost:
//!
//! `cargo run --release -p neoteletext-audio-mix --example stretch_demo -- <output folder> [input.wav]`
//!
//! The input is a mono 16-bit WAV file at 48 kHz, or, without one, ten
//! seconds of a synthesised voice: a fundamental gliding between 90 and 150
//! hertz with thirty harmonics shaped by three formants that move from
//! vowel to vowel every 300 milliseconds, each syllable faded in and out.
//! It writes `input.wav` and `stretched-<rate>.wav` for each rate, and the
//! nanoseconds each stretched sample took.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a demonstration synthesising its input in f64"
)]

use core::f64::consts::PI;
use neoteletext_audio_mix::Stretch;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// The engine's streams' rate (Opus at 48 kHz).
const RATE: u32 = 48_000;
/// Seconds of synthesised voice.
const SECONDS: usize = 10;
/// The rates written, in hundredths.
const RATES: [u16; 3] = [50, 150, 200];
/// A decoder's piece: one 20-millisecond Opus frame at 48 kHz.
const OPUS_FRAME: usize = 960;
/// The largest input read, in bytes: ten minutes of 48 kHz mono 16-bit.
const MOST_INPUT_BYTES: u64 = 600 * 48_000 * 2;
/// Formant frequencies in hertz of the vowels /a/, /i/, /u/ and /e/, after
/// Peterson and Barney (1952), men's averages, rounded.
const VOWELS: [[f64; 3]; 4] =
    [[730.0, 1_090.0, 2_440.0], [270.0, 2_290.0, 3_010.0], [300.0, 870.0, 2_240.0], [530.0, 1_840.0, 2_480.0]];
/// A syllable's length in seconds.
const SYLLABLE: f64 = 0.3;
/// A formant's half-bandwidth in hertz.
const FORMANT_WIDTH: f64 = 90.0;
/// Harmonics of the voice.
const HARMONICS: usize = 30;
/// The voice's peak, of 16-bit full scale.
const PEAK: f64 = 0.5;

/// Ten seconds of a voice-like sound.
fn voice() -> Vec<i16> {
    let mut phases = [0.0_f64; HARMONICS];
    let samples = SECONDS * RATE as usize;
    let mut raw: Vec<f64> = (0..samples)
        .map(|index| {
            let time = index as f64 / f64::from(RATE);
            let fundamental = 120.0 + 30.0 * (2.0 * PI * 0.4 * time).sin();
            let syllable = (time / SYLLABLE) as usize;
            let formants = VOWELS[syllable % VOWELS.len()];
            let within = (time % SYLLABLE) / SYLLABLE;
            let envelope = (PI * within).sin().powi(2);
            let mut sum = 0.0;
            for (number, phase) in phases.iter_mut().enumerate() {
                let hertz = fundamental * (number + 1) as f64;
                *phase = (*phase + 2.0 * PI * hertz / f64::from(RATE)) % (2.0 * PI);
                let shaped: f64 =
                    formants.iter().map(|&formant| 1.0 / (1.0 + ((hertz - formant) / FORMANT_WIDTH).powi(2))).sum();
                sum += shaped * phase.sin() / (number + 1) as f64;
            }
            sum * envelope
        })
        .collect();
    let largest = raw.iter().fold(0.0_f64, |most, value| most.max(value.abs()));
    for value in &mut raw {
        *value *= PEAK * f64::from(i16::MAX) / largest;
    }
    raw.into_iter().map(|value| value.round() as i16).collect()
}

/// A mono 16-bit WAV file at [`RATE`].
fn read_wav(path: &Path) -> Vec<i16> {
    let size = std::fs::metadata(path).expect("the input can be read").len();
    assert!(size <= MOST_INPUT_BYTES, "the input is at most ten minutes");
    let data = std::fs::read(path).expect("the input can be read");
    assert!(data.len() >= 44 && &data[..4] == b"RIFF" && &data[8..12] == b"WAVE", "a WAV file");
    let field = |at: usize| u16::from_le_bytes([data[at], data[at + 1]]);
    let rate = u32::from_le_bytes([data[24], data[25], data[26], data[27]]);
    assert!(field(20) == 1 && field(22) == 1 && field(34) == 16 && rate == RATE, "mono 16-bit PCM at 48 kHz");
    let mut at = 12;
    while at + 8 <= data.len() {
        let length = u32::from_le_bytes([data[at + 4], data[at + 5], data[at + 6], data[at + 7]]) as usize;
        let body = &data[at + 8..(at + 8 + length).min(data.len())];
        if &data[at..at + 4] == b"data" {
            return body.as_chunks::<2>().0.iter().map(|&pair| i16::from_le_bytes(pair)).collect();
        }
        at += 8 + length + length % 2;
    }
    panic!("the WAV file has no data chunk");
}

/// Writes `samples` as a mono 16-bit WAV file at [`RATE`].
fn write_wav(path: &Path, samples: &[i16]) {
    let bytes = (samples.len() * 2) as u32;
    let mut file = Vec::with_capacity(44 + samples.len() * 2);
    file.extend_from_slice(b"RIFF");
    file.extend_from_slice(&(36 + bytes).to_le_bytes());
    file.extend_from_slice(b"WAVEfmt ");
    file.extend_from_slice(&16_u32.to_le_bytes());
    file.extend_from_slice(&1_u16.to_le_bytes());
    file.extend_from_slice(&1_u16.to_le_bytes());
    file.extend_from_slice(&RATE.to_le_bytes());
    file.extend_from_slice(&(RATE * 2).to_le_bytes());
    file.extend_from_slice(&2_u16.to_le_bytes());
    file.extend_from_slice(&16_u16.to_le_bytes());
    file.extend_from_slice(b"data");
    file.extend_from_slice(&bytes.to_le_bytes());
    for sample in samples {
        file.extend_from_slice(&sample.to_le_bytes());
    }
    std::fs::write(path, file).expect("the output can be written");
}

/// `input` stretched at `rate`, fed and taken an Opus frame at a time, and
/// the nanoseconds it took.
fn stretch(input: &[i16], rate: u16) -> (Vec<i16>, u128) {
    let mut stretch = Stretch::new(RATE);
    stretch.set_rate(rate);
    let mut output = Vec::new();
    let mut piece = vec![0; OPUS_FRAME];
    let start = Instant::now();
    let mut at = 0;
    while at < input.len() {
        let end = (at + OPUS_FRAME).min(input.len());
        let (taken, made) = stretch.process(&input[at..end], &mut piece);
        output.extend_from_slice(&piece[..made]);
        at += taken;
    }
    stretch.finish();
    loop {
        let (_, made) = stretch.process(&[], &mut piece);
        if made == 0 {
            break;
        }
        output.extend_from_slice(&piece[..made]);
    }
    (output, start.elapsed().as_nanos())
}

fn main() {
    let mut arguments = std::env::args().skip(1);
    let folder = PathBuf::from(arguments.next().expect("an output folder"));
    let input = arguments.next().map_or_else(voice, |path| read_wav(Path::new(&path)));
    std::fs::create_dir_all(&folder).expect("the output folder can be made");
    write_wav(&folder.join("input.wav"), &input);
    for rate in RATES {
        let (output, nanoseconds) = stretch(&input, rate);
        let per_sample = nanoseconds as f64 / output.len() as f64;
        // A 20-millisecond Opus frame's worth of output, 960 samples.
        let share = per_sample * OPUS_FRAME as f64 / 20.0e6 * 100.0;
        println!(
            "rate {rate}: {} samples from {}, {per_sample:.1} ns a stretched sample, {share:.3} % of each 20 ms played",
            output.len(),
            input.len()
        );
        write_wav(&folder.join(format!("stretched-{rate}.wav")), &output);
    }
}
