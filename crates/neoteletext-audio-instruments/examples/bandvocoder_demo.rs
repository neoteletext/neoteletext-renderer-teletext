//! Vocodes a speech file twice, as a page would play it on audio channel 0
//! (`~/devel/synthesizer-reference/vocoder/design.md` section 2): first with
//! the vocoder's own carrier playing a sequence of eight-note chords, the
//! vocoder on channel 1; then with a second file as the carrier on channel
//! 1, the vocoder on channel 2. Both halves go, one after the other, into a
//! WAV file of what the view's mixer would sum, the vocoder taking its
//! inputs' direct sound:
//!
//! `cargo run --release -p neoteletext-audio-instruments --features bandvocoder --example bandvocoder_demo -- speech.wav carrier.wav out.wav [CONTROLLER=VALUE ...]`
//!
//! Each `CONTROLLER=VALUE` is a control change added to the vocoder's setup
//! block in both halves (`104=127` for 32 bands). The inputs are 16-bit PCM
//! at 48 kHz, mono or stereo (averaged). It prints the time the vocoder
//! took for each 128-sample block, on average, in each half.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "an example, reading files it trusts with indices"
)]

use std::time::Instant;

use neoteletext_audio_instruments::SAMPLE_RATE;
use neoteletext_audio_instruments::effects::bandvocoder::{CARRIER, MODULATOR};
use neoteletext_audio_instruments::effects::common::{INPUT_LEVEL_FIRST, TAKE_MASK};
use neoteletext_audio_instruments::effects::{CHANNELS, Family, PULLED_BLOCK_SAMPLES};
use neoteletext_audio_instruments::local::Local;
use neoteletext_audio_instruments::midi::block::BlockWriter;
use neoteletext_audio_instruments::midi::{Banks, ChannelMessage, DATA_MAX, MOST_BLOCK_BYTES, Message, status};

/// The speech's channel.
const SPEECH: u8 = 0;
/// The carrier file's channel in the second half.
const CARRIER_CHANNEL: u8 = 1;
/// Seconds each chord sounds.
const CHORD_SECONDS: usize = 2;
/// The chords the own carrier plays, eight keys each, round and round: C
/// major, A minor, F major and G major, spread over three octaves.
const CHORDS: [[u8; 8]; 4] = [
    [36, 43, 48, 52, 55, 60, 64, 67],
    [33, 40, 45, 48, 52, 57, 60, 64],
    [29, 36, 41, 45, 48, 53, 57, 60],
    [31, 38, 43, 47, 50, 55, 59, 62],
];
/// Silence between the two halves, in seconds.
const GAP_SECONDS: usize = 1;
/// Seconds rendered after the speech ends, for the release.
const TAIL_SECONDS: usize = 1;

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

/// A control change at tick 0.
fn change(controller: u8, value: u8) -> Message<'static> {
    Message::Channel(ChannelMessage::new(status::CONTROL_CHANGE, 0, controller, value))
}

/// The vocoder for `changes` in its setup block.
fn vocoder(changes: &[(u8, u8)]) -> Local<Vec<i16>, Vec<i32>> {
    let family = Family::from_name("bandvocoder").expect("the build has the vocoder");
    let mut buffer = [0_u8; MOST_BLOCK_BYTES];
    let mut setup = BlockWriter::new(&mut buffer);
    for &(controller, value) in changes {
        setup.push(0, &change(controller, value)).expect("the setup block holds the settings");
    }
    let setup = setup.bytes();
    let storage = family.storage(setup);
    let mut effect = Local::effect(family, setup, vec![0_i16; storage.cells], vec![0_i32; storage.words])
        .expect("the storage the family asked for");
    let played = effect.start_with(&Banks::none(), setup);
    assert_eq!(played.passed_over, 0, "every setting is the vocoder's");
    effect
}

