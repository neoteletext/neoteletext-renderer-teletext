//! Renders a test score through the tape echo to a WAV file, for
//! listening (DEC-7770):
//!
//! `cargo run --release -p neoteletext-audio-instruments --features tapeecho --example tapeecho_demo -- out.wav`
//!
//! The file is 48 kHz, 16 bits, mono, 32 seconds. A dry phrase written
//! here, five plucked notes and a rim click, plays on audio channel 0 and
//! the echo on channel 1 hears it, one pulled block late as through the
//! mixer's taps; the file is what the mixer would sum, the phrase's direct
//! sound and the echo. The echo plays:
//!
//! 1. from 0 s, at its defaults: 500 ms on head 4, feedback 40 %, tone
//!    6 kHz, drive 2, wow and flutter;
//! 2. from 8 s, the phrase again, then the time turned to 250 ms at 9.5 s
//!    and to 750 ms at 12 s, gliding by the default inertia, the repeats'
//!    pitch bending with the tape's speed;
//! 3. from 16 s, the phrase on heads 2 and 4; at 17.5 s head 4 alone and
//!    the feedback past 100 %, to 112 %, and the tone turned down to 3 kHz
//!    at 21 s: the loop sustains itself in its saturator and darkens; at
//!    25 s the feedback falls to 30 % and the loop dies away.
//!
//! It prints the piece's peak and RMS level.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "an example, composing a piece in f64 on indices it derives itself"
)]

use core::f64::consts::PI;

use neoteletext_audio_instruments::SAMPLE_RATE;
use neoteletext_audio_instruments::effects::tapeecho::{
    FEEDBACK, HEAD_LEVEL_FIRST, TIME_COARSE, TIME_FINE, TONE_CONTROLLER,
};
use neoteletext_audio_instruments::effects::{CHANNELS, Family, PULLED_BLOCK_SAMPLES};
use neoteletext_audio_instruments::local::Local;
use neoteletext_audio_instruments::midi::block::BlockWriter;
use neoteletext_audio_instruments::midi::{Banks, ChannelMessage, MOST_BLOCK_BYTES, Message, status};

/// The piece's length in seconds.
const LENGTH: f64 = 32.0;
/// The input level from channel 0 (effects.md section 3): heard at full.
const INPUT_LEVEL_FROM_CHANNEL_0: u8 = 20;
/// The phrase's notes: their start in seconds from the phrase's start and
/// their frequency in hertz (D minor: D4, F4, A4, C5, A4).
const NOTES: [(f64, f64); 5] = [(0.0, 293.66), (0.25, 349.23), (0.5, 440.0), (0.75, 523.25), (1.125, 440.0)];
/// The rim click's start in the phrase, seconds.
const CLICK: f64 = 1.5;
/// Each note's level, of full scale, and its decay's time constant.
const NOTE_LEVEL: f64 = 0.22;
const NOTE_DECAY: f64 = 0.18;
/// The phrase's starts in the piece, seconds.
const PHRASES: [f64; 3] = [0.0, 8.0, 16.0];

/// A control change at a time in seconds.
struct Change {
    at: f64,
    controller: u8,
    value: u8,
}

/// The control changes of the score, in order of time.
fn score() -> Vec<Change> {
    let change = |at, controller, value| Change { at, controller, value };
    // A time in milliseconds as its coarse and fine controllers.
    let time = |at: f64, milliseconds: u16| {
        [change(at, TIME_COARSE, (milliseconds >> 7) as u8), change(at, TIME_FINE, (milliseconds & 0x7F) as u8)]
    };
    let mut changes = Vec::new();
    changes.extend(time(9.5, 250));
    changes.extend(time(12.0, 750));
    // Section 3: back to 500 ms before the phrase, heads 2 and 4.
    changes.extend(time(15.0, 500));
    changes.push(change(15.0, HEAD_LEVEL_FIRST + 1, 90));
    changes.push(change(17.5, HEAD_LEVEL_FIRST + 1, 0));
    changes.push(change(17.5, FEEDBACK, 112));
    changes.push(change(21.0, TONE_CONTROLLER, 45));
    changes.push(change(25.0, FEEDBACK, 30));
    changes
}

/// The dry phrase's sample at `t` seconds from its start: plucked notes,
/// each a fundamental and two partials decaying, and a click of noise.
fn phrase(t: f64, noise: &mut u32) -> f64 {
    let mut sum = 0.0;
    for &(start, frequency) in &NOTES {
        let since = t - start;
        if since >= 0.0 {
            let envelope = (-since / NOTE_DECAY).exp() * (since * 2_000.0).min(1.0);
            let tone = (2.0 * PI * frequency * since).sin()
                + 0.4 * (4.0 * PI * frequency * since).sin()
                + 0.2 * (6.0 * PI * frequency * since).sin();
            sum += NOTE_LEVEL * envelope * tone / 1.6;
        }
    }
    let since = t - CLICK;
    if since >= 0.0 {
        // Marsaglia's 32-bit xorshift, for the click's noise.
        *noise ^= *noise << 13;
        *noise ^= *noise >> 17;
        *noise ^= *noise << 5;
        let white = f64::from(*noise) / f64::from(u32::MAX) * 2.0 - 1.0;
        sum += 0.3 * white * (-since / 0.012).exp();
    }
    sum
}

