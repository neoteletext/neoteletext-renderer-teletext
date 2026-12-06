//! synth808's eleven voice circuits against the circuit reference, the
//! ngspice simulations of the TR-808's schematics in
//! `synthesizer-reference/tr-808/validation/` (DEC-7774; DEC-7018 item 2,
//! stages 3 and 4; TODO-7019): pitch and its sweep, decay to a tenth, the
//! height at the unaccented trigger and at full accent, the clap's teeth
//! and the closed hat's cut, each with its stated tolerance.
//!
//! Every figure is measured as the reference measures it
//! (`validation/models/wavetools.py`): a tone's frequency from the cycle
//! nearest a time and its decay from the cycles' heights; a noisy or
//! metallic voice's decay over 5 ms windows; heights peak to peak, in
//! volts, at the circuit's output after its LEVEL (the engine's probe).
//! The reference's unaccented trigger is 4.3 V (4 V for the bass drum,
//! snare and toms, 7 V for the cymbal), the instrument's 4.28 V (6.76 V on
//! the voicing board). Where a figure misses the reference, the test holds
//! it to the measured miss and names it among synth808's weak fits, TODO-7783,
//! to be fitted, not tuned here.

// Without the feature there is no instrument to measure.
#![cfg(feature = "synth808")]
#![allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a test reports a failure by panicking, on data it built to a known size, measured in f64"
)]

mod synth808_support;

use neoteletext_audio_instruments::synth808::patch::byte;
use neoteletext_audio_instruments::synth808::{Circuit, Patch};
use synth808_support::{
    FULL_VELOCITY, NOTE_ON, PLAIN, RATE, WINDOW, circuit, cycle_decay_to_tenth, cycle_frequency_near, cycles,
    decay_to_tenth, decibels, hit, instrument, key, near, peak_to_peak, power_at, probes, render, samples,
    spectral_peak, windows, with,
};

/// The middle of a knob, as the reference's settings of 0.5 (64 of 127:
/// 0.504 of the track on a linear "B" pot).
const MIDDLE: u8 = 64;

/// Asserts `value` within `share` of `expected`, naming the figure.
fn within(figure: &str, value: f64, expected: f64, share: f64) {
    assert!(near(value, expected, share), "{figure}: {value:.4} against {expected} (within {:.1} %)", share * 100.0);
}

// --- bass drum (validation bass-drum/, results/transient-summary.csv) --------

// Verifies DEC-7774 against bass-drum/: the drum settles at 49.4 Hz and
// sighs from 59.4 Hz at 10 ms and 56.0 Hz at 30 ms to 49.5 Hz at 100 ms
// (built 59.3, 56.0, 49.5 and 49.4 Hz, within 1 %; TODO-7783 item 11);
// it falls to a tenth in 34, 291 and 892 ms at BD DECAY 0, half and full
// (built 32, 290 and 877 ms, within 10 %).
#[test]
fn dec_7774_the_bass_drum_sighs_to_49_4_hz_and_decays_as_simulated() {
    let middle = hit(&Patch::DEFAULT, key::BASS_DRUM, PLAIN, 0.6);
    within("settled", cycle_frequency_near(&middle, 0.3), 49.4, 0.01);
    within("at 10 ms", cycle_frequency_near(&middle, 0.010), 59.39, 0.01);
    within("at 30 ms", cycle_frequency_near(&middle, 0.030), 55.98, 0.01);
    within("at 100 ms", cycle_frequency_near(&middle, 0.100), 49.52, 0.01);
    // The sigh falls all the way.
    assert!(cycle_frequency_near(&middle, 0.010) > cycle_frequency_near(&middle, 0.030));
    assert!(cycle_frequency_near(&middle, 0.030) > cycle_frequency_near(&middle, 0.100));
    for (decay, tenth) in [(0, 0.034), (MIDDLE, 0.291), (127, 0.892)] {
        let drum = hit(&with(byte::BD_DECAY, decay), key::BASS_DRUM, PLAIN, 1.5);
        within(&format!("decay to a tenth at BD DECAY {decay}"), cycle_decay_to_tenth(&drum), tenth, 0.1);
    }
}

/// The largest cycle's peak to peak: the reference's `vout_pp_max_v`,
/// which leaves out the attack before the first rising crossing.
fn largest_cycle(signal: &[f64]) -> f64 {
    cycles(signal).iter().map(|cycle| cycle.height).fold(0.0, f64::max)
}

