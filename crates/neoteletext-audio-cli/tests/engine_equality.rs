//! Each family renders here exactly what the engine rendered for the same
//! input, sample for sample, before its devices were made a crate of their
//! own.
//!
//! The references were made from engine commit 4aa02f17 (the integration
//! branch integrate-2026-12-06b, whose instruments crate held the devices
//! then), by its own render examples: `synth303_render`,
//! `synthd_render`, `synth106_render`, `synth53_render`, `synth8_render`,
//! `synth80_render`, `synth808_render` and `effect_render`, each playing the
//! instrument through its own direct interface. synth7 and synth6581 have
//! no render example there; their references were made by a program
//! against that commit that plays the engine's MIDI interface of the
//! instrument with those examples' timing. Each reference is kept as its
//! length in samples and the 64-bit FNV-1a hash of its samples, little
//! endian, so that the test needs no recordings in the repository; the
//! inputs are in `tests/data` (`make_inputs.py` writes the MIDI files).
//!
//! synth303's references, and the tape echo's and the hall reverb's made
//! from its render, were made again on 14 December 2026, when its
//! exponential converter stopped wrapping to nothing just below a whole
//! octave (TODO-8182): the render differs from 0.71 s on, in 12,681 of
//! its 112,800 samples, the peak of every 50 ms within 1.4 dB.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "a test fails by panicking")]

use std::io;

use neoteletext_audio_cli::devices::{self, Choice, Device};
use neoteletext_audio_cli::render::{render_effect, render_midi};
use neoteletext_audio_cli::{SAMPLE_RATE, smf};

/// 64-bit FNV-1a's offset basis and prime (Fowler, Noll and Vo, "The FNV
/// Non-Cryptographic Hash Algorithm", IETF draft, section 2.2).
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
/// See [`FNV_OFFSET`].
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

fn fnv1a(samples: &[i16]) -> u64 {
    samples
        .iter()
        .flat_map(|sample| sample.to_le_bytes())
        .fold(FNV_OFFSET, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(FNV_PRIME))
}