/// The peak and RMS of samples, in dB of full scale.
fn levels(samples: &[i16]) -> (f64, f64) {
    let peak = samples.iter().map(|&sample| f64::from(sample).abs()).fold(0.0, f64::max) / 32_768.0;
    let power =
        samples.iter().map(|&sample| (f64::from(sample) / 32_768.0).powi(2)).sum::<f64>() / samples.len() as f64;
    (20.0 * peak.log10(), 10.0 * power.log10())
}

fn main() {
    let output = std::env::args().nth(1).expect("usage: tapeecho_demo OUT.wav");
    let rate = f64::from(SAMPLE_RATE);
    let length = (LENGTH * rate) as usize;

    // The dry source on channel 0.
    let mut noise = 0x1234_5678u32;
    let mut source = vec![0i16; length];
    for &start in &PHRASES {
        let first = (start * rate) as usize;
        for (offset, slot) in source[first..].iter_mut().enumerate().take((3.0 * rate) as usize) {
            let value = f64::from(*slot) / 32_768.0 + phrase(offset as f64 / rate, &mut noise);
            *slot = (value.clamp(-1.0, 1.0) * 32_767.0) as i16;
        }
    }

    // The echo on channel 1: its setup hears channel 0 at full; every
    // other setting starts at the design's defaults.
    let mut buffer = [0u8; MOST_BLOCK_BYTES];
    let mut setup = BlockWriter::new(&mut buffer);
    let hear = ChannelMessage::new(status::CONTROL_CHANGE, 0, INPUT_LEVEL_FROM_CHANNEL_0, 127);
    setup.push(0, &Message::Channel(hear)).expect("the setup block holds the setting");
    let setup = setup.bytes();
    let family = Family::from_name("tapeecho").expect("the build has the tape echo");
    let storage = family.storage(setup);
    let mut echo = Local::effect(family, setup, vec![0i16; storage.cells], vec![0i32; storage.words])
        .expect("the storage the family asked for");
    let _ = echo.start_with(&Banks::none(), setup);

    let changes = score();
    let mut next_change = 0;
    let mut mixed = Vec::with_capacity(length);
    let mut heard: Vec<i16> = Vec::new();
    let mut block = [0i16; PULLED_BLOCK_SAMPLES];
    for start in (0..length).step_by(PULLED_BLOCK_SAMPLES) {
        while let Some(change) = changes.get(next_change).filter(|change| (change.at * rate) as usize <= start) {
            let _ = echo.channel_message(status::CONTROL_CHANGE, change.controller, change.value, &Banks::none());
            next_change += 1;
        }
        let samples = PULLED_BLOCK_SAMPLES.min(length - start);
        let mut taps: [&[i16]; CHANNELS] = [&[]; CHANNELS];
        taps[0] = &heard;
        echo.render_effect(&taps, &mut block[..samples]);
        let played = source[start..start + samples].to_vec();
        for (&dry, &wet) in played.iter().zip(&block[..samples]) {
            mixed.push((i32::from(dry) + i32::from(wet)).clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16);
        }
        heard = played;
    }

    let (peak, rms) = levels(&mixed);
    println!("tapeecho demo: {LENGTH} s, peak {peak:.1} dBFS, RMS {rms:.1} dBFS");
    std::fs::write(output, wav(&mixed)).expect("the file is written");
}

/// A WAV file of 16-bit mono samples at the output rate.
fn wav(samples: &[i16]) -> Vec<u8> {
    let bytes = u32::try_from(samples.len() * 2).expect("a short file");
    let mut file = Vec::with_capacity(samples.len() * 2 + 44);
    file.extend_from_slice(b"RIFF");
    file.extend_from_slice(&(36 + bytes).to_le_bytes());
    file.extend_from_slice(b"WAVEfmt ");
    // PCM, one channel, 16 bits.
    file.extend_from_slice(&16u32.to_le_bytes());
    file.extend_from_slice(&1u16.to_le_bytes());
    file.extend_from_slice(&1u16.to_le_bytes());
    file.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    file.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
    file.extend_from_slice(&2u16.to_le_bytes());
    file.extend_from_slice(&16u16.to_le_bytes());
    file.extend_from_slice(b"data");
    file.extend_from_slice(&bytes.to_le_bytes());
    for sample in samples {
        file.extend_from_slice(&sample.to_le_bytes());
    }
    file
}