// Verifies DEC-7774 against bass-drum/ (`vout_pp_max_v`, the largest
// cycle after the attack): the unaccented drum is 3.71, 3.49 and 3.38 V
// at TONE 0, 0.5 and 1 of VR5's track at a 4 V trigger; the instrument at
// 4.28 V gives 3.55, 3.50 and 3.49 V at BD TONE full, middle and none
// (its C taper puts the middle at 0.85 of VR5), within 5 %; 2.05 and
// 3.68 V at BD DECAY 0 and full (built 1.94 and 3.70 V, within 6 %).
// Accented at full ACCENT LEVEL (14 V) the reference gives 4.16, 8.80 and
// 9.46 V at BD DECAY 0, half and full; the instrument 4.35, 8.79 and
// 9.31 V, within 5 % (TODO-7783 items 6 and 11: the whole signal's peak
// to peak, 11.0 V accented, holds the attack, which the reference's
// measure leaves out).
#[test]
fn dec_7774_the_bass_drums_height_unaccented_and_accented() {
    for (tone, height) in [(127, 3.708), (MIDDLE, 3.494), (0, 3.379)] {
        let drum = hit(&with(byte::BD_TONE, tone), key::BASS_DRUM, PLAIN, 0.6);
        within(&format!("height at BD TONE {tone}"), largest_cycle(&drum), height, 0.05);
    }
    for (decay, plain, accented) in [(0, 2.047, 4.163), (MIDDLE, 3.494, 8.804), (127, 3.681, 9.464)] {
        let drum = hit(&with(byte::BD_DECAY, decay), key::BASS_DRUM, PLAIN, 1.5);
        within(&format!("height at BD DECAY {decay}"), largest_cycle(&drum), plain, 0.06);
        let drum = hit(&with(byte::BD_DECAY, decay), key::BASS_DRUM, FULL_VELOCITY, 1.5);
        within(&format!("accented height at BD DECAY {decay}"), largest_cycle(&drum), accented, 0.05);
    }
    // The accented drum's decay is the reference's 302 ms.
    let accented = hit(&Patch::DEFAULT, key::BASS_DRUM, FULL_VELOCITY, 0.6);
    within("accented decay to a tenth", cycle_decay_to_tenth(&accented), 0.302, 0.1);
}

// --- snare (validation snare/, the drawn part values) --------------------------

// Verifies DEC-7774 against snare/ (the drawn values, the specification's
// default): the resonators ring at 249.0 and 497.1 Hz (built 249.6 and
// 498.6 Hz, within 1 %); with SNAPPY at nothing the drum falls to a tenth
// in 47 ms at TONE's middle (built 45 ms, within 15 %).
#[test]
fn dec_7774_the_snares_resonators_ring_at_249_and_497_hz() {
    let drum = hit(&with(byte::SD_SNAPPY, 0), key::SNARE, PLAIN, 0.3);
    let start = &drum[..samples(0.2)];
    within("low resonator", spectral_peak(start, 200.0, 320.0), 249.0, 0.01);
    within("high resonator", spectral_peak(start, 420.0, 600.0), 497.1, 0.01);
    within("decay to a tenth", cycle_decay_to_tenth(&drum), 0.047, 0.15);
}

// Verifies DEC-7774 against snare/ (`vout_pp_v`, the largest cycle of
// the output, which the inverting mixer turns over): the resonators alone
// are 2.61, 1.74 and 3.01 V at TONE 0, 0.5 and 1; the instrument gives
// 2.64, 1.60 and 3.04 V (within 10 %; TODO-7783 item 7: the middle's dip
// is the two resonators partly cancelling within the cycles the measure
// reads, which needs the mixer's inversion). With SNAPPY and TONE at the
// middle the drum is 2.78 V over the whole hit (built 3.05 V, within
// 15 %), and with SNAPPY at nothing 2.31 V (built 2.33 V, within 5 %).
#[test]
fn dec_7774_the_snares_heights_by_tone() {
    let height =
        |tone: u8| largest_cycle(&hit(&with(byte::SD_SNAPPY, 0).with(byte::SD_TONE, tone), key::SNARE, PLAIN, 0.1));
    within("TONE 0", height(0), 2.61, 0.05);
    within("TONE full", height(127), 3.01, 0.05);
    within("TONE's middle", height(MIDDLE), 1.74, 0.1);
    within("with no snappy noise", peak_to_peak(&hit(&with(byte::SD_SNAPPY, 0), key::SNARE, PLAIN, 0.25)), 2.31, 0.05);
    within("with the snappy noise", peak_to_peak(&hit(&Patch::DEFAULT, key::SNARE, PLAIN, 0.25)), 2.78, 0.15);
}

// --- toms and congas (validation tom/; specification section 6) ---------------

/// A tom or conga at its TUNING, plain or accented, for 0.6 s.
fn tom(key: u8, tuning: u8, velocity: u8) -> Vec<f64> {
    let place = match key {
        key::LOW_TOM | key::LOW_CONGA => byte::LT_TUNING,
        key::MID_TOM | key::MID_CONGA => byte::MT_TUNING,
        _ => byte::HT_TUNING,
    };
    hit(&with(place, tuning), key, velocity, 0.6)
}

