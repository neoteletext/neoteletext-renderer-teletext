//! synth303's oscillator against the circuit simulation of its VCO
//! (`synthesizer-reference/tb-303/validation/vco_sweep.csv`, run on
//! 21 November 2026): the pitch of every key and how it strays from one
//! volt an octave, TUNING's 700 cents either way, the pitch bend and its
//! range, and the square wave's duty, height and falling top, which the
//! waveshaper makes from the sawtooth (DEC-7018, TODO-7019).

// Without the feature there is nothing here to test.
#![cfg(feature = "synth303")]
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "a test"
)]

#[path = "analog_support.rs"]
mod analog;
#[path = "synth303_support.rs"]
mod support;

use std::f64::consts::PI;

use neoteletext_audio_instruments::midi::{Banks, ChannelMessage, Instrument, Message, status};
use neoteletext_audio_instruments::synth303::law::{self, OCTAVE};
use neoteletext_audio_instruments::synth303::midi::Midi;
use neoteletext_audio_instruments::synth303::{Patch, Synth303, Waveform};
use support::{
    CONTROL, NOTE_ON, PITCH_BEND, PLAIN, RATE, cents, frequency, instrument, octaves, open, play, probes, samples,
};

/// The VCO's simulation after the service notes' calibration, a row for
/// each quarter of a volt of control voltage from 0.5 V to 5.5 V: the
/// control voltage, the frequency in hertz, its error from one volt an
/// octave in cents, the square wave's duty, and its height (top less
/// bottom) in volts.
///
/// Source: `tb-303/validation/vco_sweep.csv`, columns `cv_volts`,
/// `freq_hz`, `error_cents`, `square_duty`, and `square_max_v` less
/// `square_min_v`.
#[allow(clippy::unreadable_literal, reason = "the simulation's figures as its file prints them")]
const SWEEP: [(f64, f64, f64, f64, f64); 21] = [
    (0.5, 23.1813, 4.23323, 0.644345, 2.86703),
    (0.75, 27.5523, 3.28856, 0.619913, 3.02992),
    (1.0, 32.7494, 2.44182, 0.596489, 3.20976),
    (1.25, 38.9298, 1.73029, 0.574752, 3.37129),
    (1.5, 46.2809, 1.18217, 0.555368, 3.48034),
    (1.75, 55.0236, 0.74228, 0.53851, 3.54115),
    (2.0, 65.4228, 0.434879, 0.524166, 3.53037),
    (2.25, 77.7914, 0.214779, 0.511684, 3.49211),
    (2.5, 92.5033, 0.0878226, 0.500712, 3.45411),
    (2.75, 110.001, 0.00984712, 0.490456, 3.42239),
    (3.0, 130.814, 0.0112356, 0.480391, 3.39890),
    (3.25, 155.563, -0.00746491, 0.469942, 3.38442),
    (3.5, 184.998, 0.00947781, 0.458866, 3.37926),
    (3.75, 220.001, 0.00880288, 0.446868, 3.38325),
    (4.0, 261.624, -0.00745541, 0.433662, 3.39579),
    (4.25, 311.107, -0.111776, 0.419672, 3.41592),
    (4.5, 369.941, -0.248259, 0.40495, 3.44276),
    (4.75, 439.868, -0.518365, 0.389725, 3.47445),
    (5.0, 522.987, -0.874636, 0.37428, 3.51033),
    (5.25, 621.745, -1.41619, 0.359436, 3.54731),
    (5.5, 739.08, -2.12658, 0.345267, 3.58262),
];

/// The MIDI key of a row of [`SWEEP`]: key 45 is 2.75 V, and a quarter
/// of a volt is three semitones (specification, section 3, "Pitch law").
fn key_of(row: usize) -> u8 {
    18 + 3 * row as u8
}

/// The sawtooth's swing at the waveform switch, in volts.
///
/// Source: `tb-303/validation/vco_calibration.txt`, "saw (Q28 source)
/// 5.581..11.153 V".
const SAW_SWING: f64 = 11.153 - 5.581;

/// The simulation's error from one volt an octave, in cents, at a pitch
/// in octaves from key 45, along the straight line between its rows.
fn simulated_error(octaves: f64) -> f64 {
    let position = ((octaves + 2.25) * 4.0).clamp(0.0, 20.0);
    let index = (position.floor() as usize).min(19);
    let part = position - index as f64;
    SWEEP[index].2 + part * (SWEEP[index + 1].2 - SWEEP[index].2)
}

