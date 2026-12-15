//! The graphic equaliser's figures (`neoteletext-common/docs/audio/graphicequaliser.md`
//! GEQ-4 and GEQ-5; DEC-8301 item 2): its tables are what their generator
//! writes, each band at each gain is what it is set to at its centre,
//! measured on the fixed-point kernel, a raised band lifts its neighbours as
//! the design does, and a flat equaliser passes its input exactly.

// Without the feature there is no equaliser to measure.
#![cfg(feature = "graphicequaliser")]
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "a test, in f64"
)]

#[path = "../examples/graphicequaliser_tables.rs"]
mod generator;
mod graphicequaliser_support;

use std::fmt::Write as _;

use graphicequaliser_support::{FULL, Noise, amplitude, centre, decibels, designed, equaliser, render, settling, sine};
use neoteletext_audio_devices::effects::graphicequaliser::tables::{BANDS as TABLE, RING_SAMPLES};
use neoteletext_audio_devices::effects::graphicequaliser::{BANDS, GAINS, MOST_DECIBELS};

/// How far a band's measured gain at its centre may be from its setting,
/// and a neighbour's from the design's (GEQ-5: "within 0.5 dB").
const TOLERANCE_DB: f64 = 0.5;
/// The test tone's amplitude: an eighth of full scale, −18 dBFS, so that
/// +12 dB stays within full scale.
const TONE: f64 = FULL / 8.0;
/// The samples a gain is measured over once settled: a second.
const MEASURED: usize = 48_000;

/// Whether two numbers agree to one unit, which another machine's
/// arithmetic may round the other way.
fn close(made: i64, kept: i32) -> bool {
    (made - i64::from(kept)).abs() <= 1
}

// Verifies GEQ-4: the committed table is what
// `examples/graphicequaliser_tables.rs` computes, every coefficient to a
// unit, and has the shape the kernel reads.
#[test]
fn the_tables_are_what_the_generator_writes() {
    assert_eq!((generator::BANDS, generator::GAINS), (BANDS, GAINS));
    assert_eq!(generator::MOST_DECIBELS, i32::from(MOST_DECIBELS));
    for (index, band) in TABLE.iter().enumerate() {
        let (gain, sections) = generator::band(index);
        assert!(close(gain, band.gain), "band {index}: g {gain} against {}", band.gain);
        for (decibels, (made, kept)) in (-generator::MOST_DECIBELS..).zip(sections.iter().zip(&band.sections)) {
            assert!(
                close(made.feedback, kept.feedback) && close(made.solution, kept.solution) && close(made.mix, kept.mix),
                "band {index} at {decibels} dB: {made:?} against {kept:?}"
            );
        }
        // 0 dB mixes nothing in: the section there is unity.
        assert_eq!(band.sections[usize::from(MOST_DECIBELS)].mix, 0, "band {index}");
    }
    assert!((i64::from(generator::ring_samples()) - i64::from(RING_SAMPLES)).abs() <= 1);
    // The exact centres of GEQ-3's table.
    let named = [31.62, 63.10, 125.9, 251.2, 501.2, 1_000.0, 1_995.0, 3_981.0, 7_943.0, 15_849.0];
    for (index, hertz) in named.into_iter().enumerate() {
        assert!((generator::centre(index) / hertz - 1.0).abs() < 1.0e-3, "band {index}");
        assert!((generator::centre(index) / centre(index) - 1.0).abs() < 1.0e-12);
    }
}

/// The gain in decibels of `bands` set as given, measured at `hertz` on
/// the kernel: a tone fed until the slowest band set has settled, then
/// fitted over a second.
fn measured(bands: &[(usize, i32)], hertz: f64) -> f64 {
    let mut equaliser = equaliser(bands);
    let settle = bands.iter().map(|&(band, _)| settling(band)).max().unwrap_or(0);
    let length = settle + MEASURED;
    let out = render(&mut equaliser, length, |n| sine(hertz, TONE, n));
    let input: Vec<i32> = (settle..length).map(|n| sine(hertz, TONE, n)).collect();
    decibels(amplitude(&out[settle..], hertz) / amplitude(&input, hertz))
}

// Verifies GEQ-4 and GEQ-5: a sine at each band's exact centre, through the
// fixed-point kernel with that band alone set, comes out at the band's
// setting within 0.5 dB, for every whole decibel from −12 to +12.
#[test]
fn each_band_at_each_gain_is_within_half_a_decibel_of_it_at_its_centre() {
    let most = i32::from(MOST_DECIBELS);
    let mut worst = 0.0f64;
    println!("band       centre  -12     -6      0      +6     +12   (dB measured at the centre)");
    for band in 0..BANDS {
        let mut row = Vec::new();
        for setting in -most..=most {
            let gain = measured(&[(band, setting)], centre(band));
            let error = (gain - f64::from(setting)).abs();
            worst = worst.max(error);
            assert!(error < TOLERANCE_DB, "band {band} at {setting} dB measured {gain:.3} dB");
            if setting % 6 == 0 {
                row.push(format!("{gain:+8.4}"));
            }
        }
        println!("{band:>4} {:>11.2} {}", centre(band), row.join(" "));
    }
    println!("the worst error at a centre: {worst:.5} dB");
}

// Verifies GEQ-5: one band at +12 dB lifts each neighbouring centre as the
// design does (+2.5 dB, less near the top), within 0.5 dB, and its own
// centre by 12 dB.
#[test]
fn one_band_raised_lifts_its_neighbours_as_designed() {
    let most = i32::from(MOST_DECIBELS);
    println!("band  own centre  below (design)   above (design)");
    for band in 0..BANDS {
        let own = measured(&[(band, most)], centre(band));
        assert!((own - f64::from(most)).abs() < TOLERANCE_DB, "band {band}: {own:.3} dB");
        let mut line = format!("{band:>4} {own:+10.3}");
        for neighbour in [band.checked_sub(1), Some(band + 1).filter(|&next| next < BANDS)] {
            let Some(neighbour) = neighbour else {
                line.push_str("        -               ");
                continue;
            };
            let lift = measured(&[(band, most)], centre(neighbour));
            let design = designed(band, most, centre(neighbour));
            assert!(
                (lift - design).abs() < TOLERANCE_DB,
                "band {band} at band {neighbour}: {lift:.3} against {design:.3} dB"
            );
            write!(line, " {lift:+8.3} ({design:+6.3})").expect("a String takes every write");
        }
        println!("{line}");
    }
}

// Verifies GEQ-5: every band at 0 dB, the output is the input, sample for
// sample, for noise across the whole range.
#[test]
fn a_flat_equaliser_passes_its_input_exactly() {
    let mut equaliser = equaliser(&[]);
    let mut noise = Noise(0x2545_F491);
    let input: Vec<i32> = (0..MEASURED).map(|_| noise.next(FULL as i32)).collect();
    let out = render(&mut equaliser, input.len(), |n| input[n]);
    assert_eq!(out, input);
}