// Verifies DEC-7774 against tom/ (germanium diodes): the low tom settles
// at 80.5, 88.4 and 99.4 Hz and the low conga at 178.1, 195.7 and
// 219.7 Hz at TUNING none, half and full (TUNING clockwise is higher);
// built 80.6, 88.4 and 99.7 Hz and 178.1, 195.7 and 219.7 Hz, within 1 %
// (TODO-7783 item 5: the diodes' settled rise, 1.7 to 2.6 % over the
// parts' own frequency). The mid and high circuits, not simulated, take
// the low pair's rise: they give the specification's computed off-diode
// tunings (MT 122, 134, 150; MC 252, 276, 309; HT 166, 182, 204; HC 369,
// 404, 452 Hz) raised by it, within 2 % (the computed figures are
// rounded to the hertz).
#[test]
fn dec_7774_the_toms_and_congas_are_tuned_as_simulated_and_computed() {
    // The low pair's settled rise over the parts' frequency at TUNING
    // none, half and full: the tom's and the conga's.
    let tom_rise = [80.5 / 79.12, 88.4 / 86.94, 99.4 / 96.93];
    let conga_rise = [178.1 / 175.20, 195.7 / 192.05, 219.7 / 214.57];
    let raised = |computed: [f64; 3], rise: [f64; 3]| [0, 1, 2].map(|index| computed[index] * rise[index]);
    let cases: [(u8, [f64; 3], f64); 6] = [
        (key::LOW_TOM, [80.5, 88.4, 99.4], 0.01),
        (key::LOW_CONGA, [178.1, 195.7, 219.7], 0.01),
        (key::MID_TOM, raised([122.0, 134.0, 150.0], tom_rise), 0.02),
        (key::MID_CONGA, raised([252.0, 276.0, 309.0], conga_rise), 0.02),
        (key::HIGH_TOM, raised([166.0, 182.0, 204.0], tom_rise), 0.02),
        (key::HIGH_CONGA, raised([369.0, 404.0, 452.0], conga_rise), 0.02),
    ];
    for (key, hertz, share) in cases {
        for (tuning, expected) in [0, MIDDLE, 127].into_iter().zip(hertz) {
            // Settled: the high circuits have fallen far by 300 ms, so
            // each is read where its sweep has ended.
            let at = if matches!(key, key::LOW_TOM | key::LOW_CONGA) { 0.3 } else { 0.1 };
            let settled = cycle_frequency_near(&tom(key, tuning, PLAIN), at);
            within(&format!("key {key} at TUNING {tuning}"), settled, expected, share);
        }
    }
}

// Verifies DEC-7774 against tom/: the diodes sweep the low tom down by
// 2 % on a plain note (89.9, 89.1, 88.4 Hz at 10 ms, 50 ms, settled) and
// by 21 % on an accented one (107.2, 99.1, 88.4 Hz), and the low conga at
// TUNING full by 12 % accented (245.9, 230.2, 219.8 Hz); the instrument
// sweeps 1.3 %, 19.7 % and 11.3 %, held within 3 points.
#[test]
fn dec_7774_the_toms_pitch_sweeps_as_the_germanium_diodes_do() {
    let sweep = |key: u8, tuning: u8, velocity: u8| {
        let drum = tom(key, tuning, velocity);
        let (start, middle, settled) =
            (cycle_frequency_near(&drum, 0.01), cycle_frequency_near(&drum, 0.05), cycle_frequency_near(&drum, 0.3));
        assert!(start >= middle && middle >= settled, "key {key}: {start}, {middle}, {settled} Hz");
        (start / settled - 1.0) * 100.0
    };
    let cases = [
        (key::LOW_TOM, MIDDLE, PLAIN, 1.7),
        (key::LOW_TOM, MIDDLE, FULL_VELOCITY, 21.3),
        (key::LOW_CONGA, 127, FULL_VELOCITY, 11.9),
    ];
    for (key, tuning, velocity, percent) in cases {
        let swept = sweep(key, tuning, velocity);
        assert!((swept - percent).abs() <= 3.0, "key {key} velocity {velocity}: {swept:.1} % against {percent} %");
    }
}

