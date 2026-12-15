#![allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    reason = "a test, synthesising its tones in f64 and indexing what it built to a known size"
)]

// Tests of REQ-8320, the octave band meter (DEC-8301 item 3.2, TODO-8294).
use super::SPECTRUM_BANDS;
use crate::mixer::{Mixer, Start, VOICES};
use crate::{PEAK_FULL_SCALE, meter_level};
use core::f64::consts::PI;
use std::vec::Vec;
use std::{print, println};

/// The browser's output rate (`PULLED_RATE_HZ`).
const RATE: u32 = 48_000;
/// The base-ten octave ratio, 10^(3 ÷ 10) (IEC 61260-1).
const OCTAVE: f64 = 1.995_262_314_968_879_5;
/// A full-scale sine's peak.
const FULL: f64 = 32_767.0;
/// The sound every test plays.
const KEY: (u8, u16) = (1, 1);

/// Band `index`'s exact midband frequency, 1,000 × 10^(3x ÷ 10) hertz with
/// x from −5.
fn centre(index: usize) -> f64 {
    1_000.0 * OCTAVE.powi(index as i32 - 5)
}

/// A mixer at `rate` playing a sine of `hertz` at `peak` on voice 0, at
/// full gain, its bands metered and the start's fade passed.
fn playing(rate: u32, hertz: f64, peak: f64, seconds: f64) -> Mixer {
    let mut mixer = Mixer::new(rate);
    let samples = (f64::from(rate) * seconds) as usize;
    let sine: Vec<i16> = (0..samples)
        .map(|index| (peak * (2.0 * PI * hertz * index as f64 / f64::from(rate)).sin()).round() as i16)
        .collect();
    mixer.define(KEY, rate, samples);
    mixer.samples(KEY, 0, &sine);
    mixer.set_bands_metered(0, true);
    mixer.start(0, Start { key: KEY, gain: 100, fade_ms: 5, looped: false, duck_percent: 100, after_current: false });
    mixer
}

/// Renders `seconds` of `mixer`.
fn render(mixer: &mut Mixer, seconds: f64) {
    let mut out = std::vec![0; (f64::from(mixer.rate()) * seconds) as usize];
    mixer.render(&mut out);
}

/// Decibels of `peak` against full scale.
fn decibels(peak: u16) -> f64 {
    20.0 * (f64::from(peak.max(1)) / f64::from(PEAK_FULL_SCALE)).log10()
}

/// Each band's peak over a quarter of a second of a full-scale sine at
/// `hertz`, after a quarter of a second for the filters to settle: the
/// lowest band's sections ring down with a time constant Q ÷ (π f), about
/// 27 milliseconds.
fn bands_of(rate: u32, hertz: f64) -> [u16; SPECTRUM_BANDS] {
    let mut mixer = playing(rate, hertz, FULL, 0.6);
    render(&mut mixer, 0.25);
    mixer.take_bands(0);
    render(&mut mixer, 0.25);
    mixer.take_bands(0)
}

// Verifies REQ-8320, DEC-8301 item 3.2: a full-scale sine at each band's
// centre reads within 1 dB of full scale in its own band and at most a
// quarter of that, −12 dB, in each neighbour (the design gives −13.3 dB).
#[test]
fn a_sine_at_each_centre_lights_its_band_and_a_quarter_at_most_of_its_neighbours() {
    for rate in [44_100, RATE, 96_000] {
        let mut mixer = Mixer::new(rate);
        assert_eq!(mixer.bands_metered_at_rate(), SPECTRUM_BANDS, "all ten at {rate} Hz");
        assert_eq!(mixer.take_bands(0), [0; SPECTRUM_BANDS]);
        println!("{rate} Hz: each centre's own band, and its neighbours below and above, in dB of full scale");
        for band in 0..SPECTRUM_BANDS {
            let peaks = bands_of(rate, centre(band));
            let own = peaks[band];
            print!("  {:8.1} Hz: {:+.2}", centre(band), decibels(own));
            assert!(decibels(own) >= -1.0, "{rate} Hz, band {band}: its own band at {:+.2} dB", decibels(own));
            for neighbour in [band.wrapping_sub(1), band + 1] {
                let Some(&peak) = peaks.get(neighbour) else { continue };
                print!(", band {neighbour} {:+.1} ({:+.1} under)", decibels(peak), decibels(peak) - decibels(own));
                assert!(
                    u32::from(peak) * 4 <= u32::from(own),
                    "{rate} Hz, band {band}: band {neighbour} at {peak} against its own {own}"
                );
            }
            println!();
        }
    }
}

// Verifies REQ-8320, RULE-32: nothing is metered for a voice nothing
// watches, and its bands read zero.
#[test]
fn bands_are_zero_when_not_metered() {
    let mut mixer = playing(RATE, 1_000.0, FULL, 0.5);
    mixer.set_bands_metered(0, false);
    assert!(!mixer.is_bands_metered(0));
    render(&mut mixer, 0.25);
    assert_eq!(mixer.take_bands(0), [0; SPECTRUM_BANDS]);
    for voice in 1..VOICES {
        assert!(!mixer.is_bands_metered(voice));
        assert_eq!(mixer.take_bands(voice), [0; SPECTRUM_BANDS]);
    }
    // A voice past the last is ignored, and reads zero.
    mixer.set_bands_metered(VOICES, true);
    assert!(!mixer.is_bands_metered(VOICES));
    assert_eq!(mixer.take_bands(VOICES), [0; SPECTRUM_BANDS]);
}

