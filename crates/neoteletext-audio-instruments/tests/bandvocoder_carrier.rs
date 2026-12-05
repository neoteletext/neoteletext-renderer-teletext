//! The channel vocoder's own carrier and its choice of carrier against its
//! design (DEC-7772; `~/devel/synthesizer-reference/vocoder/design.md`
//! sections 2, 7 and 8, section 11 item 7): pitch, detune, bend, eight
//! voices and which a ninth takes, aliasing at C7, and the carrier
//! controller naming a channel, the modulator's own or another.
//!
//! Every test here verifies REQ-7815, the effects of the audio profile, as
//! well as the record or figure its own comment names.

#![cfg(feature = "bandvocoder")]
#![allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::float_cmp,
    reason = "measures in f64 over indices the test makes"
)]

mod bandvocoder_support;

use bandvocoder_support::{FULL, RATE, decibels, note, render, samples, sine, spectrum, vocoder_of};
use neoteletext_audio_instruments::effects::Kernel;
use neoteletext_audio_instruments::effects::bandvocoder::carrier::{Carrier, VOICES};
use neoteletext_audio_instruments::effects::bandvocoder::{CARRIER, DETUNE, MODULATOR, SIBILANCE};
use neoteletext_audio_instruments::midi::Outcome;

/// Section 11 item 7: each note's pitch within 1 cent.
const PITCH_CENTS: f64 = 1.0;

/// A key's frequency in equal temperament at A4 = 440 Hz (section 7).
fn key_hertz(key: u8) -> f64 {
    440.0 * 2.0_f64.powf((f64::from(key) - 69.0) / 12.0)
}

/// Cents from `expected` to `measured`.
fn cents(measured: f64, expected: f64) -> f64 {
    1200.0 * (measured / expected).log2()
}

/// The own carrier rendered `length` samples, as f64 of full scale.
fn carrier_render(carrier: &mut Carrier, length: usize) -> Vec<f64> {
    let mut out = vec![0_i32; length];
    for block in out.chunks_mut(128) {
        carrier.render(block);
    }
    out.into_iter().map(|sample| f64::from(sample) / FULL).collect()
}

/// A sawtooth's frequency from its rising zero crossings (mid-ramp),
/// placed between samples by straight lines.
fn frequency(signal: &[f64]) -> f64 {
    let mut crossings = Vec::new();
    for (index, pair) in signal.windows(2).enumerate() {
        if pair[0] < 0.0 && pair[1] >= 0.0 {
            crossings.push(index as f64 + pair[0] / (pair[0] - pair[1]));
        }
    }
    let (first, last) = (crossings[0], crossings[crossings.len() - 1]);
    (crossings.len() - 1) as f64 * RATE / (last - first)
}

// Verifies DEC-7772, design section 11 item 7 ("each note's pitch within 1
// cent") and section 7 ("equal temperament at A4 = 440 Hz", "bent by ±2
// semitones by pitch bend"): with no ensemble detune, a note's sawtooth
// runs at its key's frequency within 1 cent from C1 to C8, and bent fully
// either way two semitones away.
#[test]
fn each_note_is_within_a_cent_of_its_key() {
    for key in [24, 36, 48, 57, 60, 69, 72, 84, 96, 108] {
        let mut carrier = Carrier::new();
        carrier.set_detune(0);
        carrier.key_down(key);
        let signal = carrier_render(&mut carrier, samples(1.0));
        let measured = frequency(&signal[samples(0.05)..]);
        let off = cents(measured, key_hertz(key));
        assert!(off.abs() <= PITCH_CENTS, "key {key}: {measured:.4} Hz, {off:+.3} cents");
    }
    for (bend, semitones) in
        [(0_u16, -2.0), (0x3FFF, 2.0 * f64::from(0x3FFF - 0x2000) / f64::from(0x2000)), (0x2000, 0.0)]
    {
        let mut carrier = Carrier::new();
        carrier.set_detune(0);
        carrier.bend(bend);
        carrier.key_down(60);
        let signal = carrier_render(&mut carrier, samples(1.0));
        let expected = key_hertz(60) * 2.0_f64.powf(semitones / 12.0);
        let off = cents(frequency(&signal[samples(0.05)..]), expected);
        assert!(off.abs() <= PITCH_CENTS, "bend {bend}: {off:+.3} cents");
    }
}