/// How near the measured pitch is to the simulation's, in cents: the
/// tracking table's entries are the simulation's to a thousandth of a
/// cent, and what is left is the oscillator's fixed point and this
/// measurement.
const PITCH_NEAR: f64 = 0.2;

#[test]
fn every_key_of_the_simulations_range_sounds_its_simulated_pitch() {
    // The writer's figures at 23, 32.7, 65.4, 110, 523 and 740 Hz were
    // +4.15, +2.50, +0.40, 0.00, -0.90 and -2.15 cents.
    for row in [0, 2, 6, 9, 18, 20] {
        let key = key_of(row);
        let (_, simulated, error, _, _) = SWEEP[row];
        let signal = play(&open(), key, PLAIN, 1.5, 0.0);
        let measured = frequency(&signal[samples(0.5)..], simulated, 10);
        let ideal = 110.0 * ((f64::from(key) - 45.0) / 12.0).exp2();
        println!(
            "key {key}: {measured:.4} Hz, {:+.3} cents from one volt an octave (simulated {error:+.3}), {:+.3} from the simulation",
            cents(ideal, measured),
            cents(simulated, measured)
        );
        assert!(cents(simulated, measured).abs() < PITCH_NEAR, "key {key}: {measured} Hz for {simulated}");
    }
}

#[test]
fn the_oscillators_pitch_law_tracks_the_simulation_at_every_row() {
    // The probe's pitch is the one the oscillator is set to: one volt an
    // octave and the tracking error added.
    for (row, &(_, simulated, _, _, _)) in SWEEP.iter().enumerate() {
        let mut synth303 = instrument(&open());
        synth303.event(NOTE_ON, key_of(row), PLAIN);
        let probe = *probes(&mut synth303, 0.001).last().unwrap();
        let hertz = 110.0 * octaves(probe.pitch).exp2();
        assert!(cents(simulated, hertz).abs() < 0.05, "row {row}: {hertz} Hz for {simulated}");
    }
    // Key 45 is 110 Hz, and every key its MIDI pitch, before tracking.
    assert_eq!(law::PITCH_KEY, 45);
    assert_eq!(law::PITCH, 110_000);
}

#[test]
fn keys_beyond_the_simulations_range_keep_the_ends_error() {
    // Below 0.5 V and above 5.5 V the tracking holds its last entry.
    for (key, row) in [(0u8, 0usize), (6, 0), (100, 20), (127, 20)] {
        let mut synth303 = instrument(&open());
        synth303.event(NOTE_ON, key, PLAIN);
        let probe = *probes(&mut synth303, 0.001).last().unwrap();
        let ideal = (f64::from(key) - 45.0) / 12.0;
        let error = (octaves(probe.pitch) - ideal) * 1200.0;
        assert!((error - SWEEP[row].2).abs() < 0.01, "key {key}: {error} cents");
    }
}

/// What the TUNING law's whole cents may leave of a place between its
/// ends, in cents.
const WHOLE_CENT: f64 = 1.0;

/// The pitch of key 45 with TUNING at `tuning`, in cents from 110 Hz,
/// measured.
fn tuned(tuning: u8) -> f64 {
    let signal = play(&Patch { tuning, ..open() }, 45, PLAIN, 1.0, 0.0);
    let expected = 110.0 * (f64::from(i32::from(tuning) - 64) * 700.0 / 63.0 / 1200.0).exp2();
    cents(110.0, frequency(&signal[samples(0.4)..], expected, 10))
}

#[test]
fn tuning_moves_the_pitch_700_cents_either_way_along_a_linear_track() {
    // Service notes page 1: about +/-700 cents, a perfect fifth
    // (specification, section 3, "TUNING control"); the track is linear
    // (B). The oscillator's own tracking at the moved pitch is added. The
    // law keeps whole cents, so a place between the ends may stand up to
    // a cent nearer the centre than the straight line.
    for (tuning, wanted) in [(0u8, -700.0), (1, -700.0), (32, -355.556), (64, 0.0), (96, 355.556), (127, 700.0)] {
        let found = tuned(tuning);
        let expected = wanted + simulated_error(wanted / 1200.0);
        println!("TUNING {tuning}: {found:+.3} cents for {expected:+.3}");
        let near = if matches!(tuning, 32 | 96) { PITCH_NEAR + WHOLE_CENT } else { PITCH_NEAR };
        assert!((found - expected).abs() < near, "TUNING {tuning}: {found} cents for {expected}");
    }
}

