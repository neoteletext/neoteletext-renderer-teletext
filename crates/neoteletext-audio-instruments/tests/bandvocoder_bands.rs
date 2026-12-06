//! The channel vocoder's filter banks against its design (DEC-7772;
//! `~/devel/synthesizer-reference/vocoder/design.md` section 4 and section
//! 11 items 1 and 2): every band of every count (8, 12, 16, 20, 24 and
//! 32), through the analysis bank, which the modulator passes, and the
//! synthesis bank, which the carrier passes. Each band's response is the
//! transform of its impulse response, run through the kernel's own band
//! (`BandVocoder::band_sample`), which gives it exactly at any frequency.
//!
//! Every test here verifies REQ-7815, the effects of the audio profile, as
//! well as the record or figure its own comment names.

#![cfg(feature = "bandvocoder")]
#![allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_precision_loss,
    clippy::float_cmp,
    reason = "measures in f64 over indices the test makes"
)]

mod bandvocoder_support;

use bandvocoder_support::{
    COUNTS, band_gain, centre, crossing, decibels, impulse_response, magnitude, ratio, ring_samples,
};

/// The design's attenuations of section 4's table, decibels, for each
/// count: at the neighbour's centre, one octave away and two octaves away.
const ATTENUATIONS: [(usize, [f64; 3]); 6] = [
    (8, [-13.1, -15.0, -30.8]),
    (12, [-12.6, -22.9, -38.8]),
    (16, [-12.5, -28.4, -44.3]),
    (20, [-12.4, -32.5, -48.4]),
    (24, [-12.4, -35.8, -51.7]),
    (32, [-12.3, -41.0, -56.9]),
];

/// Section 4's table of sections: for each count, the two sections'
/// frequencies as shares of the band's centre, and their Q.
const SECTIONS: [(usize, [f64; 2], f64); 6] = [
    (8, [0.795_67, 1.256_80], 2.281),
    (12, [0.867_01, 1.153_39], 3.563),
    (16, [0.901_21, 1.109_62], 4.850),
    (20, [0.921_36, 1.085_35], 6.139),
    (24, [0.934_67, 1.069_90], 7.429),
    (32, [0.951_17, 1.051_33], 10.009),
];

/// The gain at `hertz` of band `band` of `count` bands as section 4 builds
/// it: the analogue prototype's two band-pass sections, each realised as
/// `StateVariable` realises one, prewarped to its own frequency (the
/// bilinear transform maps `hertz` to `tan(π f ÷ rate) ÷ tan(π f_k ÷ rate)`
/// of section k's frequency `f_k`), the pair's gain at the centre one.
/// Section 4 says the warp narrows the bands near 8 kHz: it deepens what
/// lies either side of the top bands, and above a band near half the rate.
fn realised(count: usize, band: usize, hertz: f64) -> f64 {
    let &(_, shares, q) = SECTIONS.iter().find(|&&(bands, ..)| bands == count).expect("a count");
    let middle = centre(count, band);
    let warp = |frequency: f64| (core::f64::consts::PI * frequency / bandvocoder_support::RATE).tan();
    let pair = |frequency: f64| {
        shares
            .iter()
            .map(|share| {
                let x = warp(frequency) / warp(middle * share);
                (x / q) / ((1.0 - x * x).powi(2) + (x / q).powi(2)).sqrt()
            })
            .product::<f64>()
    };
    pair(hertz) / pair(middle)
}

/// How far the realised band may stand from section 4's analogue table and
/// still be read as the table's figure: where the warp moves a figure
/// further, the realised figure is the design's.
const WARP_NEGLIGIBLE_DB: f64 = 0.5;

/// Section 11 item 1's tolerances: the centre within 1 %, the edges at
/// −3 dB ±0.5 dB, the table's attenuations ±1 dB, ±2 dB for the top two
/// bands.
const CENTRE_SHARE: f64 = 0.01;
const EDGE_DB: f64 = -3.0;
const EDGE_TOLERANCE_DB: f64 = 0.5;
const TABLE_TOLERANCE_DB: f64 = 1.0;
const TOP_TABLE_TOLERANCE_DB: f64 = 2.0;
/// The highest frequency a response is read at: below half the rate.
const NYQUIST: f64 = 24_000.0;

/// A figure outside its tolerance.
struct Miss {
    what: String,
}