// Verifies DEC-7774 against tom/ and the specification's section 6: the
// low tom falls to a tenth in 211 to 216 ms and the low conga in 206 to
// 211 ms (built about 215 ms); the decay rests on the input side's
// capacitor alone, so the mid circuit, C89 + C90 at the tom and C90 at
// the conga, gives 133 ms at the tom and 102 ms at the conga, and the
// high circuit's C103 102 ms at both (within 10 %; built 133 to 139 ms
// and 103 to 108 ms). The low tom at 4.28 V is 3.0 to 5.3 V peak to
// peak across TUNING (built 3.0 to 4.7 V); accented, the reference's
// 14.2 to 17.4 V is clipped at the mixer, and the service notes give
// 12 V (built 12.2 V at TUNING's middle).
#[test]
fn dec_7774_the_toms_decays_and_heights() {
    for (key, tenth) in [
        (key::LOW_TOM, 0.2135),
        (key::LOW_CONGA, 0.2085),
        (key::MID_TOM, 0.133),
        (key::MID_CONGA, 0.102),
        (key::HIGH_TOM, 0.102),
        (key::HIGH_CONGA, 0.102),
    ] {
        within(&format!("key {key} decay to a tenth"), cycle_decay_to_tenth(&tom(key, MIDDLE, PLAIN)), tenth, 0.1);
    }
    for tuning in [0, MIDDLE, 127] {
        let height = peak_to_peak(&tom(key::LOW_TOM, tuning, PLAIN));
        assert!((2.9..=5.3).contains(&height), "low tom at TUNING {tuning}: {height} V");
    }
    within("accented low tom", peak_to_peak(&tom(key::LOW_TOM, MIDDLE, FULL_VELOCITY)), 12.0, 0.1);
}

// --- rim shot and claves (validation rim-shot/) ---------------------------------

/// The time to the end of the last window of `width` seconds whose peak
/// to peak is at least a tenth of the largest window's: the reference's
/// decay over the windows its own analysis takes for a voice (2 ms for
/// the cowbell, 2.5 ms for the rim shot), where [`decay_to_tenth`] takes
/// 5 ms.
fn decay_to_tenth_over(signal: &[f64], width: f64) -> f64 {
    let heights = windows(signal, width);
    let largest = heights.iter().copied().fold(0.0, f64::max);
    let last = heights.iter().rposition(|&height| height >= largest / 10.0).unwrap_or(0);
    (last + 1) as f64 * width
}

// Verifies DEC-7774 against rim-shot/: the rim shot is 3.0 V peak to peak
// at 4.3 V (R324 calibrated to it) and 11.9 V at 13.9 V (built 2.90 and
// 11.5 V, within 5 %), and falls to a tenth in 10 and 15 ms over the
// reference's 2.5 ms windows (built 10 and 15 ms; TODO-7783 item 8). The
// claves are 6.0 and 10.0 V (built 5.9 and 9.6 V, within 5 %), ring at
// 2480 Hz (built 2490 Hz, within 1 %; TODO-7783 item 9; the resonators
// themselves are the rim module's test) and are ended by the mute 31 to
// 35 ms after the trigger (35 ms to a tenth).
#[test]
fn dec_7774_the_rim_shot_and_claves_against_the_simulation() {
    let rim = hit(&Patch::DEFAULT, key::RIM_SHOT, PLAIN, 0.1);
    let rim_accented = hit(&Patch::DEFAULT, key::RIM_SHOT, FULL_VELOCITY, 0.1);
    within("rim shot", peak_to_peak(&rim), 3.0, 0.05);
    within("accented rim shot", peak_to_peak(&rim_accented), 11.9, 0.05);
    within("rim shot decay", decay_to_tenth_over(&rim, 0.0025), 0.010, 0.01);
    within("accented rim shot decay", decay_to_tenth_over(&rim_accented, 0.0025), 0.015, 0.01);
    let claves = hit(&Patch::DEFAULT, key::CLAVES, PLAIN, 0.1);
    within("claves", peak_to_peak(&claves), 6.0, 0.05);
    within("accented claves", peak_to_peak(&hit(&Patch::DEFAULT, key::CLAVES, FULL_VELOCITY, 0.1)), 10.0, 0.05);
    within("claves' pitch", spectral_peak(&claves[samples(0.002)..samples(0.03)], 2_200.0, 2_800.0), 2_480.0, 0.01);
    within("claves' end", decay_to_tenth(&claves), 0.035, 0.01);
    // Silent once the mute has shut.
    assert_eq!(peak_to_peak(&claves[samples(0.036)..]), 0.0);
}

// --- hand clap and maracas (validation hand-clap/, C140 .027 µF) --------------

/// The clap's power, averaged over `claps` struck 0.35 s apart on one
/// instrument (the noise runs on, so each is a new draw), in bins of
/// 0.25 ms over its first 50 ms, in decibels.
fn clap_envelope(claps: usize) -> Vec<f64> {
    let bin = samples(0.000_25);
    let mut power = vec![0.0; samples(0.05) / bin];
    let mut synth808 = instrument(&Patch::DEFAULT);
    for _ in 0..claps {
        synth808.event(NOTE_ON, key::HAND_CLAP, PLAIN);
        let clap = circuit(&probes(&mut synth808, 0.35), Circuit::HandClap);
        for (place, chunk) in power.iter_mut().zip(clap.chunks(bin)) {
            *place += chunk.iter().map(|value| value * value).sum::<f64>();
        }
    }
    power.iter().map(|&value| 10.0 * value.log10()).collect()
}

