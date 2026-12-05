//! Plays a WAV file through an effect family, as a page would play a
//! sound on audio channel 0 and the effect on channel 1, and writes what
//! the view's mixer would sum, for the device writers and for listening
//! (`neoteletext-common/docs/audio/effects.md` section 13 step 1):
//!
//! `cargo run --release -p neoteletext-audio-instruments --features effects --example effect_render -- in.wav out.wav passthrough 20=127 [CONTROLLER=VALUE ...] [tail=SECONDS]`
//!
//! The input is 16-bit PCM at 48 kHz, mono or stereo (whose two channels
//! are averaged). The family is named as `effects::Family::name` names it.
//! Each `CONTROLLER=VALUE` is a control change of the effect's setup block,
//! in order, at tick 0 (RULE-60): an effect hears nothing until an input
//! level is set, so `20=127` hears channel 0 at full. The effect hears
//! channel 0 one pulled block late, as through the mixer's taps; channel
//! 0's direct sound is in the sum unless the take mask (`24=1`) takes it,
//! with the effect at its channel's full gain. `tail=SECONDS` (1 by
//! default) runs on after the input ends. The output is 48 kHz, 16 bits,
//! mono.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "an example, reading a file it trusts with indices"
)]

use neoteletext_audio_instruments::SAMPLE_RATE;
use neoteletext_audio_instruments::effects::{CHANNELS, Family, MOST_EFFECT_BYTES, PULLED_BLOCK_SAMPLES};
use neoteletext_audio_instruments::local::Local;
use neoteletext_audio_instruments::midi::block::BlockWriter;
use neoteletext_audio_instruments::midi::{Banks, ChannelMessage, MOST_BLOCK_BYTES, Message, status};

/// The audio channel the source plays on, below the effect's.
const SOURCE: usize = 0;

/// The 16-bit samples of a WAV file of PCM at the output rate, its
/// channels averaged.
fn read_wav(data: &[u8]) -> Vec<i16> {
    assert!(data.len() >= 12 && &data[..4] == b"RIFF" && &data[8..12] == b"WAVE", "a WAV file");
    let (mut at, mut channels) = (12, 0_usize);
    while at + 8 <= data.len() {
        let length = u32::from_le_bytes([data[at + 4], data[at + 5], data[at + 6], data[at + 7]]) as usize;
        let body = &data[at + 8..(at + 8 + length).min(data.len())];
        match &data[at..at + 4] {
            b"fmt " => {
                let format = u16::from_le_bytes([body[0], body[1]]);
                channels = usize::from(u16::from_le_bytes([body[2], body[3]]));
                let rate = u32::from_le_bytes([body[4], body[5], body[6], body[7]]);
                let bits = u16::from_le_bytes([body[14], body[15]]);
                assert!(format == 1 && bits == 16 && (1..=2).contains(&channels), "16-bit PCM, mono or stereo");
                assert_eq!(rate, SAMPLE_RATE, "the output rate");
            }
            b"data" => {
                assert!(channels > 0, "the format before the samples");
                return body
                    .chunks_exact(2 * channels)
                    .map(|frame| {
                        let sum: i32 =
                            frame.as_chunks::<2>().0.iter().map(|pair| i32::from(i16::from_le_bytes(*pair))).sum();
                        (sum / i32::try_from(channels).expect("one or two channels")) as i16
                    })
                    .collect();
            }
            _ => {}
        }
        // Chunks are padded to an even length.
        at += 8 + length + (length & 1);
    }
    panic!("no samples in the file");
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
    let [input, output, family, settings @ ..] = arguments.as_slice() else {
        panic!("usage: effect_render IN.wav OUT.wav FAMILY [CONTROLLER=VALUE ...] [tail=SECONDS]");
    };
    let family = Family::from_name(family).unwrap_or_else(|| panic!("no effect family is named {family}"));
    let mut buffer = [0_u8; MOST_BLOCK_BYTES];
    let mut setup = BlockWriter::new(&mut buffer);
    let mut tail_seconds = 1.0_f64;
    for setting in settings {
        let (name, value) = setting.split_once('=').unwrap_or_else(|| panic!("{setting}: give NAME=VALUE"));
        if name == "tail" {
            tail_seconds = value.parse().expect("a number of seconds");
            continue;
        }
        let controller: u8 = name.parse().expect("a controller, 0 to 127");
        let value: u8 = value.parse().expect("a value, 0 to 127");
        let change = ChannelMessage::new(status::CONTROL_CHANGE, 0, controller, value);
        setup.push(0, &Message::Channel(change)).expect("the setup block holds the settings");
    }
    let setup = setup.bytes();

    let storage = family.storage(setup);
    let bytes = storage.bytes().expect("a storage that fits memory");
    assert!(bytes <= MOST_EFFECT_BYTES, "{bytes} bytes of storage, past MOST_EFFECT_BYTES");
    let mut effect = Local::effect(family, setup, vec![0_i16; storage.cells], vec![0_i32; storage.words])
        .expect("the storage the family asked for");
    let played = effect.start_with(&Banks::none(), setup);
    eprintln!(
        "{}: {bytes} bytes of storage; setup: {} events, {} passed over",
        family.name(),
        played.events,
        played.passed_over
    );

    let source = read_wav(&std::fs::read(input).expect("the input is read"));
    let length = source.len() + (tail_seconds * f64::from(SAMPLE_RATE)) as usize;
    let mut mixed = Vec::with_capacity(length);
    // The source's last pulled block, which the effect hears in this one
    // (the mixer's taps, one pulled block late); none before the first.
    let mut heard: Vec<i16> = Vec::new();
    let mut block = [0_i16; PULLED_BLOCK_SAMPLES];
    for start in (0..length).step_by(PULLED_BLOCK_SAMPLES) {
        let samples = PULLED_BLOCK_SAMPLES.min(length - start);
        let mut taps: [&[i16]; CHANNELS] = [&[]; CHANNELS];
        taps[SOURCE] = &heard;
        effect.render_effect(&taps, &mut block[..samples]);
        // With the effect at its channel's full gain, a taken channel's
        // direct path is left out whole (effects.md section 2 item 3).
        let direct = effect.take() >> SOURCE & 1 == 0;
        let played: Vec<i16> = (start..start + samples).map(|at| source.get(at).copied().unwrap_or(0)).collect();
        for (&dry, &wet) in played.iter().zip(&block[..samples]) {
            let dry = if direct { i32::from(dry) } else { 0 };
            mixed.push((dry + i32::from(wet)).clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16);
        }
        heard = played;
    }
    std::fs::write(output, wav(&mixed)).expect("the output is written");
}