/// Renders `length` samples of `effect` from `sources`, each heard on its
/// channel one pulled block late, calling `before` with each block's first
/// sample before it; returns the samples and the seconds the effect took.
fn render(
    effect: &mut Local<Vec<i16>, Vec<i32>>,
    sources: &[(u8, &[i16])],
    length: usize,
    mut before: impl FnMut(&mut Local<Vec<i16>, Vec<i32>>, usize),
) -> (Vec<i16>, f64) {
    let mut out = Vec::with_capacity(length);
    let mut heard: [Vec<i16>; CHANNELS] = Default::default();
    let mut block = [0_i16; PULLED_BLOCK_SAMPLES];
    let mut seconds = 0.0;
    for start in (0..length).step_by(PULLED_BLOCK_SAMPLES) {
        let samples = PULLED_BLOCK_SAMPLES.min(length - start);
        before(effect, start);
        let taps: [&[i16]; CHANNELS] = core::array::from_fn(|channel| heard[channel].as_slice());
        let began = Instant::now();
        effect.render_effect(&taps, &mut block[..samples]);
        seconds += began.elapsed().as_secs_f64();
        // Every source is taken: only the vocoder is heard.
        out.extend_from_slice(&block[..samples]);
        for &(channel, source) in sources {
            heard[usize::from(channel)] =
                (start..start + samples).map(|at| source.get(at).copied().unwrap_or(0)).collect();
        }
    }
    (out, seconds)
}

/// The average microseconds a block.
fn per_block(seconds: f64, samples: usize) -> f64 {
    seconds * 1.0e6 / (samples as f64 / PULLED_BLOCK_SAMPLES as f64)
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [speech, carrier, output, settings @ ..] = arguments.as_slice() else {
        panic!("usage: bandvocoder_demo SPEECH.wav CARRIER.wav OUT.wav [CONTROLLER=VALUE ...]");
    };
    let extra: Vec<(u8, u8)> = settings
        .iter()
        .map(|setting| {
            let (controller, value) = setting.split_once('=').expect("CONTROLLER=VALUE");
            (controller.parse().expect("a controller"), value.parse().expect("a value"))
        })
        .collect();
    let speech = read_wav(&std::fs::read(speech).expect("the speech is read"));
    let carrier = read_wav(&std::fs::read(carrier).expect("the carrier is read"));
    let length = speech.len() + TAIL_SECONDS * SAMPLE_RATE as usize;
    let chord_samples = CHORD_SECONDS * SAMPLE_RATE as usize;
    let full = DATA_MAX;

    // The own carrier: the speech on channel 0, heard and taken.
    let mut changes = vec![(INPUT_LEVEL_FIRST + SPEECH, full), (TAKE_MASK, 1 << SPEECH), (MODULATOR, SPEECH)];
    changes.extend_from_slice(&extra);
    let mut own = vocoder(&changes);
    let mut playing: Option<[u8; 8]> = None;
    let speech_end = speech.len();
    let (first, first_seconds) = render(&mut own, &[(SPEECH, &speech)], length, |effect, start| {
        let wanted = (start < speech_end).then(|| CHORDS[start / chord_samples % CHORDS.len()]);
        if wanted != playing {
            for key in playing.iter().flatten() {
                effect.channel_message(status::NOTE_OFF, *key, 0, &Banks::none());
            }
            for key in wanted.iter().flatten() {
                effect.channel_message(status::NOTE_ON, *key, full, &Banks::none());
            }
            playing = wanted;
        }
    });

    // The second file as carrier: speech on 0, carrier on 1, both taken.
    let mut changes = vec![
        (INPUT_LEVEL_FIRST + SPEECH, full),
        (INPUT_LEVEL_FIRST + CARRIER_CHANNEL, full),
        (TAKE_MASK, (1 << SPEECH) | (1 << CARRIER_CHANNEL)),
        (MODULATOR, SPEECH),
        (CARRIER, CARRIER_CHANNEL),
    ];
    changes.extend_from_slice(&extra);
    let mut other = vocoder(&changes);
    let (second, second_seconds) =
        render(&mut other, &[(SPEECH, &speech), (CARRIER_CHANNEL, &carrier)], length, |_, _| {});

    let mut mixed = first;
    mixed.extend(std::iter::repeat_n(0, GAP_SECONDS * SAMPLE_RATE as usize));
    mixed.extend(second);
    let peak = mixed.iter().map(|sample| sample.unsigned_abs()).max().unwrap_or(0);
    eprintln!(
        "own carrier: {:.1} µs a block; carrier file: {:.1} µs a block; peak {peak}",
        per_block(first_seconds, length),
        per_block(second_seconds, length)
    );
    std::fs::write(output, wav(&mixed)).expect("the output is written");
}