/// The probe's pitch in cents from key 45 with a bend of `value` sent to
/// `synth303`.
fn bent(synth303: &mut Synth303, value: u16) -> f64 {
    synth303.event(PITCH_BEND, (value & 0x7f) as u8, (value >> 7) as u8);
    let probe = *probes(synth303, 0.001).last().unwrap();
    octaves(probe.pitch) * 1200.0 - simulated_error(octaves(probe.pitch))
}

#[test]
fn the_pitch_bend_moves_two_semitones_either_way_and_reset_all_controllers_centres_it() {
    let mut synth303 = instrument(&open());
    synth303.event(NOTE_ON, 45, PLAIN);
    for (value, wanted) in [(0x2000u16, 0.0), (0x3fff, 200.0 * 8191.0 / 8192.0), (0, -200.0), (0x3000, 100.0)] {
        let found = bent(&mut synth303, value);
        assert!((found - wanted).abs() < 0.05, "bend {value:#x}: {found} cents for {wanted}");
        assert_eq!(synth303.pitch_bend(), value);
    }
    synth303.event(CONTROL, 121, 0);
    assert_eq!(synth303.pitch_bend(), 0x2000);
    assert!(bent(&mut synth303, 0x2000).abs() < 0.05);
}

#[test]
fn registered_parameter_0_sets_the_bends_range() {
    let banks = Banks::none();
    let cc = |number, value| Message::Channel(ChannelMessage::new(status::CONTROL_CHANGE, 0, number, value));
    let mut midi = Midi::new(Synth303::new());
    let mut out = vec![0i16; 48];
    midi.midi(&Message::Channel(ChannelMessage::new(status::NOTE_ON, 0, 45, PLAIN)), &banks);
    // Twelve semitones, then the bend full down.
    for (number, value) in [(101, 0), (100, 0), (6, 12)] {
        midi.midi(&cc(number, value), &banks);
    }
    midi.midi(&Message::Channel(ChannelMessage::new(status::PITCH_BEND, 0, 0, 0)), &banks);
    midi.render(&mut out);
    let probe = midi.synth303().probe();
    let found = octaves(probe.pitch) * 1200.0 - simulated_error(octaves(probe.pitch));
    assert!((found + 1200.0).abs() < 0.05, "{found} cents for -1200");
    // The most is two octaves: 30 semitones give 24.
    midi.midi(&cc(6, 30), &banks);
    midi.render(&mut out);
    let probe = midi.synth303().probe();
    let found = octaves(probe.pitch) * 1200.0 - simulated_error(octaves(probe.pitch));
    assert!((found + 2400.0).abs() < 0.05, "{found} cents for -2400");
}

/// The magnitude of harmonic `n` of the square wave as the voice makes
/// it: low for `1 - duty` of the cycle, then high, its top `height`
/// falling with a time constant of `droop` seconds, in a cycle of
/// `period` seconds. Integrated numerically.
fn square_harmonic(duty: f64, height: f64, droop: f64, period: f64, n: f64) -> f64 {
    const STEPS: usize = 20_000;
    let (mut real, mut imaginary) = (0.0, 0.0);
    for index in 0..STEPS {
        let phase = (index as f64 + 0.5) / STEPS as f64;
        let value = if phase < 1.0 - duty { 0.0 } else { height * (-(phase - (1.0 - duty)) * period / droop).exp() };
        real += value * (2.0 * PI * n * phase).cos();
        imaginary += value * (2.0 * PI * n * phase).sin();
    }
    2.0 * real.hypot(imaginary) / STEPS as f64
}

