//! Writes the hall reverb's impulse response at given settings, for the
//! design's figures (`~/devel/synthesizer-reference/reverb/design.md`
//! section 9), and says when it reaches exact zero and goes idle:
//!
//! `cargo run --release -p neoteletext-audio-instruments --features hallreverb --example hallreverb_impulse -- out.wav [CONTROLLER=VALUE ...] [seconds=S] [burst=MS] [freeze=S] [time=BLOCKS]`
//!
//! The kernel is driven alone, without the path's levels and mix: its
//! input is one sample at full scale (2²³ in the effect's signal) and then
//! silence, and its output is written as it comes, a 32-bit PCM WAV file
//! at 48 kHz in the effect's signal units (full scale 2²³), so that a tail
//! far below a 16-bit sample is kept for the measures. Each
//! `CONTROLLER=VALUE` sets one of the reverb's controllers (102 to 110)
//! before the first sample. `seconds=S` (10 by default) is the length
//! written; the render goes on past it, up to ten minutes, to find exact
//! zero. `burst=MS` gives full-scale noise for MS milliseconds in place
//! of the impulse, to fill the reverb at a level music would. `freeze=S` freezes the reverb (controller 102 to 127) S seconds
//! in, the impulse already inside it. `time=BLOCKS` also times that many 128-sample blocks of noise at
//! full scale, best of five runs, and prints the cost per block.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "an example, writing a file with indices"
)]

use neoteletext_audio_instruments::SAMPLE_RATE;
use neoteletext_audio_instruments::effects::hallreverb::{HallReverb, laws};
use neoteletext_audio_instruments::effects::{CHANNELS, FULL_SCALE, Inputs, Kernel, PULLED_BLOCK_SAMPLES};
use std::time::Instant;

/// The longest render searched for exact zero, in seconds.
const MOST_SECONDS: usize = 600;
/// Timing runs, of which the best is kept.
const RUNS: usize = 5;

/// A WAV file of 32-bit mono PCM samples at the output rate.
fn wav(samples: &[i32]) -> Vec<u8> {
    let bytes = u32::try_from(samples.len() * 4).expect("a short file");
    let mut file = Vec::with_capacity(samples.len() * 4 + 44);
    file.extend_from_slice(b"RIFF");
    file.extend_from_slice(&(36 + bytes).to_le_bytes());
    file.extend_from_slice(b"WAVEfmt ");
    // PCM, one channel, 32 bits.
    file.extend_from_slice(&16u32.to_le_bytes());
    file.extend_from_slice(&1u16.to_le_bytes());
    file.extend_from_slice(&1u16.to_le_bytes());
    file.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    file.extend_from_slice(&(SAMPLE_RATE * 4).to_le_bytes());
    file.extend_from_slice(&4u16.to_le_bytes());
    file.extend_from_slice(&32u16.to_le_bytes());
    file.extend_from_slice(b"data");
    file.extend_from_slice(&bytes.to_le_bytes());
    for sample in samples {
        file.extend_from_slice(&sample.to_le_bytes());
    }
    file
}

/// The next sample of white noise at full scale (Marsaglia, "Xorshift
/// RNGs", 2003, the 32-bit shifts 13, 17 and 5).
fn noise(state: &mut u32) -> i32 {
    *state ^= *state << 13;
    *state ^= *state >> 17;
    *state ^= *state << 5;
    // A word's top 24 bits, signed: the effect's full scale, 2²³.
    state.cast_signed() >> 8
}