fn data(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

/// One second, the `_render` examples' tail but synth808's.
const TAIL: u64 = SAMPLE_RATE as u64;

/// Renders `song` on the device named `name` as the command does.
fn render(name: &str, song: &str, patch: Option<&[u8]>, settings: &[(&str, &str)], tail: u64) -> Vec<i16> {
    let device = devices::find(name).unwrap().device;
    let settings: Vec<(String, String)> =
        settings.iter().map(|&(name, value)| (name.to_owned(), value.to_owned())).collect();
    let choice = Choice { patch, settings: devices::resolve(device, &settings).unwrap(), program: None, preset: None };
    let mut ready = devices::prepare(device, &choice).unwrap();
    let song = smf::read(&data(song)).unwrap();
    let mut samples = Vec::new();
    render_midi(&mut ready, &song, tail, |block| {
        samples.extend_from_slice(block);
        Ok(())
    })
    .unwrap();
    samples
}

/// Asserts `samples` are the reference's: its length and its hash.
fn assert_reference(samples: &[i16], length: usize, hash: u64) {
    assert_eq!((samples.len(), fnv1a(samples)), (length, hash));
    assert!(samples.iter().any(|&sample| sample != 0), "a silent render proves nothing");
}

#[test]
fn synth303_equals_the_engine() {
    assert_reference(&render("synth303", "mono.mid", None, &[], TAIL), 112_800, 0x6960_fe1e_af69_0ff5);
}

#[test]
fn synth303_settings_equal_the_engine_given_the_patch() {
    // The engine's example was given the patch 40 1e 6e 40 40 40 01 7f,
    // which these settings make of the default.
    let settings = [("cutoff", "30"), ("resonance", "110"), ("waveform", "square")];
    assert_reference(&render("synth303", "mono.mid", None, &settings, TAIL), 112_800, 0x2e77_9994_5d44_c6b9);
}

#[test]
fn synthd_equals_the_engine() {
    assert_reference(&render("synthd", "mono.mid", None, &[], TAIL), 112_800, 0xc7aa_876e_9fb1_a948);
}

#[test]
fn synth106_equals_the_engine() {
    assert_reference(&render("synth106", "poly.mid", None, &[], TAIL), 132_000, 0xeca0_fb4c_a5be_cb3a);
}

#[test]
fn synth60_equals_the_engine() {
    assert_reference(&render("synth60", "poly.mid", None, &[], TAIL), 132_000, 0xf76d_64cf_278e_5d27);
}

#[test]
fn synth53_equals_the_engine() {
    // Made again on 14 December 2026, when synth53's default panel moved
    // its frequency knobs from 64 to 60, the normal range (DEC-8222): the
    // render is a semitone lower.
    assert_reference(&render("synth53", "poly.mid", None, &[], TAIL), 132_000, 0x4c1a_35b2_86bf_62cd);
}

#[test]
fn synth52_equals_the_engine() {
    // The engine's example started synth52 on synth53's default panel
    // unless given a program; it was given synth52's default program of
    // the time, both frequency knobs at 64, which the file keeps: the
    // default program stands at the normal range since DEC-8222.
    let patch = data("synth52.syx");
    assert_reference(&render("synth52", "poly.mid", Some(&patch), &[], TAIL), 132_000, 0xedf4_1a96_e9a9_352e);
}

#[test]
fn synth8_equals_the_engine() {
    assert_reference(&render("synth8", "poly.mid", None, &[], TAIL), 132_000, 0x6af5_430c_9bdd_2cb3);
}

#[test]
fn synth80_equals_the_engine() {
    assert_reference(&render("synth80", "poly.mid", None, &[], TAIL), 132_000, 0x4cd3_fcd2_2d08_77ed);
}

#[test]
fn synth808_equals_the_engine() {
    // synth808's example runs two seconds past the song.
    assert_reference(&render("synth808", "drums.mid", None, &[], 2 * TAIL), 144_000, 0xbc56_e92b_1ea5_bc8c);
}

#[test]
fn synth7_equals_the_engine() {
    let voice = data("voice.syx");
    assert_reference(&render("synth7", "poly.mid", Some(&voice), &[], TAIL), 132_000, 0xaa03_e3a2_df6d_22d4);
}

#[test]
fn synth6581_equals_the_engine() {
    assert_reference(&render("synth6581", "synth6581.mid", None, &[], TAIL), 96_000, 0xfc6e_1bf9_41f1_6569);
}

#[test]
fn synth8580_equals_the_engine() {
    assert_reference(&render("synth8580", "synth6581.mid", None, &[], TAIL), 96_000, 0xe003_124e_c162_b041);
}

/// Plays `input` through effect `name` with `settings` as the command does,
/// with the recording at full level into input 0.
fn effect(name: &str, input: &[i16], settings: &[(&str, &str)]) -> Vec<i16> {
    let Device::Effect(kind) = devices::find(name).unwrap().device else { panic!("{name} is an effect") };
    let mut named = vec![("input_0".to_owned(), "127".to_owned())];
    named.extend(settings.iter().map(|&(name, value)| (name.to_owned(), value.to_owned())));
    let settings = devices::resolve(Device::Effect(kind), &named).unwrap();
    let mut source = input.iter().copied();
    let mut samples = Vec::new();
    render_effect(
        kind,
        &settings,
        TAIL,
        |block| {
            let mut count = 0;
            for (place, sample) in block.iter_mut().zip(&mut source) {
                *place = sample;
                count += 1;
            }
            Ok::<usize, io::Error>(count)
        },
        |block| {
            samples.extend_from_slice(block);
            Ok(())
        },
    )
    .unwrap();
    samples
}

#[test]
fn tapeecho_equals_the_engine() {
    // The engine's example was given controllers 20=127, 102=90, 27=2 and
    // 59=44: input 0 full, feedback 90, and the time 2 × 128 + 44 = 300 ms.
    let source = render("synth303", "mono.mid", None, &[], TAIL);
    let samples = effect("tapeecho", &source, &[("feedback", "90"), ("time", "300")]);
    assert_reference(&samples, 160_800, 0x0e8b_4ac9_e800_a844);
}

#[test]
fn hallreverb_equals_the_engine() {
    let source = render("synth303", "mono.mid", None, &[], TAIL);
    assert_reference(&effect("hallreverb", &source, &[]), 160_800, 0x430d_99d9_78c5_d21c);
}