/// The square wave's first two harmonics over the sawtooth's, measured
/// through the same open filter, which cancels the filter's response at
/// each: (fundamental over fundamental, and the square's second over its
/// first with the sawtooth's second over its first taken out).
fn square_over_sawtooth(key: u8, expected: f64) -> (f64, f64) {
    let saw = play(&open(), key, PLAIN, 1.5, 0.0);
    let square = play(&Patch { waveform: Waveform::Square, ..open() }, key, PLAIN, 1.5, 0.0);
    let (saw, square) = (&saw[samples(0.5)..], &square[samples(0.5)..]);
    let cycles = frequency(saw, expected, 10) / RATE;
    let (saw1, saw2) = (analog::amplitude(saw, cycles), analog::amplitude(saw, 2.0 * cycles));
    let (square1, square2) = (analog::amplitude(square, cycles), analog::amplitude(square, 2.0 * cycles));
    (square1 / saw1, (square2 / square1) / (saw2 / saw1))
}

/// The square wave's falling top, in seconds: R45 22 kohm with C11 1 uF.
///
/// Source: specification, section 3, "Waveshaper".
const DROOP: f64 = 0.022;

#[test]
fn the_square_waves_duty_and_height_follow_the_waveshapers_simulation() {
    // The sawtooth's harmonics fall as 1/n, so its first over its second
    // is a half; the square's second over its first depends on its duty.
    for row in [2, 6, 9, 14, 18, 20] {
        let (_, hertz, _, duty, height) = SWEEP[row];
        let (fundamental, second) = square_over_sawtooth(key_of(row), hertz);
        let period = 1.0 / hertz;
        let model = |duty| {
            let first = square_harmonic(duty, height, DROOP, period, 1.0);
            (first * PI / SAW_SWING, square_harmonic(duty, height, DROOP, period, 2.0) / first * 2.0)
        };
        let (wanted_fundamental, wanted_second) = model(duty);
        // A duty of a half everywhere, as a plain square wave has.
        let (_, half_second) = model(0.5);
        println!(
            "key {}: fundamental {fundamental:.4} for {wanted_fundamental:.4}; second {second:.4} for {wanted_second:.4} (a half duty: {half_second:.4})",
            key_of(row)
        );
        assert!((fundamental / wanted_fundamental - 1.0).abs() < 0.025, "key {}: height", key_of(row));
        assert!((second - wanted_second).abs() < 0.045, "key {}: duty", key_of(row));
    }
}

#[test]
fn the_square_waves_top_falls_with_a_time_constant_of_22_ms() {
    // At the low keys the top is high for 8 to 18 ms and falls a third or
    // more: the fundamental shows the time constant. Solved for it.
    for row in [2, 6] {
        let (_, hertz, _, duty, height) = SWEEP[row];
        let (fundamental, _) = square_over_sawtooth(key_of(row), hertz);
        let ratio = |droop| square_harmonic(duty, height, droop, 1.0 / hertz, 1.0) * PI / SAW_SWING;
        let (mut low, mut high) = (0.002f64, 0.5f64);
        for _ in 0..50 {
            let middle = (low * high).sqrt();
            if ratio(middle) < fundamental { low = middle } else { high = middle }
        }
        let flat = ratio(1e9);
        println!(
            "key {}: the top falls with {:.1} ms (a flat top would give {flat:.4}, measured {fundamental:.4})",
            key_of(row),
            low * 1e3
        );
        assert!((low - DROOP).abs() < 0.003, "key {}: {} ms", key_of(row), low * 1e3);
    }
}

#[test]
fn the_square_waves_tables_are_the_simulations() {
    // The law's tables against the simulation's columns, row by row: the
    // share low (one less the duty) at each pitch, and the height.
    for (row, &(_, _, _, duty, height)) in SWEEP.iter().enumerate() {
        let at = ((row as i32 - 9) * OCTAVE) / 4;
        let low = f64::from(law::sweep(&law::SQUARE_LOW, at)) / f64::from(1u32 << 31);
        assert!((low - (1.0 - duty)).abs() < 2e-6, "row {row}: {low}");
        assert!((f64::from(law::SQUARE_HEIGHT[row]) / 1e6 - height).abs() < 1e-5, "row {row}");
    }
    // Between rows the duty is read along a straight line.
    let half_way = law::sweep(&law::SQUARE_LOW, OCTAVE / 8);
    let ends = i64::midpoint(i64::from(law::SQUARE_LOW[9]), i64::from(law::SQUARE_LOW[10]));
    assert!((i64::from(half_way) - ends).abs() < 4, "{half_way} for {ends}");
}