/// Every figure of item 1 for band `band` of `count` bands, `gain` being
/// its gain at a frequency; each figure outside its tolerance is
/// returned. The centre is where the band's gain is greatest at the
/// geometric middle of its two -3 dB points, as a Butterworth band-pass's
/// is: its top is maximally flat, so where exactly its greatest gain
/// falls says nothing.
fn band_misses(count: usize, band: usize, gain: &dyn Fn(f64) -> f64, bank_name: &str) -> Vec<Miss> {
    let mut misses = Vec::new();
    let mut miss = |what: String| misses.push(Miss { what: format!("{bank_name} {count} bands, band {band}: {what}") });
    let middle = centre(count, band);
    let half_step = ratio(count).sqrt();
    let at_centre = gain(middle);
    if decibels(at_centre).abs() > EDGE_TOLERANCE_DB {
        miss(format!("gain at the centre {:.2} dB", decibels(at_centre)));
    }
    let half_power = at_centre * 10.0_f64.powf(EDGE_DB / 20.0);
    let lower = crossing(middle, middle / half_step / half_step, half_power, gain);
    let upper = crossing(middle, (middle * half_step * half_step).min(NYQUIST), half_power, gain);
    let found = (lower * upper).sqrt();
    if (found / middle - 1.0).abs() > CENTRE_SHARE {
        miss(format!("centre at {found:.2} Hz (-3 dB at {lower:.1} and {upper:.1} Hz) against {middle:.2} Hz"));
    }
    for edge in [middle / half_step, middle * half_step] {
        let db = decibels(gain(edge) / at_centre);
        if (db - EDGE_DB).abs() > EDGE_TOLERANCE_DB {
            miss(format!("edge at {edge:.1} Hz {db:.2} dB"));
        }
    }
    let expected = ATTENUATIONS.iter().find(|&&(bands, _)| bands == count).expect("a count").1;
    let tolerance = if band + 2 >= count { TOP_TABLE_TOLERANCE_DB } else { TABLE_TOLERANCE_DB };
    for (place, factor) in [ratio(count), 2.0, 4.0].into_iter().enumerate() {
        for frequency in [middle / factor, middle * factor] {
            if frequency >= NYQUIST {
                continue;
            }
            let db = decibels(gain(frequency) / at_centre);
            let design = decibels(realised(count, band, frequency));
            if (db - design).abs() > tolerance {
                miss(format!("{frequency:.1} Hz {db:.2} dB against {design:.2} dB realised"));
            }
            let warped = (design - expected[place]).abs() > WARP_NEGLIGIBLE_DB;
            if warped && design > expected[place] {
                miss(format!(
                    "{frequency:.1} Hz realised {design:.2} dB, shallower than the table's {:.1} dB",
                    expected[place]
                ));
            }
            if !warped && (db - expected[place]).abs() > tolerance {
                miss(format!("{frequency:.1} Hz {db:.2} dB against the table's {:.1} dB", expected[place]));
            }
            if warped {
                println!(
                    "{bank_name} {count} bands, band {band}: {frequency:.0} Hz {db:.2} dB, realised {design:.2}, table {:.1}",
                    expected[place]
                );
            }
        }
    }
    misses
}

// Verifies DEC-7772, design section 11 item 1 and section 4's table:
// every band of every count, in both banks, has its centre within 1 % and
// its gain there one (±0.5 dB, the level law of item 4 asks it), its
// edges at -3 dB ±0.5 dB, and the table's attenuations at the neighbour's
// centre, one octave and two octaves away within ±1 dB (±2 dB for the top
// two bands); and the two banks are one filter, sample for sample.
#[test]
fn every_band_of_every_count_meets_the_design_in_both_banks() {
    let mut misses = Vec::new();
    for (count, _) in COUNTS {
        let length = ring_samples(count);
        for band in 0..count {
            let analysis = impulse_response(count, false, band, length);
            let synthesis = impulse_response(count, true, band, length);
            assert_eq!(analysis, synthesis, "{count} bands, band {band}: the two banks differ");
            for (synthesis, bank) in [(false, "analysis"), (true, "synthesis")] {
                let gain = move |hertz: f64| band_gain(count, synthesis, band, hertz);
                misses.extend(band_misses(count, band, &gain, bank));
            }
        }
    }
    let listed: Vec<&str> = misses.iter().map(|miss| miss.what.as_str()).collect();
    assert!(listed.is_empty(), "{} figures miss:\n{}", listed.len(), listed.join("\n"));
}

/// Section 11 item 2: the flat sum lies within +1.2 to +2.9 dB, ±0.5 dB.
const FLAT_LOWEST_DB: f64 = 1.2 - 0.5;
const FLAT_HIGHEST_DB: f64 = 2.9 + 0.5;
/// Points of the sweep from the first centre to the last.
const SWEEP_POINTS: usize = 241;

// Verifies DEC-7772, design section 11 item 2 and section 4 ("Flat sum"):
// with every level one, the synthesis bank's bands summed with every second
// one inverted (stage 10) lie between +1.2 and +2.9 dB (±0.5 dB) from
// 100 Hz to 8 kHz, for every count. The kernel's output with every gain
// one is that sum, the bank being linear.
#[test]
fn the_alternating_sum_of_every_count_is_flat() {
    let mut report = Vec::new();
    for (count, _) in COUNTS {
        let length = ring_samples(count);
        let mut sum = vec![0.0; length];
        for band in 0..count {
            let response = impulse_response(count, true, band, length);
            let sign = if band % 2 == 0 { 1.0 } else { -1.0 };
            for (total, value) in sum.iter_mut().zip(&response) {
                *total += sign * value;
            }
        }
        let (mut lowest, mut highest) = (f64::MAX, f64::MIN);
        for point in 0..SWEEP_POINTS {
            let frequency = 100.0 * 80.0_f64.powf(point as f64 / (SWEEP_POINTS - 1) as f64);
            let db = decibels(magnitude(&sum, frequency));
            lowest = lowest.min(db);
            highest = highest.max(db);
        }
        println!("{count} bands: alternating sum {lowest:+.2} to {highest:+.2} dB");
        report.push((count, lowest, highest));
    }
    for (count, lowest, highest) in report {
        assert!(
            lowest >= FLAT_LOWEST_DB && highest <= FLAT_HIGHEST_DB,
            "{count} bands: the sum lies within {lowest:+.2} to {highest:+.2} dB"
        );
    }
}
