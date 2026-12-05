//! Renders a test score through the hall reverb, for listening
//! (`~/devel/synthesizer-reference/reverb/design.md` section 11): clicks, a
//! drum phrase, a held chord, then silence, three times over:
//!
//! 1. at the default settings (decay 1.99 s);
//! 2. with a decay of 10.2 s (controller 102 at 91), the size being fixed
//!    at 0.80 (DEC-7771 version 3), so that the design's "largest size" is
//!    not available;
//! 3. frozen: the reverb is frozen (controller 102 at 127) a second into
//!    the chord, held so for six seconds after the chord ends, then let go
//!    back to the default decay.
//!
//! `cargo run --release -p neoteletext-audio-instruments --features hallreverb --example hallreverb_demo -- out.wav`
//!
//! The score plays on audio channel 0 and the reverb on channel 1 as a
//! send (input level 127, no take, mix all wet), hearing channel 0 one
//! pulled block late as through the mixer's taps; the file is what the
//! view's mixer would sum, the direct sound and the reverb: 48 kHz, 16
//! bits, mono.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    clippy::float_arithmetic,
    reason = "an example, synthesising its score in floating point with indices"
)]

use neoteletext_audio_instruments::SAMPLE_RATE;
use neoteletext_audio_instruments::effects::hallreverb::laws;
use neoteletext_audio_instruments::effects::{CHANNELS, Family, PULLED_BLOCK_SAMPLES};
use neoteletext_audio_instruments::local::Local;
use neoteletext_audio_instruments::midi::block::BlockWriter;
use neoteletext_audio_instruments::midi::{Banks, ChannelMessage, MOST_BLOCK_BYTES, Message, status};
use std::f64::consts::TAU;

/// The output rate as a float.
const RATE: f64 = SAMPLE_RATE as f64;
/// The score's peak, as a share of full scale: room for the reverb on top.
const LEVEL: f64 = 0.45;
/// The silence between the three renders, in seconds.
const GAP_SECONDS: f64 = 1.0;
/// Where the chord starts in the score, in seconds.
const CHORD_START: f64 = 4.5;
/// How long the chord is held, in seconds.
const CHORD_SECONDS: f64 = 3.0;

/// A small generator of noise (Marsaglia, "Xorshift RNGs", 2003, the 32-bit
/// shifts 13, 17 and 5), from -1 to 1.
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        f64::from(self.0) / f64::from(u32::MAX) * 2.0 - 1.0
    }
}

/// Adds `sound(t)` for `seconds` from `start` into `score`.
fn add(score: &mut [f64], start: f64, seconds: f64, mut sound: impl FnMut(f64) -> f64) {
    let first = (start * RATE) as usize;
    for (index, place) in score.iter_mut().skip(first).take((seconds * RATE) as usize).enumerate() {
        *place += sound(index as f64 / RATE);
    }
}

/// The score: four clicks a half second apart; a bar of kick, snare and
/// closed hat at 120 beats a minute; a held C major chord; then silence
/// for `silence` seconds.
fn score(silence: f64) -> Vec<f64> {
    let length = CHORD_START + CHORD_SECONDS + silence;
    let mut score = vec![0.0; (length * RATE) as usize];
    // Clicks: a single sample each.
    for click in 0..4 {
        score[(f64::from(click) * 0.5 * RATE) as usize] = 1.0;
    }
    // The drum phrase, eighth notes from 2 s.
    let mut noise = Noise(0x2545_F491);
    let eighth = 0.25;
    for step in 0..8 {
        let at = 2.0 + f64::from(step) * eighth;
        if step % 4 == 0 {
            // Kick: a sine falling from 120 to 50 Hz, decaying.
            let mut phase = 0.0;
            add(&mut score, at, 0.3, |t| {
                phase += TAU * (50.0 + 70.0 * (-t * 30.0).exp()) / RATE;
                phase.sin() * (-t * 12.0).exp()
            });
        }
        if step % 4 == 2 {
            // Snare: noise and a 190 Hz body.
            add(&mut score, at, 0.2, |t| (0.7 * noise.next() + 0.5 * (TAU * 190.0 * t).sin()) * (-t * 25.0).exp());
        }
        // Closed hat: noise less its own previous sample, short.
        let mut last = 0.0;
        add(&mut score, at, 0.05, |t| {
            let now = noise.next();
            let high = now - last;
            last = now;
            0.25 * high * (-t * 90.0).exp()
        });
    }
    // The chord: C4, E4, G4 and C5, each with a few soft harmonics, a 20 ms
    // rise and a 300 ms fall.
    for frequency in [261.63, 329.63, 392.0, 523.25] {
        add(&mut score, CHORD_START, CHORD_SECONDS, |t| {
            let shape = (t / 0.02).min(1.0) * ((CHORD_SECONDS - t) / 0.3).clamp(0.0, 1.0);
            let tone: f64 = (1..=4)
                .map(|harmonic| (TAU * frequency * f64::from(harmonic) * t).sin() / f64::from(harmonic * harmonic))
                .sum();
            0.22 * shape * tone
        });
    }
    score
}