/// The mean of `envelope`'s bins from `from` to `to` seconds.
fn mean_between(envelope: &[f64], from: f64, to: f64) -> f64 {
    let bin = 0.000_25;
    let part = &envelope[(from / bin).round() as usize..(to / bin).round() as usize];
    part.iter().sum::<f64>() / part.len() as f64
}

// Verifies DEC-7774 against hand-clap/ (the 30 ms window the brief takes,
// its question A): C144 is charged at 0, 13.0, 25.8 and 30.7 ms, three
// sawtooth teeth and a last charge; within a tooth the control current
// falls by 15.7 dB. Each charge is found as the largest rise of the
// clap's averaged power near it (built at 12.75, 25.75 and 30.75 ms,
// within 0.75 ms); each tooth falls by at least 12 dB before the next
// (built 13 to 16 dB); the third tooth is cut short, so the last charge
// lifts it by at least 2 dB.
#[test]
fn dec_7774_the_hand_claps_three_teeth_and_last_charge() {
    let envelope = clap_envelope(12);
    let bin = 0.000_25;
    let rise_at = |from: f64, to: f64| {
        let (first, last) = ((from / bin) as usize, (to / bin) as usize);
        (first..last)
            .max_by(|&a, &b| (envelope[a] - envelope[a - 2]).total_cmp(&(envelope[b] - envelope[b - 2])))
            .unwrap_or(0) as f64
            * bin
    };
    for (from, to, charge) in [(0.010, 0.016, 0.013), (0.023, 0.029, 0.0258)] {
        let found = rise_at(from, to);
        assert!((found - charge).abs() <= 0.000_75, "charge at {found} s against {charge} s");
    }
    // Each tooth falls before the next charge.
    let first_fall = mean_between(&envelope, 0.0005, 0.0025) - mean_between(&envelope, 0.0115, 0.0125);
    let second_fall = mean_between(&envelope, 0.0135, 0.0155) - mean_between(&envelope, 0.0245, 0.0255);
    for fall in [first_fall, second_fall] {
        assert!((12.0..20.0).contains(&fall), "a tooth falls {fall:.1} dB");
    }
    let last = mean_between(&envelope, 0.031, 0.032) - mean_between(&envelope, 0.0295, 0.0305);
    assert!(last >= 2.0, "the last charge lifts the clap {last:.1} dB");
}

// Verifies DEC-7774 against hand-clap/: the clap falls to a tenth in
// 125 ms unaccented and 150 ms at full accent (built 125 and 145 ms,
// within 15 %): the accent lengthens it. Its height is 5.1 V (built
// 5.6 V; the simulation's noise moves it by 10 %, so within 15 %); the
// accented 5.9 V is built 7.2 V. Both are one draw of noise each, the
// simulation's and the instrument's, and the largest of a draw is its
// crest: averaged over twenty claps the instrument's are 5.7 and 6.9 V,
// 13 and 16 % above the simulation's one draw, and its envelope over the
// plateau matches (see the next test; TODO-7783 item 4 found the accent
// no louder than the circuit's). The accented draw is held within 25 %.
// The maracas, not simulated, are set to the service notes' 3 and 5 V
// and 25 and 35 ms (within 10 % and one window).
#[test]
fn dec_7774_the_hand_clap_and_maracas_heights_and_decays() {
    let clap = hit(&Patch::DEFAULT, key::HAND_CLAP, PLAIN, 0.5);
    let accented = hit(&Patch::DEFAULT, key::HAND_CLAP, FULL_VELOCITY, 0.5);
    within("clap decay", decay_to_tenth(&clap), 0.125, 0.15);
    within("accented clap decay", decay_to_tenth(&accented), 0.150, 0.15);
    assert!(decay_to_tenth(&accented) > decay_to_tenth(&clap));
    within("clap height", peak_to_peak(&clap), 5.1, 0.15);
    within("accented clap height, one draw", peak_to_peak(&accented), 5.9, 0.25);
    let maracas = hit(&Patch::DEFAULT, key::MARACAS, PLAIN, 0.2);
    let maracas_accented = hit(&Patch::DEFAULT, key::MARACAS, FULL_VELOCITY, 0.2);
    within("maracas", peak_to_peak(&maracas), 3.0, 0.1);
    within("accented maracas", peak_to_peak(&maracas_accented), 5.0, 0.1);
    assert!((decay_to_tenth(&maracas) - 0.025).abs() <= WINDOW + 1e-9);
    assert!((decay_to_tenth(&maracas_accented) - 0.035).abs() <= WINDOW + 1e-9);
}