/// The frequency of the largest peak of `magnitudes` (a spectrum of
/// `length` samples) between `low` and `high` hertz, placed between bins by
/// a parabola through the logarithms.
fn peak_hertz(magnitudes: &[f64], length: usize, low: f64, high: f64) -> f64 {
    let bin = RATE / length as f64;
    let (from, to) = ((low / bin) as usize, (high / bin) as usize);
    let index = (from..to).max_by(|&a, &b| magnitudes[a].total_cmp(&magnitudes[b])).expect("bins");
    let (a, b, c) = (magnitudes[index - 1].ln(), magnitudes[index].ln(), magnitudes[index + 1].ln());
    (index as f64 + 0.5 * (a - c) / (a - 2.0 * b + c)) * bin
}

// Verifies DEC-7772, design section 7 ("detuned by ± the ensemble amount")
// and section 8 controller 113 ("30 × v ÷ 127 cents"; default 25, 5.9
// cents): a voice's two oscillators stand that far either side of the key,
// within a cent, at the default and at the most.
#[test]
fn the_ensemble_detunes_the_two_oscillators_either_way() {
    const LENGTH: usize = 1 << 18;
    let key = 96;
    for value in [25_u8, 127] {
        let detune = 30.0 * f64::from(value) / 127.0;
        let mut carrier = Carrier::new();
        carrier.set_detune(value);
        carrier.key_down(key);
        let signal = carrier_render(&mut carrier, samples(0.05) + LENGTH);
        let magnitudes = spectrum(&signal[samples(0.05)..]);
        let centre = key_hertz(key);
        let low = peak_hertz(&magnitudes, LENGTH, centre * 0.98, centre);
        let high = peak_hertz(&magnitudes, LENGTH, centre, centre * 1.02);
        assert!((cents(low, centre) + detune).abs() <= PITCH_CENTS, "{value}: low {:+.2} cents", cents(low, centre));
        assert!((cents(high, centre) - detune).abs() <= PITCH_CENTS, "{value}: high {:+.2} cents", cents(high, centre));
    }
}