/// A control change on any MIDI channel: an effect is one part.
fn change(controller: u8, value: u8) -> ChannelMessage {
    ChannelMessage::new(status::CONTROL_CHANGE, 0, controller, value)
}

/// `score` through the reverb set up by `settings`, with the control
/// changes `later` at their times in seconds, mixed with the direct sound.
fn render(score: &[f64], settings: &[(u8, u8)], later: &[(f64, u8, u8)]) -> Vec<i16> {
    let family = Family::from_name("hallreverb").expect("the build has the hall reverb");
    let mut buffer = [0_u8; MOST_BLOCK_BYTES];
    let mut setup = BlockWriter::new(&mut buffer);
    // Hear channel 0 at full, as a send: the direct sound is the mixer's.
    for &(controller, value) in [(20, 127)].iter().chain(settings) {
        setup.push(0, &Message::Channel(change(controller, value))).expect("the setup block holds the settings");
    }
    let setup = setup.bytes();
    let storage = family.storage(setup);
    let mut effect = Local::effect(family, setup, vec![0_i16; storage.cells], vec![0_i32; storage.words])
        .expect("the storage the family asked for");
    let _ = effect.start_with(&Banks::none(), setup);

    let samples: Vec<i16> =
        score.iter().map(|&value| (value * LEVEL * 32_767.0).round().clamp(-32_768.0, 32_767.0) as i16).collect();
    let mut mixed = Vec::with_capacity(samples.len());
    let mut heard: &[i16] = &[];
    let mut block = [0_i16; PULLED_BLOCK_SAMPLES];
    let mut pending = later.iter().peekable();
    for start in (0..samples.len()).step_by(PULLED_BLOCK_SAMPLES) {
        while let Some(&&(at, controller, value)) = pending.peek() {
            if (at * RATE) as usize > start {
                break;
            }
            let _ = effect.channel_message(status::CONTROL_CHANGE, controller, value, &Banks::none());
            pending.next();
        }
        let length = PULLED_BLOCK_SAMPLES.min(samples.len() - start);
        let mut taps: [&[i16]; CHANNELS] = [&[]; CHANNELS];
        taps[0] = heard;
        effect.render_effect(&taps, &mut block[..length]);
        let played = &samples[start..start + length];
        for (&dry, &wet) in played.iter().zip(&block[..length]) {
            mixed.push((i32::from(dry) + i32::from(wet)).clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16);
        }
        heard = played;
    }
    mixed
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

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [output] = arguments.as_slice() else { panic!("usage: hallreverb_demo OUT.wav") };
    let defaults = render(&score(6.0), &[], &[]);
    let long = render(&score(16.0), &[(laws::DECAY, 91)], &[]);
    let default_decay = laws::DEFAULTS[0];
    let frozen = render(
        &score(14.0),
        &[],
        &[
            (CHORD_START + 1.0, laws::DECAY, laws::FREEZE),
            (CHORD_START + CHORD_SECONDS + 6.0, laws::DECAY, default_decay),
        ],
    );
    let gap = vec![0_i16; (GAP_SECONDS * RATE) as usize];
    let all: Vec<i16> = [defaults, gap.clone(), long, gap, frozen].concat();
    std::fs::write(output, wav(&all)).expect("the demonstration is written");
    eprintln!("{output}: {:.1} s", all.len() as f64 / RATE);
}
