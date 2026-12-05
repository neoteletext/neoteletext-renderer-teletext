//! Renders a few bars of patterns on synth808 to a WAV file, for
//! listening:
//!
//! `cargo run --release -p neoteletext-audio-instruments --features synth808 --example synth808_demo -- out.wav`
//!
//! The file is 48 kHz, 16 bits, mono, about 16 seconds. The patterns are
//! written here, sixteen steps a bar at 120 beats a minute, eight bars:
//! two bars of the bass drum, snare and closed hat; two adding the toms,
//! the open hat (cut by the closed hat) and the hand clap; two of the
//! congas, rim shot, claves, cowbell and maracas (the switched sounds);
//! and two of everything with the cymbal, the bass drum's DECAY and the
//! snare's SNAPPY turned as a hand would. Accented steps are marked with
//! velocity 120, the rest 90. It prints the piece's peak and RMS level.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "an example, composing a piece in f64 on indices it derives itself"
)]

use neoteletext_audio_instruments::SAMPLE_RATE;
use neoteletext_audio_instruments::synth808::patch::{CONTROLLERS, byte};
use neoteletext_audio_instruments::synth808::{Patch, Synth808};

/// Beats a minute, and the seconds of a sixteenth.
const TEMPO: f64 = 120.0;
const STEP: f64 = 60.0 / TEMPO / 4.0;
/// Steps a bar, bars, and seconds rendered after the last.
const STEPS: usize = 16;
const BARS: usize = 8;
const TAIL: f64 = 1.5;
/// The velocities of a plain and an accented step.
const PLAIN: u8 = 90;
const ACCENTED: u8 = 120;

/// The General MIDI keys the patterns play.
mod key {
    pub const BASS: u8 = 36;
    pub const RIM: u8 = 37;
    pub const SNARE: u8 = 38;
    pub const CLAP: u8 = 39;
    pub const LOW_TOM: u8 = 41;
    pub const CLOSED: u8 = 42;
    pub const MID_TOM: u8 = 45;
    pub const OPEN: u8 = 46;
    pub const HIGH_TOM: u8 = 48;
    pub const CYMBAL: u8 = 49;
    pub const COWBELL: u8 = 56;
    pub const HIGH_CONGA: u8 = 62;
    pub const MID_CONGA: u8 = 63;
    pub const LOW_CONGA: u8 = 64;
    pub const MARACAS: u8 = 70;
    pub const CLAVES: u8 = 75;
}

/// One message at a time in seconds.
struct Timed(f64, [u8; 3]);

/// A line of a pattern: its key and sixteen steps, `x` struck, `X`
/// accented, `.` silent.
fn line(score: &mut Vec<Timed>, start: f64, key: u8, steps: &str) {
    for (index, step) in steps.chars().enumerate().take(STEPS) {
        let velocity = match step {
            'x' => PLAIN,
            'X' => ACCENTED,
            _ => continue,
        };
        score.push(Timed(start + index as f64 * STEP, [0x99, key, velocity]));
        score.push(Timed(start + (index as f64 + 0.5) * STEP, [0x89, key, 0]));
    }
}

/// The patterns of bar `bar` from `start`.
fn bar(score: &mut Vec<Timed>, start: f64, bar: usize) {
    let section = bar / 2;
    let groove = section != 2;
    if groove {
        line(score, start, key::BASS, "X...x.....X.x...");
        line(score, start, key::SNARE, "....X.......X..x");
        line(score, start, key::CLOSED, "x.x.x.X.x.x.x.X.");
    }
    if section == 1 || section == 3 {
        line(score, start, key::OPEN, "..x...x...x...x.");
        line(score, start, key::CLAP, "....X.......X...");
        if bar % 2 == 1 {
            line(score, start, key::HIGH_TOM, "........X.x.....");
            line(score, start, key::MID_TOM, "............X.x.");
            line(score, start, key::LOW_TOM, "..............xX");
        }
    }
    if section >= 2 {
        line(score, start, key::LOW_CONGA, "x.....x...x.....");
        line(score, start, key::MID_CONGA, "...x.......x..x.");
        line(score, start, key::HIGH_CONGA, ".x...X...x...X..");
        line(score, start, key::RIM, "..X.....x..X....");
        line(score, start, key::CLAVES, "x..x..x...x..x..");
        line(score, start, key::COWBELL, "X.....x.....X...");
        line(score, start, key::MARACAS, "xxXxxxXxxxXxxxXx");
    }
    if section == 3 {
        line(score, start, key::CYMBAL, "X...............");
    }
}

/// A knob turned from `from` to `to` over `length` seconds from `start`,
/// a control change every step.
fn turn(score: &mut Vec<Timed>, controller: u8, from: f64, to: f64, start: f64, length: f64) {
    let steps = (length / STEP).round() as usize;
    for index in 0..=steps {
        let value = from + (to - from) * index as f64 / steps as f64;
        score.push(Timed(start + index as f64 * STEP, [0xb9, controller, value.round() as u8]));
    }
}

fn main() {
    let output = std::env::args().nth(1).expect("usage: synth808_demo OUT.wav");
    let length = STEPS as f64 * STEP;
    let mut score = Vec::new();
    for index in 0..BARS {
        bar(&mut score, index as f64 * length, index);
    }
    // The last two bars: BD DECAY opens and SD SNAPPY comes up.
    turn(&mut score, CONTROLLERS[byte::BD_DECAY], 40.0, 110.0, 6.0 * length, 2.0 * length);
    turn(&mut score, CONTROLLERS[byte::SD_SNAPPY], 30.0, 120.0, 6.0 * length, 2.0 * length);
    score.sort_by(|first, second| first.0.total_cmp(&second.0));

    let mut synth808 = Synth808::new();
    synth808.set_patch(&Patch::DEFAULT.with(byte::BD_DECAY, 40).with(byte::SD_SNAPPY, 30).with(byte::OH_DECAY, 50));
    let mut samples = vec![0i16; ((BARS as f64 * length + TAIL) * f64::from(SAMPLE_RATE)).round() as usize];
    let mut done = 0;
    for Timed(time, [status, first, second]) in score {
        let until = ((time * f64::from(SAMPLE_RATE)).round() as usize).clamp(done, samples.len());
        synth808.render(&mut samples[done..until]);
        done = until;
        synth808.event(status, first, second);
    }
    synth808.render(&mut samples[done..]);

    let peak = samples.iter().map(|sample| f64::from(*sample).abs()).fold(0.0, f64::max);
    let rms = (samples.iter().map(|sample| f64::from(*sample).powi(2)).sum::<f64>() / samples.len() as f64).sqrt();
    let decibels = |value: f64| 20.0 * (value / 32_768.0).log10();
    println!(
        "peak {:.1} dBFS, RMS {:.1} dBFS, {} events ignored",
        decibels(peak),
        decibels(rms),
        synth808.ignored_events()
    );
    std::fs::write(output, wav(&samples)).expect("the file is written");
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