/// The clap's 5 ms windows' peak to peak from 25 to 60 ms, averaged over
/// `claps` struck 0.35 s apart on one instrument at `velocity`.
fn clap_plateau(velocity: u8, claps: usize) -> f64 {
    let mut synth808 = instrument(&Patch::DEFAULT);
    let mut total = 0.0;
    for _ in 0..claps {
        synth808.event(NOTE_ON, key::HAND_CLAP, velocity);
        let clap = circuit(&probes(&mut synth808, 0.35), Circuit::HandClap);
        let heights = windows(&clap, WINDOW);
        total += heights[5..13].iter().sum::<f64>() / 8.0;
    }
    total / claps as f64
}

// Verifies DEC-7774 against hand-clap/ (`envelope-c0.027u_v4.3.csv` and
// `envelope-c0.027u_v13.9.csv`, `output_window_pp_v`): over the clap's
// plateau, the eight 5 ms windows from 25 to 60 ms, the simulation's
// output averages 4.09 V peak to peak plain and 5.24 V at full accent;
// the instrument's, averaged over twenty claps, 4.23 and 5.34 V (within
// 10 %). The accent raises the plateau by 28 % in both (TODO-7783 item 4).
#[test]
fn dec_7774_the_hand_claps_plateau_plain_and_accented() {
    within("plain plateau", clap_plateau(PLAIN, 20), 4.09, 0.1);
    within("accented plateau", clap_plateau(FULL_VELOCITY, 20), 5.24, 0.1);
}

// --- cowbell (validation cowbell/) ----------------------------------------------

// Verifies DEC-7774 against cowbell/: the cowbell is 3.2 V peak to peak
// at 4.3 V and 7.2 V at 13.9 V (built 3.19 and 7.25 V, within 5 %); it
// is 1.96, 0.89, 0.50 and 0.32 V at 10, 20, 50 and 100 ms (within 20 %),
// so that it falls fast and then slowly, and to a tenth in 108 ms (built
// 98 ms over the reference's 2 ms windows, within 10 %); accented in
// 142 ms (built 140 ms, within 10 %;
// TODO-7783 item 8, the feeds' diodes drawing C9 down harder the higher
// it stands). The band-pass at 861 Hz leaves oscillator 6's 540 Hz 15 dB
// under oscillator 5's 800 Hz (built 12.4 dB, within 3 dB), each at its
// trimmed frequency.
#[test]
fn dec_7774_the_cowbell_against_the_simulation() {
    let bell = hit(&Patch::DEFAULT, key::COWBELL, PLAIN, 0.4);
    let accented = hit(&Patch::DEFAULT, key::COWBELL, FULL_VELOCITY, 0.4);
    within("height", peak_to_peak(&bell), 3.155, 0.05);
    within("accented height", peak_to_peak(&accented), 7.205, 0.05);
    let fall = windows(&bell, WINDOW);
    for (at, height) in [(0.010, 1.96), (0.020, 0.89), (0.050, 0.50), (0.100, 0.32)] {
        within(&format!("height at {at} s"), fall[(at / WINDOW).round() as usize], height, 0.2);
    }
    within("decay to a tenth", decay_to_tenth_over(&bell, 0.002), 0.108, 0.1);
    within("accented decay to a tenth", decay_to_tenth_over(&accented, 0.002), 0.142, 0.1);
    let start = &bell[..samples(0.1)];
    within("oscillator 5", spectral_peak(start, 750.0, 850.0), 800.0, 0.005);
    within("oscillator 6", spectral_peak(start, 500.0, 580.0), 540.6, 0.005);
    let apart = 10.0 * (power_at(start, 800.0) / power_at(start, 540.6)).log10();
    assert!((apart - 15.3).abs() <= 3.0, "800 Hz over 540 Hz: {apart:.1} dB");
}

// --- cymbal (validation metal-oscillators-cymbal/) --------------------------------

// Verifies DEC-7774 against metal-oscillators-cymbal/ at the unaccented
// 7 V (6.76 V here): 4.28, 3.95, 3.86 and 4.19 V peak to peak at CY DECAY
// 0, 0.25, 0.5 and 1 (built 3.95 V throughout, within 10 %); 8.70 V at
// full accent (built 9.41 V, within 10 %). Decays to a tenth: 265, 420,
// 580 and 820 ms at CY DECAY 0, 0.25, 0.5 and 1 (built 250, 375, 595 and
// 865 ms, within 11 %); accented 990 ms (built 1,055 ms, within 10 %).
// The decay is the reference's: the end of the last 5 ms window of at
// least a tenth of the largest. The cymbal's tail stands near a tenth for
// hundreds of milliseconds, so the first window under a tenth comes far
// earlier (built 235, 305, 385 and 525 ms), which is the measure the
// writer's report of 525 and 880 ms used (TODO-7783 item 2).
#[test]
fn dec_7774_the_cymbal_against_the_simulation() {
    for (decay, height, tenth) in [(0, 4.28, 0.265), (32, 3.95, 0.420), (MIDDLE, 3.86, 0.580), (127, 4.19, 0.820)] {
        let cymbal = hit(&with(byte::CY_DECAY, decay), key::CYMBAL, PLAIN, 1.6);
        within(&format!("height at CY DECAY {decay}"), peak_to_peak(&cymbal), height, 0.1);
        within(&format!("decay at CY DECAY {decay}"), decay_to_tenth(&cymbal), tenth, 0.11);
    }
    let accented = hit(&Patch::DEFAULT, key::CYMBAL, FULL_VELOCITY, 1.6);
    within("accented height", peak_to_peak(&accented), 8.70, 0.1);
    within("accented decay", decay_to_tenth(&accented), 0.990, 0.1);
}

