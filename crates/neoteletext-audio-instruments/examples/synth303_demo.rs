//! Renders a short bassline on synth303 to a WAV file, for listening:
//!
//! `cargo run --release -p neoteletext-audio-instruments --features synth303 --example synth303_demo -- out.wav`
//!
//! The file is 48 kHz, 16 bits, mono, about 17 seconds. The bassline is
//! written here: a pattern of sixteen sixteenths in A minor at 126 beats
//! a minute, with the instrument's own gate (on for three and a half of
//! each step's six clocks), accents and slides, played eight times while
//! CUT OFF FREQ, RESONANCE and ENV MOD are turned as a hand would; the
//! last two bars are on the square wave. It first prints the level of the
//! reference note the output's gain is set by, then the piece's peak and
//! RMS level.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "an example, composing a piece in f64 on indices it derives itself"
)]

use neoteletext_audio_instruments::SAMPLE_RATE;
use neoteletext_audio_instruments::synth303::patch::CONTROLLERS;
use neoteletext_audio_instruments::synth303::{Patch, Synth303, Waveform};

/// Beats a minute, and the seconds of a sixteenth.
const TEMPO: f64 = 126.0;
const STEP: f64 = 60.0 / TEMPO / 4.0;
/// The gate's share of a step: three and a half clocks of six.
const GATE: f64 = 3.5 / 6.0;
/// Times the pattern is played, and seconds rendered after the last.
const BARS: usize = 8;
const TAIL: f64 = 1.5;
/// The velocities of a plain and of an accented note.
const PLAIN: u8 = 80;
/// The key of the reference note: the A below middle C, 220 Hz.
const REFERENCE_KEY: u8 = 57;
const ACCENTED: u8 = 120;

/// One step of the pattern: its key, or a rest; whether it is accented;
/// and whether it slides into the next step.
#[derive(Clone, Copy)]
struct Step(Option<u8>, bool, bool);

/// The pattern: A minor, with an octave leap, two slides and four
/// accents, the last three on successive notes.
const PATTERN: [Step; 16] = [
    Step(Some(33), true, false),
    Step(Some(33), false, false),
    Step(Some(45), false, true),
    Step(Some(48), false, false),
    Step(None, false, false),
    Step(Some(33), false, false),
    Step(Some(36), true, false),
    Step(Some(33), false, false),
    Step(Some(40), false, true),
    Step(Some(43), false, true),
    Step(Some(45), false, false),
    Step(Some(33), false, false),
    Step(Some(57), true, false),
    Step(Some(45), true, false),
    Step(Some(33), true, false),
    Step(Some(31), false, false),
];

/// A MIDI message and its time in seconds.
struct Timed(f64, [u8; 3]);

/// The pattern from `start`: a slid step's key is let go after the next
/// step's has gone down, as the sequencer holds its gate.
fn pattern(score: &mut Vec<Timed>, start: f64) {
    for (index, &Step(key, accent, slide)) in PATTERN.iter().enumerate() {
        let Some(key) = key else { continue };
        let at = start + index as f64 * STEP;
        let length = if slide { STEP * 1.25 } else { STEP * GATE };
        score.push(Timed(at, [0x90, key, if accent { ACCENTED } else { PLAIN }]));
        score.push(Timed(at + length, [0x80, key, 0]));
    }
}

/// A knob turned in a straight line from one value to another over a
/// time, a control change every hundredth of a second.
fn turn(score: &mut Vec<Timed>, controller: u8, from: f64, to: f64, start: f64, length: f64) {
    let moves = (length * 100.0) as usize;
    for index in 0..=moves {
        let share = index as f64 / moves as f64;
        score.push(Timed(start + share * length, [0xb0, controller, (from + (to - from) * share).round() as u8]));
    }
}

/// The level of `samples` in decibels of full scale: peak and RMS.
fn levels(samples: &[i16]) -> (f64, f64) {
    let peak = samples.iter().map(|&sample| f64::from(sample).abs()).fold(0.0, f64::max);
    let square = samples.iter().map(|&sample| f64::from(sample).powi(2)).sum::<f64>() / samples.len() as f64;
    (20.0 * (peak / 32_768.0).log10(), 10.0 * (square / 32_768.0f64.powi(2)).log10())
}

/// The reference note the output's gain is set by, as `tests/levels.rs`
/// plays it: a held A of 220 Hz on
/// the sawtooth with the filter open, no resonance and no envelope, over
/// its first second.
fn reference() -> (f64, f64) {
    let mut synth303 = Synth303::new();
    synth303.set_patch(&Patch { cutoff: 127, resonance: 0, env_mod: 0, ..Patch::DEFAULT });
    synth303.event(0x90, REFERENCE_KEY, PLAIN);
    let mut samples = vec![0i16; SAMPLE_RATE as usize];
    synth303.render(&mut samples);
    levels(&samples)
}

fn main() {
    let output = std::env::args().nth(1).expect("usage: synth303_demo OUT.wav");
    let (peak, rms) = reference();
    println!("reference note: peak {peak:.1} dBFS, RMS {rms:.1} dBFS");

    let bar = 16.0 * STEP;
    let mut score = Vec::new();
    for index in 0..BARS {
        pattern(&mut score, index as f64 * bar);
    }
    let [_, cutoff, resonance, env_mod, _, _, waveform, _] = CONTROLLERS;
    // The filter opens over four bars and closes over the next two; the
    // resonance comes up from the third bar; the envelope's sweep widens
    // through the middle; the last two bars are the square wave.
    turn(&mut score, cutoff, 30.0, 90.0, 0.0, 4.0 * bar);
    turn(&mut score, cutoff, 90.0, 50.0, 4.0 * bar, 2.0 * bar);
    turn(&mut score, resonance, 60.0, 120.0, 2.0 * bar, 3.0 * bar);
    turn(&mut score, env_mod, 50.0, 110.0, 1.0 * bar, 4.0 * bar);
    score.push(Timed(6.0 * bar, [0xb0, waveform, 127]));
    score.sort_by(|first, second| first.0.total_cmp(&second.0));

    let mut synth303 = Synth303::new();
    synth303.set_patch(&Patch {
        cutoff: 30,
        resonance: 60,
        env_mod: 50,
        decay: 40,
        accent: 110,
        waveform: Waveform::Sawtooth,
        ..Patch::DEFAULT
    });
    let mut samples = vec![0i16; ((BARS as f64 * bar + TAIL) * f64::from(SAMPLE_RATE)) as usize];
    let mut done = 0;
    let started = std::time::Instant::now();
    for Timed(time, [status, first, second]) in score {
        let until = ((time * f64::from(SAMPLE_RATE)).round() as usize).clamp(done, samples.len());
        synth303.render(&mut samples[done..until]);
        done = until;
        synth303.event(status, first, second);
    }
    synth303.render(&mut samples[done..]);
    let took = started.elapsed().as_secs_f64();
    let seconds = samples.len() as f64 / f64::from(SAMPLE_RATE);
    let (peak, rms) = levels(&samples);
    println!("the piece: {seconds:.1} s, peak {peak:.1} dBFS, RMS {rms:.1} dBFS");
    println!("rendered in {took:.2} s, {:.0} times faster than it plays", seconds / took);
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