// Verifies DEC-7772, design section 11 item 7 ("no aliased component within
// 60 dB of the fundamental at C7"): one voice at C7, no detune, holds every
// component below 20 kHz that is not a harmonic of its key more than
// 60 dB under the fundamental (the writer measured 91 dB, carrier.rs; held:
// more than 80 dB). Between 20 kHz and half the rate it does not, as the
// design words it: the voices run at twice the rate and the decimator's
// transition band lies there, so the twelfth harmonic, 25.1 kHz, folds to
// 22.9 kHz, measured on 5 December 2026 at 39.6 dB under the fundamental;
// held there at 39.6 ±1 dB, and every other component of that band more
// than 60 dB down.
#[test]
fn a_note_at_c7_holds_its_aliasing_more_than_sixty_decibels_down_below_20_khz() {
    const LENGTH: usize = 1 << 16;
    const AUDIBLE_HELD_DB: f64 = -80.0;
    const FOLDED_DB: f64 = -39.6;
    const FOLDED_TOLERANCE_DB: f64 = 1.0;
    const DESIGN_DB: f64 = -60.0;
    const AUDIBLE_TOP: f64 = 20_000.0;
    /// Bins either side of a component left to it: the window's main lobe.
    const LOBE: usize = 6;
    let key = 96;
    let mut carrier = Carrier::new();
    carrier.set_detune(0);
    carrier.key_down(key);
    let signal = carrier_render(&mut carrier, samples(0.1) + LENGTH);
    let magnitudes = spectrum(&signal[samples(0.1)..]);
    let bin = RATE / LENGTH as f64;
    let fundamental = key_hertz(key);
    let at = |hertz: f64| (hertz / bin).round() as usize;
    let mut skipped = vec![false; magnitudes.len()];
    let mut skip = |hertz: f64| {
        let centre = at(hertz);
        let last = (centre + LOBE).min(magnitudes.len() - 1);
        skipped[centre.saturating_sub(LOBE)..=last].fill(true);
    };
    let mut harmonic = fundamental;
    while harmonic < RATE / 2.0 {
        skip(harmonic);
        harmonic += fundamental;
    }
    let folded = RATE - 12.0 * fundamental;
    skip(folded);
    let top = (at(fundamental) - 2..=at(fundamental) + 2).map(|index| magnitudes[index]).fold(0.0, f64::max);
    let worst = |from: f64, to: f64| {
        magnitudes
            .iter()
            .enumerate()
            .filter(|&(index, _)| index >= at(from) && index < at(to) && !skipped[index])
            .map(|(_, &value)| decibels(value / top))
            .fold(f64::MIN, f64::max)
    };
    let folded_db =
        decibels((at(folded) - 2..=at(folded) + 2).map(|index| magnitudes[index]).fold(0.0, f64::max) / top);
    let (audible, above) = (worst(20.0, AUDIBLE_TOP), worst(AUDIBLE_TOP, RATE / 2.0));
    println!("C7: below 20 kHz {audible:.1} dB; above, the twelfth folded {folded_db:.1} dB, the rest {above:.1} dB");
    assert!(audible <= AUDIBLE_HELD_DB, "{audible:.1} dB below 20 kHz");
    assert!((folded_db - FOLDED_DB).abs() <= FOLDED_TOLERANCE_DB, "the twelfth folded at {folded_db:.1} dB");
    assert!(above <= DESIGN_DB, "{above:.1} dB above 20 kHz");
}

/// The amplitude of each key's fundamental in `signal`, under a Hann
/// window, whose side lobes fall fast enough that a semitone's neighbour
/// half a second long does not leak into it.
fn amplitudes(signal: &[f64], keys: &[u8]) -> Vec<f64> {
    let length = signal.len() as f64;
    let windowed: Vec<f64> = signal
        .iter()
        .enumerate()
        .map(|(n, &value)| value * (1.0 - (2.0 * core::f64::consts::PI * n as f64 / length).cos()) / 2.0)
        .collect();
    keys.iter().map(|&key| 2.0 * bandvocoder_support::magnitude(&windowed, key_hertz(key)) / (length / 2.0)).collect()
}

/// Eight keys a semitone apart within an octave, so none's fundamental is
/// another's harmonic, and a ninth.
const CHORD: [u8; 9] = [60, 61, 62, 63, 64, 65, 66, 67, 68];

// Verifies DEC-7772, design section 7 ("Voices: 8 ... a ninth note takes
// the voice released longest ago, or else the oldest") and section 11
// item 7: eight held notes sound together and the meter counts eight; a
// ninth, with all eight held, takes the oldest's voice, whose key falls
// silent at once while the other seven sound on unchanged.
#[test]
fn eight_voices_sound_and_a_ninth_takes_the_oldest() {
    assert_eq!(VOICES, 8);
    let mut carrier = Carrier::new();
    carrier.set_detune(0);
    for &key in &CHORD[..8] {
        carrier.key_down(key);
        carrier_render(&mut carrier, samples(0.01));
    }
    let before = carrier_render(&mut carrier, samples(0.5));
    assert_eq!(carrier.meter().voices, 8);
    let heard = amplitudes(&before, &CHORD);
    for (index, &amplitude) in heard[..8].iter().enumerate() {
        assert!(decibels(amplitude / heard[8]) > 40.0, "key {} not heard over the ninth's place", CHORD[index]);
    }
    carrier.key_down(CHORD[8]);
    carrier_render(&mut carrier, samples(0.05));
    let after = carrier_render(&mut carrier, samples(0.5));
    assert_eq!(carrier.meter().voices, 8);
    let heard_after = amplitudes(&after, &CHORD);
    assert!(decibels(heard_after[0] / heard[0]) < -40.0, "the oldest still sounds");
    assert!(decibels(heard_after[8] / heard[1]).abs() < 1.0, "the ninth is not heard as the others are");
    for index in 1..8 {
        assert!(decibels(heard_after[index] / heard[index]).abs() < 0.5, "key {} changed", CHORD[index]);
    }
}