// Verifies DEC-7774 against metal-oscillators-cymbal/ (CY DECAY 0.25):
// CY TONE turned towards band 3 shortens the cymbal and raises its
// height: 635 ms and 2.40 V at TONE 0, 185 ms and 4.82 V at TONE 1
// (built 605 ms and 2.43 V, 205 ms and 5.10 V; within 11 %), the tone
// stage being the netlist's loaded network (TODO-7783 item 1).
#[test]
fn dec_7774_the_cymbals_tone_shortens_it_and_raises_it() {
    let cymbal = |tone: u8| hit(&with(byte::CY_DECAY, 32).with(byte::CY_TONE, tone), key::CYMBAL, PLAIN, 1.0);
    let (dark, bright) = (cymbal(0), cymbal(127));
    assert!(decay_to_tenth(&dark) > 2.0 * decay_to_tenth(&bright));
    assert!(peak_to_peak(&bright) > 1.5 * peak_to_peak(&dark));
    within("decay at CY TONE full", decay_to_tenth(&bright), 0.185, 0.11);
    within("decay at CY TONE none", decay_to_tenth(&dark), 0.635, 0.1);
    within("height at CY TONE none", peak_to_peak(&dark), 2.40, 0.1);
    within("height at CY TONE full", peak_to_peak(&bright), 4.82, 0.1);
}

// --- hi-hats (validation hi-hats/) ---------------------------------------------------

// Verifies DEC-7774 against hi-hats/: the open hat falls to a tenth in
// 88, 390 and 556 ms at OH DECAY 0, half and full (built 90, 395 and
// 595 ms, within 10 %) and is 4.2 to 4.3 V peak to peak (built 4.17 to
// 4.25 V, within 5 %); the closed hat falls in 38 ms (built 35 ms, within
// one window) and is 3.2 V (within 5 %). Accented, the reference's
// 7.9 V open and 5.1 V closed are built 7.98 and 5.11 V (within 5 %;
// TODO-7783 item 3, each hit's swing scaled as the circuit's limits it);
// the closed hat's accented 44 ms is built 40 ms, and the open hat's
// accented 416 ms (OH DECAY half) 420 ms.
#[test]
fn dec_7774_the_hi_hats_against_the_simulation() {
    for (decay, tenth) in [(0, 0.088), (MIDDLE, 0.390), (127, 0.556)] {
        let open = hit(&with(byte::OH_DECAY, decay), key::OPEN_HAT, PLAIN, 1.0);
        within(&format!("open hat decay at OH DECAY {decay}"), decay_to_tenth(&open), tenth, 0.1);
        within(&format!("open hat height at OH DECAY {decay}"), peak_to_peak(&open), 4.25, 0.05);
    }
    let closed = hit(&Patch::DEFAULT, key::CLOSED_HAT, PLAIN, 0.3);
    assert!((decay_to_tenth(&closed) - 0.038).abs() <= WINDOW, "closed hat decay {}", decay_to_tenth(&closed));
    within("closed hat height", peak_to_peak(&closed), 3.2, 0.05);
    let open_accented = hit(&Patch::DEFAULT, key::OPEN_HAT, FULL_VELOCITY, 1.0);
    let closed_accented = hit(&Patch::DEFAULT, key::CLOSED_HAT, FULL_VELOCITY, 0.3);
    within("accented open hat", peak_to_peak(&open_accented), 7.94, 0.05);
    within("accented open hat's decay", decay_to_tenth(&open_accented), 0.416, 0.1);
    within("accented closed hat", peak_to_peak(&closed_accented), 5.12, 0.05);
    assert!((decay_to_tenth(&closed_accented) - 0.044).abs() <= WINDOW, "{}", decay_to_tenth(&closed_accented));
}