// Verifies REQ-8320: turning the metering off and on clears what is held,
// and a taken peak starts again from zero.
#[test]
fn metering_off_and_on_clears_and_a_take_starts_again() {
    let mut mixer = playing(RATE, 1_000.0, FULL, 0.5);
    render(&mut mixer, 0.25);
    mixer.set_bands_metered(0, false);
    mixer.set_bands_metered(0, true);
    assert!(mixer.is_bands_metered(0));
    assert_eq!(mixer.take_bands(0), [0; SPECTRUM_BANDS], "cleared");
    render(&mut mixer, 0.1);
    assert!(mixer.take_bands(0)[5] > 0, "metering again");
    assert_eq!(mixer.take_bands(0), [0; SPECTRUM_BANDS], "taken: it starts again");
}

// Verifies REQ-8320, RULE-32: the bands are metered after the voice's gain
// and before the master volume and the mute, so a muted mixer still
// meters, at the voice's own gain.
#[test]
fn the_bands_are_tapped_after_the_gain_and_before_the_master_and_the_mute() {
    let mut mixer = playing(RATE, 1_000.0, FULL, 1.0);
    mixer.set_master(0, true);
    mixer.gain(0, 50, 5);
    render(&mut mixer, 0.25);
    mixer.take_bands(0);
    let mut out = std::vec![0; (RATE / 4) as usize];
    mixer.render(&mut out);
    assert!(out.iter().all(|&sample| sample == 0), "muted");
    let band = mixer.take_bands(0)[5];
    let half = decibels(band) - decibels(PEAK_FULL_SCALE / 2);
    assert!(half.abs() <= 1.0, "half of full scale at half gain, the master and the mute apart: {band}");
}

// Verifies REQ-8320: after the sound ends the bands come back to a level of
// zero, nothing left ringing in the fixed-point filters.
#[test]
fn the_bands_return_to_zero_in_silence() {
    for hertz in [centre(0), 1_000.0, centre(9)] {
        let mut mixer = playing(RATE, hertz, FULL, 0.25);
        render(&mut mixer, 1.0);
        mixer.take_bands(0);
        render(&mut mixer, 0.25);
        let levels = mixer.take_bands(0).map(meter_level);
        assert_eq!(levels, [0; SPECTRUM_BANDS], "after a sine at {hertz:.1} Hz");
    }
}

// Verifies REQ-8320: bands whose centre is above 0.4 of the rate are not
// metered, and a rate without tables meters none.
#[test]
fn the_bands_metered_follow_the_rate() {
    for (rate, present) in [(8_000, 7), (16_000, 8), (32_000, 9), (44_100, 10), (192_000, 10), (12_345, 0)] {
        assert_eq!(Mixer::new(rate).bands_metered_at_rate(), present, "at {rate} Hz");
    }
    let mut mixer = playing(12_345, 1_000.0, FULL, 0.5);
    render(&mut mixer, 0.25);
    assert_eq!(mixer.take_bands(0), [0; SPECTRUM_BANDS], "no tables at 12,345 Hz");
    let peaks = bands_of(8_000, centre(6));
    assert!(decibels(peaks[6]) >= -1.0 && peaks[7..] == [0; 3], "the top three are not metered at 8 kHz: {peaks:?}");
}

/// The render's cost with 0, 1 and 4 voices' bands metered: four voices
/// play sines at 48 kHz for ten seconds, rendered 128 samples at a time.
#[test]
#[ignore = "a measurement, run by hand: cargo test -p neoteletext-audio-mix --release -- --ignored --nocapture band_meter_cost_measured"]
fn band_meter_cost_measured() {
    const BLOCK: usize = 128;
    const SECONDS: usize = 10;
    const ROUNDS: usize = 5;
    for metered in [0, 1, 4] {
        let mut best = u128::MAX;
        for _ in 0..ROUNDS {
            let mut mixer = Mixer::new(RATE);
            for voice in 0..VOICES {
                let key = (1, voice as u16);
                let samples = RATE as usize * SECONDS;
                let hertz = 110.0 * (voice + 1) as f64;
                let sine: Vec<i16> = (0..samples)
                    .map(|index| (8_000.0 * (2.0 * PI * hertz * index as f64 / f64::from(RATE)).sin()) as i16)
                    .collect();
                mixer.define(key, RATE, samples);
                mixer.samples(key, 0, &sine);
                mixer.start(
                    voice,
                    Start { key, gain: 100, fade_ms: 5, looped: false, duck_percent: 100, after_current: false },
                );
                mixer.set_bands_metered(voice, voice < metered);
            }
            let mut block = [0_i16; BLOCK];
            let start = std::time::Instant::now();
            for _ in 0..RATE as usize * SECONDS / BLOCK {
                mixer.render(&mut block);
            }
            best = best.min(start.elapsed().as_nanos());
        }
        let per_sample = best as f64 / (RATE as usize * SECONDS) as f64;
        println!(
            "{metered} voices metered: {per_sample:.1} ns an output sample, {:.2} us a block of {BLOCK} ({:.2} % of its {:.0} us)",
            per_sample * BLOCK as f64 / 1_000.0,
            per_sample * BLOCK as f64 / (1.0e9 * BLOCK as f64 / f64::from(RATE)) * 100.0,
            1.0e6 * BLOCK as f64 / f64::from(RATE)
        );
    }
}