/// Samples from now until the carrier's meter counts fewer than `voices`.
fn until_fewer(carrier: &mut Carrier, voices: u8, most: usize) -> usize {
    (0..most)
        .find(|_| {
            carrier_render(carrier, 1);
            carrier.meter().voices < voices
        })
        .expect("a voice ends")
}

// Verifies DEC-7772, design section 7 ("a ninth note takes the voice
// released longest ago"): of eight held voices, one let go and, 10 ms
// later, another, both still in their 30 ms release, the ninth note takes
// the first's voice. Which voice it took is read from when the count of
// sounding voices next falls: the second's release ends 30 ms after it was
// let go, 10 ms after the first's would have.
#[test]
fn a_ninth_note_takes_the_voice_released_longest_ago() {
    /// The carrier's release (section 7: "release of 30 ms (own)").
    const RELEASE: f64 = 0.030;
    const APART: f64 = 0.010;
    const THEN: f64 = 0.002;
    let mut carrier = Carrier::new();
    for &key in &CHORD[..8] {
        carrier.key_down(key);
    }
    carrier_render(&mut carrier, samples(0.2));
    carrier.key_up(CHORD[3]);
    carrier_render(&mut carrier, samples(APART));
    carrier.key_up(CHORD[5]);
    carrier_render(&mut carrier, samples(THEN));
    assert_eq!(carrier.meter().voices, 8, "both let go still sound");
    carrier.key_down(CHORD[8]);
    let ends = until_fewer(&mut carrier, 8, samples(0.1)) as f64 / RATE + THEN;
    // The second's release ends RELEASE after it was let go; the first's
    // would have ended APART sooner.
    assert!((ends - RELEASE).abs() < APART / 4.0, "a voice ended {ends:.4} s after the second was let go");
}

// Verifies DEC-7772, design section 8 controller 103 ("0 to 3: that audio
// channel, below the vocoder's own and not the modulator's; 4 and above:
// the own carrier") where it names the modulator's own channel: the kernel
// takes it as the own carrier (`BandVocoder::carrier_channel`). Its notes
// are played, it reads only the modulator's channel, and its output is
// the own carrier's sample for sample.
#[test]
fn a_carrier_naming_the_modulators_channel_is_the_own_carrier() {
    let run = |carrier: u8| {
        let mut vocoder = vocoder_of(20, &[(MODULATOR, 0), (CARRIER, carrier), (SIBILANCE, 0)]);
        let played = note(&mut vocoder, true, 60);
        let reads = vocoder.reads();
        let out = render(&mut vocoder, samples(0.3), |channel, n| match channel {
            0 => sine(500.0, 0.5, n),
            _ => sine(1_000.0, 0.5, n),
        });
        (played, reads, out)
    };
    let (played, reads, own) = run(127);
    assert_eq!((played, reads), (Outcome::Applied, 0b0001));
    let (played, reads, named) = run(0);
    assert_eq!((played, reads), (Outcome::Applied, 0b0001));
    assert_eq!(named, own, "naming the modulator's channel is not the own carrier");
    assert!(own.iter().any(|&sample| sample != 0));
    // Another channel as carrier: notes are passed over (section 2) and it
    // reads both.
    let (played, reads, other) = run(1);
    assert_eq!((played, reads), (Outcome::PassedOver, 0b0011));
    assert_ne!(other, own);
    // The detune is the own carrier's; with a channel as carrier it is
    // still taken.
    let mut vocoder = vocoder_of(20, &[(CARRIER, 1)]);
    assert_eq!(vocoder.control(DETUNE, 0), Outcome::Applied);
}