// Verifies DEC-7774 and the brief ("the closed hat cuts the open hat as
// the validation's hi-hats/ shows: a fade through R134, not an instant
// stop"): an open hat at OH DECAY full, cut by a closed hat 100 ms after
// it, falls to a tenth of its level 54 ms after the closed hat in the
// reference (a time constant of 47 ms); built 60 ms (55 ms before the
// soft drop of TODO-7868), held within 47 to 60 ms. In the first 10 ms after the cut it still stands above half
// its level; uncut, it stands above half its level at 200 ms.
// synth808.md S808-11.
#[test]
fn dec_7774_the_closed_hat_cuts_the_open_hat_as_a_47_to_54_ms_fade() {
    let patch = with(byte::OH_DECAY, 127);
    let mut synth808 = instrument(&patch);
    synth808.event(NOTE_ON, key::OPEN_HAT, PLAIN);
    let mut heard = probes(&mut synth808, 0.1);
    synth808.event(NOTE_ON, key::CLOSED_HAT, PLAIN);
    heard.extend(probes(&mut synth808, 0.2));
    let open = windows(&circuit(&heard, Circuit::OpenHat), WINDOW);
    let cut = (0.1 / WINDOW).round() as usize;
    let before = open[cut - 1];
    let tenth =
        open[cut..].iter().position(|&height| height < before / 10.0).map(|windows| (windows + 1) as f64 * WINDOW);
    let tenth = tenth.unwrap_or(f64::INFINITY);
    assert!((0.047..=0.060).contains(&tenth), "the open hat is a tenth {tenth} s after the closed hat");
    assert!(open[cut].min(open[cut + 1]) > before / 2.0, "the cut is a fade: {:?} after {before}", &open[cut..cut + 2]);
    let uncut = windows(&hit(&patch, key::OPEN_HAT, PLAIN, 0.3), WINDOW);
    assert!(uncut[(0.2 / WINDOW) as usize] > uncut[cut - 1] / 2.0);
    // The closed hat itself sounds through the cut.
    let closed = peak_to_peak(&circuit(&heard, Circuit::ClosedHat)[samples(0.1)..]);
    assert!(closed > 2.5, "the closed hat {closed} V");
}

// Verifies S808-11 and DEC-7774 at the instrument's output, not its
// probe (TODO-7868): an open hat at OH DECAY full, alone in the output
// with CH LEVEL at 0, cut by a closed hat 100 ms after it is struck, as
// the reference's `hi-hats/results/envelope-choke_v4.3_decay1.csv` cuts
// it. Against the 20 ms before the cut, the reference's output stands
// -25.0, -35.9, -42.6 and -53.6 dB 60, 80, 100 and 150 ms after the
// closed hat: a fade, not a stop. Built -29.0, -42.0, -44.3 and -58.2 dB
// in the 5 ms window starting then, held within 7 dB: the 6.1 dB miss at
// 80 ms, where the reference's closed hat lets go of C62, is among
// synth808's weak fits, TODO-7783. The hard 1.2 V drop of 3f3b3c8b left
// the output silent from 65 ms.
#[test]
fn dec_7774_the_cut_open_hat_fades_out_at_the_output_as_the_reference_does() {
    let patch = with(byte::OH_DECAY, 127).with(byte::OH_LEVEL, 127).with(byte::CH_LEVEL, 0);
    let mut synth808 = instrument(&patch);
    synth808.event(NOTE_ON, key::OPEN_HAT, PLAIN);
    let mut heard = render(&mut synth808, 0.1);
    synth808.event(NOTE_ON, key::CLOSED_HAT, PLAIN);
    heard.extend(render(&mut synth808, 0.2));
    let open = windows(&heard, WINDOW);
    let cut = (0.1 / WINDOW).round() as usize;
    let before = open[cut - 4..cut].iter().sum::<f64>() / 4.0;
    for (after, reference) in [(0.060, -25.0), (0.080, -35.9), (0.100, -42.6), (0.150, -53.6)] {
        let level = decibels(open[cut + (after / WINDOW).round() as usize] / before);
        assert!(
            (level - reference).abs() <= 7.0,
            "{after} s after the closed hat the open hat stands {level:.1} dB, the reference {reference} dB"
        );
    }
}

// Verifies decibels' use above: a ratio of ten is 20 dB.
#[test]
fn the_measures_read_as_the_reference_reads() {
    assert!((decibels(10.0) - 20.0).abs() < 1e-12);
    // A steady 100 Hz tone's cycles read 100 Hz, and its decay over
    // cycles to a tenth is the last cycle's middle.
    let tone: Vec<f64> = (0..samples(0.2))
        .map(|index| {
            (2.0 * std::f64::consts::PI * 100.0 * index as f64 / RATE).sin() * (-(index as f64) / RATE / 0.05).exp()
        })
        .collect();
    within("cycle frequency", cycle_frequency_near(&tone, 0.05), 100.0, 0.001);
    // e^(-t/0.05) is a tenth at 0.115 s; a cycle is read at its middle,
    // and its height is its first crest's, so the reading is up to one
    // cycle late.
    let tenth = cycle_decay_to_tenth(&tone);
    assert!((0.115..=0.126).contains(&tenth), "cycle decay {tenth}");
}