/// A reverb at the settings given.
fn reverb(settings: &[(u8, u8)]) -> HallReverb<Vec<i16>, Vec<i32>> {
    let storage = HallReverb::<Vec<i16>, Vec<i32>>::storage(&());
    let mut reverb = HallReverb::new(&(), vec![0_i16; storage.cells], vec![0_i32; storage.words])
        .expect("the storage the kernel asked for");
    for &(controller, value) in settings {
        let _ = reverb.control(controller, value);
    }
    reverb
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [output, rest @ ..] = arguments.as_slice() else {
        panic!("usage: hallreverb_impulse OUT.wav [CONTROLLER=VALUE ...] [seconds=S] [time=BLOCKS]");
    };
    let mut settings = Vec::new();
    let mut seconds = 10_usize;
    let mut time_blocks = 0_usize;
    let mut freeze_at = None;
    let mut burst = 0_usize;
    for setting in rest {
        let (name, value) = setting.split_once('=').unwrap_or_else(|| panic!("{setting}: give NAME=VALUE"));
        match name {
            "seconds" => seconds = value.parse().expect("whole seconds"),
            "time" => time_blocks = value.parse().expect("a count of blocks"),
            "burst" => burst = value.parse::<usize>().expect("milliseconds") * SAMPLE_RATE as usize / 1_000,
            "freeze" => freeze_at = Some(value.parse::<usize>().expect("whole seconds") * SAMPLE_RATE as usize),
            _ => settings.push((name.parse().expect("a controller"), value.parse().expect("a value, 0 to 127"))),
        }
    }

    let mut kernel = reverb(&settings);
    eprintln!(
        "storage {} bytes; pre-delay {} samples; early taps at {:?} samples; tail bound {:?} samples",
        HallReverb::<Vec<i16>, Vec<i32>>::storage(&()).bytes().unwrap_or(0),
        kernel.pre_delay(),
        kernel.early_times(),
        kernel.tail()
    );
    let written = seconds * SAMPLE_RATE as usize;
    let most = MOST_SECONDS * SAMPLE_RATE as usize;
    let mut response = Vec::with_capacity(written);
    let mut channels = [[0_i32; PULLED_BLOCK_SAMPLES]; CHANNELS];
    channels[0][0] = FULL_SCALE;
    let mut block = [0_i32; PULLED_BLOCK_SAMPLES];
    let (mut last_sound, mut idle_at, mut first_sound) = (None, None, None);
    let mut done = 0_usize;
    let mut state = 1_u32;
    while done < most {
        if burst > 0 {
            for (offset, sample) in channels[0].iter_mut().enumerate() {
                *sample = if done + offset < burst { noise(&mut state) } else { 0 };
            }
        }
        if freeze_at.is_some_and(|at| at <= done) {
            freeze_at = None;
            let _ = kernel.control(laws::DECAY, laws::FREEZE);
        }
        kernel.process(&Inputs::new(&channels, PULLED_BLOCK_SAMPLES), &mut block);
        if burst == 0 {
            channels[0][0] = 0;
        }
        for (offset, &sample) in block.iter().enumerate() {
            if sample != 0 {
                first_sound.get_or_insert(done + offset);
                last_sound = Some(done + offset);
            }
        }
        if done < written {
            response.extend_from_slice(&block[..PULLED_BLOCK_SAMPLES.min(written - done)]);
        }
        done += PULLED_BLOCK_SAMPLES;
        if kernel.is_idle() {
            idle_at.get_or_insert(done);
            if done >= written {
                break;
            }
        }
    }
    std::fs::write(output, wav(&response)).expect("the response is written");
    let in_seconds = |samples: Option<usize>| samples.map(|samples| samples as f64 / f64::from(SAMPLE_RATE));
    eprintln!(
        "first sound at sample {first_sound:?}; last sound at {:?} s; idle at {:?} s",
        in_seconds(last_sound),
        in_seconds(idle_at)
    );

    if time_blocks > 0 {
        let mut kernel = reverb(&settings);
        let mut state = 1_u32;
        let mut noise = [[0_i32; PULLED_BLOCK_SAMPLES]; CHANNELS];
        let mut best = f64::MAX;
        for _ in 0..RUNS {
            let start = Instant::now();
            for _ in 0..time_blocks {
                // Noise on one channel, so that the kernel never idles.
                for sample in &mut noise[0] {
                    *sample = self::noise(&mut state);
                }
                kernel.process(&Inputs::new(&noise, PULLED_BLOCK_SAMPLES), &mut block);
                std::hint::black_box(&block);
            }
            best = best.min(start.elapsed().as_secs_f64() * 1e6 / time_blocks as f64);
        }
        eprintln!("{best:.2} µs per {PULLED_BLOCK_SAMPLES}-sample block (best of {RUNS} runs of {time_blocks})");
    }
}
