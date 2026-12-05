//! Playing synth808 (DEC-7774 item 6, the synth808 writer's brief;
//! TODO-7019 stage 4): the drum map and each hit's switch, the accent's
//! threshold and the trigger levels, retriggering without a reset, all
//! sound off, the meter, and the same samples however the render calls
//! are cut.

// Without the feature there is no instrument to play.
#![cfg(feature = "synth808")]
#![allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::float_cmp,
    reason = "a test reports a failure by panicking, on data it built to a known size, measured in f64"
)]

mod synth808_support;

use neoteletext_audio_instruments::midi::MeterStage;
use neoteletext_audio_instruments::synth808::interface::drum_of_key;
use neoteletext_audio_instruments::synth808::law::{
    ACCENTED_MILLIVOLTS, UNACCENTED_MILLIVOLTS, VOICING_MILLIVOLTS, trigger_millivolts, voicing_millivolts,
};
use neoteletext_audio_instruments::synth808::patch::byte;
use neoteletext_audio_instruments::synth808::{Circuit, Drum, Patch, Synth808};
use synth808_support::{
    ACCENTED, CONTROL, FULL_VELOCITY, NOTE_OFF, NOTE_ON, PITCH_BEND, PLAIN, circuit, cycle_frequency_near, hit,
    instrument, key, peak, peak_to_peak, probes, render, rms, samples, with,
};

/// The General MIDI percussion keys of the brief's table, with their drum
/// (DEC-7774 item 6).
const MAP: [(u8, Drum); 25] = [
    (35, Drum::BassDrum),
    (36, Drum::BassDrum),
    (37, Drum::RimShot),
    (38, Drum::Snare),
    (39, Drum::HandClap),
    (40, Drum::Snare),
    (41, Drum::LowTom),
    (42, Drum::ClosedHat),
    (43, Drum::LowTom),
    (44, Drum::ClosedHat),
    (45, Drum::MidTom),
    (46, Drum::OpenHat),
    (47, Drum::MidTom),
    (48, Drum::HighTom),
    (49, Drum::Cymbal),
    (50, Drum::HighTom),
    (51, Drum::Cymbal),
    (56, Drum::Cowbell),
    (57, Drum::Cymbal),
    (59, Drum::Cymbal),
    (62, Drum::HighConga),
    (63, Drum::MidConga),
    (64, Drum::LowConga),
    (70, Drum::Maracas),
    (75, Drum::Claves),
];

// --- the drum map ------------------------------------------------------------

// Verifies DEC-7774 item 6: the drum map is the brief's table exactly, on
// the General MIDI keys; every other key plays nothing; the five switched
// drums are the congas, the claves and the maracas, each on the circuit
// of its pair.
// synth808.md S808-3.
#[test]
fn dec_7774_the_drum_map_is_the_briefs_general_midi_table() {
    for key in 0..=127_u8 {
        let expected = MAP.iter().find(|(mapped, _)| *mapped == key).map(|(_, drum)| *drum);
        assert_eq!(drum_of_key(key), expected, "key {key}");
    }
    for key in 128..=255_u8 {
        assert_eq!(drum_of_key(key), None);
    }
    let pairs = [
        (Drum::LowTom, Drum::LowConga, Circuit::LowTom),
        (Drum::MidTom, Drum::MidConga, Circuit::MidTom),
        (Drum::HighTom, Drum::HighConga, Circuit::HighTom),
        (Drum::RimShot, Drum::Claves, Circuit::RimShot),
        (Drum::HandClap, Drum::Maracas, Circuit::HandClap),
    ];
    for (first, second, circuit) in pairs {
        assert_eq!((first.circuit(), second.circuit()), (circuit, circuit));
        assert!(!first.switched() && second.switched(), "{second:?}");
    }
    for (_, drum) in MAP {
        let paired = pairs.iter().any(|(_, second, _)| *second == drum);
        assert_eq!(drum.switched(), paired, "{drum:?}");
    }
    assert_eq!(Circuit::ALL.iter().enumerate().filter(|(index, circuit)| circuit.index() == *index).count(), 11);
}

// Verifies DEC-7774 item 6: each mapped key strikes its own circuit and no
// other; a key of no drum is ignored and counted and sounds nothing.
// synth808.md S808-1 and S808-3.
#[test]
fn dec_7774_each_key_strikes_its_own_circuit_and_an_unmapped_key_is_counted() {
    for (key, drum) in MAP {
        let mut synth808 = instrument(&Patch::DEFAULT);
        synth808.event(NOTE_ON, key, PLAIN);
        let heard = probes(&mut synth808, 0.01);
        for circuit_struck in Circuit::ALL {
            let height = peak(&circuit(&heard, circuit_struck));
            if circuit_struck == drum.circuit() {
                assert!(height > 0.1, "key {key} gives {circuit_struck:?} {height} V");
            } else {
                assert_eq!(height, 0.0, "key {key} sounds {circuit_struck:?}");
            }
        }
        assert_eq!(synth808.ignored_events(), 0);
    }
    let mut synth808 = instrument(&Patch::DEFAULT);
    let mut ignored = 0;
    for key in (0..=127_u8).filter(|&key| drum_of_key(key).is_none()) {
        synth808.event(NOTE_ON, key, FULL_VELOCITY);
        synth808.event(NOTE_OFF, key, 0);
        ignored += 2;
        assert_eq!(synth808.ignored_events(), ignored, "key {key}");
    }
    assert_eq!(synth808.sounding(), 0);
    assert!(render(&mut synth808, 0.02).iter().all(|&sample| sample == 0.0));
}

// Verifies DEC-7774 item 6: a note off, and a note on of velocity 0,
// changes nothing; the voices are one-shot.
// synth808.md S808-5.
#[test]
fn dec_7774_note_off_and_velocity_0_change_nothing() {
    let play = |release: bool| {
        let mut synth808 = instrument(&Patch::DEFAULT);
        synth808.event(NOTE_ON, key::OPEN_HAT, PLAIN);
        synth808.event(NOTE_ON, key::BASS_DRUM, PLAIN);
        let mut out = render(&mut synth808, 0.02);
        if release {
            synth808.event(NOTE_OFF, key::OPEN_HAT, 64);
            synth808.event(NOTE_ON, key::BASS_DRUM, 0);
            synth808.event(NOTE_ON, key::SNARE, 0);
        }
        out.extend(render(&mut synth808, 0.1));
        assert_eq!(synth808.ignored_events(), 0);
        out
    };
    assert_eq!(play(true), play(false));
}

/// The low tom circuit's output when its keys strike it at the given
/// times, in seconds, all plain, over `seconds`.
fn tom_circuit(strikes: &[(f64, u8)], seconds: f64) -> Vec<f64> {
    let mut synth808 = instrument(&Patch::DEFAULT);
    let mut heard = Vec::new();
    for &(at, key) in strikes {
        heard.extend(probes(&mut synth808, at - heard.len() as f64 / synth808_support::RATE));
        synth808.event(NOTE_ON, key, PLAIN);
    }
    heard.extend(probes(&mut synth808, seconds - heard.len() as f64 / synth808_support::RATE));
    circuit(&heard, Circuit::LowTom)
}

// Verifies DEC-7774 item 6 ("a note of a switched pair sets that
// circuit's switch for the hit it starts"): a low conga struck while the
// low tom rings takes the circuit to the conga's pitch at once, and the
// tom struck after takes it back; the same for the rim shot's claves and
// the clap's maracas.
// synth808.md S808-3.
#[test]
fn dec_7774_each_hit_sets_its_circuits_switch_even_while_the_other_rings() {
    // At TUNING's middle the low tom rings at 87 Hz and the conga at
    // 193 Hz (measured; validation tom/ 88.4 and 195.7 Hz).
    let heard = tom_circuit(&[(0.0, key::LOW_TOM), (0.1, key::LOW_CONGA), (0.25, key::LOW_TOM)], 0.4);
    let tom = cycle_frequency_near(&heard[..samples(0.1)], 0.06);
    let conga = cycle_frequency_near(&heard[..samples(0.25)], 0.2);
    let tom_again = cycle_frequency_near(&heard, 0.35);
    assert!((84.0..91.0).contains(&tom), "tom {tom} Hz");
    assert!((185.0..200.0).contains(&conga), "conga struck over the tom {conga} Hz");
    assert!((84.0..91.0).contains(&tom_again), "tom struck over the conga {tom_again} Hz");
    // The rim shot's circuit at the claves rings at 2.5 kHz for 33 ms; at
    // the rim shot it is over in about 10 ms.
    let rim = hit(&Patch::DEFAULT, key::RIM_SHOT, PLAIN, 0.03);
    let claves = hit(&Patch::DEFAULT, key::CLAVES, PLAIN, 0.03);
    assert!(peak_to_peak(&claves[samples(0.02)..]) > 10.0 * peak_to_peak(&rim[samples(0.02)..]));
    // The clap's teeth go on to 30 ms; the maracas are a tenth by 25 ms.
    let clap = hit(&Patch::DEFAULT, key::HAND_CLAP, PLAIN, 0.04);
    let maracas = hit(&Patch::DEFAULT, key::MARACAS, PLAIN, 0.04);
    assert!(peak_to_peak(&clap[samples(0.03)..]) > 3.0 * peak_to_peak(&maracas[samples(0.03)..]));
    // A claves struck over a ringing rim shot rings as the claves.
    let mut synth808 = instrument(&Patch::DEFAULT);
    synth808.event(NOTE_ON, key::RIM_SHOT, PLAIN);
    let _ = probes(&mut synth808, 0.002);
    synth808.event(NOTE_ON, key::CLAVES, PLAIN);
    let over = circuit(&probes(&mut synth808, 0.03), Circuit::RimShot);
    assert!(peak_to_peak(&over[samples(0.02)..]) > 10.0 * peak_to_peak(&rim[samples(0.02)..]));
}

// --- the accent ---------------------------------------------------------------

/// Every circuit struck at `velocity`; the output for 50 ms.
fn everything_at(velocity: u8) -> Vec<i16> {
    let mut synth808 = instrument(&Patch::DEFAULT.with(byte::ACCENT_LEVEL, 100));
    for key in key::ALL {
        synth808.event(NOTE_ON, key, velocity);
    }
    let mut out = vec![0_i16; samples(0.05)];
    synth808.render(&mut out);
    out
}

// Verifies DEC-7774 item 6: a note on of velocity 100 or more is accented
// and below 100 is not, and velocity gives nothing finer than the two.
// synth808.md S808-4.
#[test]
fn dec_7774_velocity_99_is_plain_and_100_is_accented_and_nothing_finer() {
    let plain = everything_at(PLAIN);
    let accented = everything_at(ACCENTED);
    assert_ne!(plain, accented, "99 and 100 are the two levels");
    for velocity in [1, 50] {
        assert_eq!(everything_at(velocity), plain, "velocity {velocity}");
    }
    assert_eq!(everything_at(FULL_VELOCITY), accented, "velocity 127");
}

// Verifies DEC-7774 item 6 and the validation's trigger-bus/: the trigger
// is 4.28 V unaccented whatever ACCENT LEVEL says; accented it rises from
// 4.20 V at ACCENT LEVEL 0 to 13.72 V at full on VR3's linear track
// (trigger-levels.csv, one voice open); the voicing board's trigger is
// IC2a's mapping of it, 6.8 to 14.07 V (ic2a-transfer.csv).
// synth808.md S808-4.
#[test]
fn dec_7774_the_trigger_levels_follow_accent_level_as_the_validation_simulates() {
    for level in 0..=127_u8 {
        assert_eq!(trigger_millivolts(false, level), UNACCENTED_MILLIVOLTS);
    }
    assert_eq!(UNACCENTED_MILLIVOLTS, 4_283);
    assert_eq!(ACCENTED_MILLIVOLTS, [4_202, 6_549, 8_894, 11_271, 13_724]);
    assert_eq!(trigger_millivolts(true, 0), 4_202);
    assert_eq!(trigger_millivolts(true, 127), 13_724);
    let mut last = 0;
    for level in 0..=127_u8 {
        let millivolts = trigger_millivolts(true, level);
        assert!(millivolts >= last, "ACCENT LEVEL {level}");
        last = millivolts;
        // Within 8 mV of a straight line through the five simulated points
        // (the integer interpolation truncates by up to 6 mV).
        let share = f64::from(level) / 127.0 * 4.0;
        let below = (share.floor() as usize).min(3);
        let expected = f64::from(ACCENTED_MILLIVOLTS[below])
            + (share - below as f64) * f64::from(ACCENTED_MILLIVOLTS[below + 1] - ACCENTED_MILLIVOLTS[below]);
        assert!((f64::from(millivolts) - expected).abs() <= 8.0, "ACCENT LEVEL {level}: {millivolts} mV");
    }
    // IC2a: 6.76 V for the unaccented 4.28 V (validation 6.8 V at 4.3 V),
    // 14.07 V at full accent, flat from 13 V.
    assert!((6_740..=6_790).contains(&voicing_millivolts(UNACCENTED_MILLIVOLTS)));
    assert!((14_060..=14_075).contains(&voicing_millivolts(13_724)));
    assert_eq!(voicing_millivolts(30_000), *VOICING_MILLIVOLTS.last().unwrap_or(&0));
    assert_eq!(voicing_millivolts(0), VOICING_MILLIVOLTS[0]);
    for (index, &millivolts) in VOICING_MILLIVOLTS.iter().enumerate() {
        assert_eq!(voicing_millivolts(4_000 + 500 * index as i32), millivolts);
    }
}

// Verifies DEC-7774 item 6 as heard: an accented bass drum grows with
// ACCENT LEVEL; at ACCENT LEVEL 0 it is no louder than a plain one (the
// validation's "with ACCENT LEVEL at its minimum an accented note is no
// louder than an unaccented one"); a plain note does not hear the knob.
// synth808.md S808-4.
#[test]
fn dec_7774_accent_level_sets_the_accented_hits_height_and_not_the_plain_ones() {
    let height = |accent_level: u8, velocity: u8| {
        peak_to_peak(&hit(&with(byte::ACCENT_LEVEL, accent_level), key::BASS_DRUM, velocity, 0.06))
    };
    let plain = height(127, PLAIN);
    assert_eq!(height(0, PLAIN), plain);
    let heights: Vec<f64> = [0, 32, 64, 96, 127].iter().map(|&level| height(level, FULL_VELOCITY)).collect();
    assert!(heights.windows(2).all(|pair| pair[1] > pair[0]), "{heights:?}");
    assert!(heights[0] <= plain && heights[0] > 0.95 * plain, "{} against {plain}", heights[0]);
    assert!(heights[4] > 2.5 * plain);
}

// --- retriggering -------------------------------------------------------------

// Verifies DEC-7774 ("a new hit retriggers it, without resetting what the
// circuit does not reset: the bass drum's 'no machine gun' behaviour",
// DAFx-14 figure 12): a bass drum struck while it rings rings on with the
// new stroke added; what follows the second stroke is not a fresh
// stroke's sound but carries the first's ring.
// synth808.md S808-5.
#[test]
fn dec_7774_a_bass_drum_struck_twice_keeps_ringing() {
    let patch = with(byte::BD_DECAY, 127);
    let once = hit(&patch, key::BASS_DRUM, PLAIN, 0.4);
    let mut synth808 = instrument(&patch);
    synth808.event(NOTE_ON, key::BASS_DRUM, PLAIN);
    let mut twice = circuit(&probes(&mut synth808, 0.15), Circuit::BassDrum);
    synth808.event(NOTE_ON, key::BASS_DRUM, PLAIN);
    twice.extend(circuit(&probes(&mut synth808, 0.25), Circuit::BassDrum));
    let second = samples(0.15);
    let window = samples(0.05);
    // What the second stroke left besides a fresh stroke's sound.
    let fresh = &once[..window];
    let left: Vec<f64> = twice[second..second + window].iter().zip(fresh).map(|(both, new)| both - new).collect();
    let first_ring = rms(&once[second..second + window]);
    assert!(first_ring > 0.2, "the first stroke still rings at 150 ms: {first_ring} V");
    assert!(rms(&left) > 0.5 * first_ring, "the first stroke's ring was emptied: {} of {first_ring} V", rms(&left));
    // And the drum sounds on through the second stroke, with no gap.
    let around = &twice[second - samples(0.002)..second + samples(0.002)];
    assert!(peak(around) > 0.2);
}

// --- all sound off --------------------------------------------------------------

/// Every circuit struck, accented.
fn all_struck() -> Synth808 {
    let mut synth808 = instrument(&Patch::DEFAULT);
    for key in key::ALL {
        synth808.event(NOTE_ON, key, FULL_VELOCITY);
    }
    synth808
}

/// All sound off fades over 5.3 ms: 256 samples.
const FADE: usize = 256;
/// The fade and the decimators' tail.
const SILENT_WITHIN: usize = 1_024;

// Verifies MIDI-86 as synth808 takes it (DEC-7774; the module's "all sound
// off fades every voice out over 5.3 ms and empties it"): the sound fades
// rather than stops, is silent within 1,024 samples, every voice is
// emptied, and a drum struck after sounds from rest.
// synth808.md S808-9.
#[test]
fn dec_7774_all_sound_off_fades_empties_and_the_next_hit_sounds_from_rest() {
    let mut synth808 = all_struck();
    let _ = render(&mut synth808, 0.03);
    assert_eq!(synth808.sounding(), 11);
    synth808.event(CONTROL, 120, 0);
    let mut out = vec![0_i16; SILENT_WITHIN];
    synth808.render(&mut out);
    // A fade: the first samples still sound.
    assert!(out[..FADE / 4].iter().filter(|&&sample| sample != 0).count() > FADE / 8, "it stopped at once");
    let mut after = vec![0_i16; 4_800];
    synth808.render(&mut after);
    assert!(after.iter().all(|&sample| sample == 0), "it still sounds");
    assert_eq!(synth808.sounding(), 0);
    synth808.event(NOTE_ON, key::BASS_DRUM, PLAIN);
    let struck = render(&mut synth808, 0.1);
    let mut fresh = instrument(&Patch::DEFAULT);
    fresh.event(NOTE_ON, key::BASS_DRUM, PLAIN);
    let expected = render(&mut fresh, 0.1);
    // From rest, but for the metal source and the noise, which run on.
    assert!(rms(&struck) > 0.0);
    let difference: Vec<f64> = struck.iter().zip(&expected).map(|(a, b)| a - b).collect();
    assert!(rms(&difference) < 0.01 * rms(&expected), "{} against {}", rms(&difference), rms(&expected));
}

// Verifies the deferral of all sound off (DEC-7774; as synth303's and
// synthD's, the engine's DEFERRED of 16): messages that come during the
// fade are taken, in order, when the sound has gone; a seventeenth ends
// the fade at once and is taken after the sixteen; with nothing sounding
// all sound off takes nothing away and defers nothing.
// synth808.md S808-9.
#[test]
fn dec_7774_messages_during_all_sound_off_are_taken_after_it() {
    let mut synth808 = all_struck();
    let _ = render(&mut synth808, 0.01);
    synth808.event(CONTROL, 120, 0);
    synth808.event(CONTROL, 21, 5);
    synth808.event(NOTE_ON, key::COWBELL, PLAIN);
    synth808.event(CONTROL, 7, 90);
    // Not yet.
    assert_eq!(synth808.patch().knob(byte::BD_TONE), 64);
    assert_eq!(synth808.volume(), 127);
    let mut out = vec![0_i16; SILENT_WITHIN];
    synth808.render(&mut out);
    assert_eq!(synth808.patch().knob(byte::BD_TONE), 5);
    assert_eq!(synth808.volume(), 90);
    assert_eq!(synth808.sounding(), 1, "the cowbell struck during the fade sounds after it");
    // Seventeen messages: the last ends the fade.
    let mut synth808 = all_struck();
    let _ = render(&mut synth808, 0.01);
    synth808.event(CONTROL, 120, 0);
    for value in 0..16 {
        synth808.event(CONTROL, 22, value);
    }
    assert_eq!(synth808.patch().knob(byte::BD_DECAY), 64);
    synth808.event(NOTE_ON, key::SNARE, PLAIN);
    assert_eq!(synth808.patch().knob(byte::BD_DECAY), 15);
    assert_eq!(synth808.sounding(), 1);
    // At rest.
    let mut synth808 = instrument(&Patch::DEFAULT);
    synth808.event(CONTROL, 120, 0);
    synth808.event(CONTROL, 21, 5);
    assert_eq!(synth808.patch().knob(byte::BD_TONE), 5);
}

// Verifies DEC-7774 item 6 and MIDI-84 to MIDI-92: the pedal, reset all
// controllers, all notes off, the mode messages and pitch bend change
// nothing a drum has.
// synth808.md S808-6 and S808-9.
#[test]
fn dec_7774_the_common_layers_messages_change_nothing_a_drum_has() {
    let play = |messages: &[[u8; 3]]| {
        let mut synth808 = instrument(&Patch::DEFAULT);
        synth808.event(NOTE_ON, key::OPEN_HAT, FULL_VELOCITY);
        synth808.event(NOTE_ON, key::LOW_TOM, PLAIN);
        let mut out = render(&mut synth808, 0.02);
        for &[status, data1, data2] in messages {
            synth808.event(status, data1, data2);
        }
        out.extend(render(&mut synth808, 0.1));
        assert_eq!(synth808.ignored_events(), 0);
        out
    };
    let left = play(&[]);
    let messages = [
        [CONTROL, 64, 127],
        [CONTROL, 121, 0],
        [CONTROL, 123, 0],
        [CONTROL, 124, 0],
        [CONTROL, 125, 0],
        [CONTROL, 126, 1],
        [CONTROL, 127, 0],
        [PITCH_BEND, 0, 0],
        [PITCH_BEND, 127, 127],
    ];
    for message in messages {
        assert_eq!(play(&[message]), left, "{message:?}");
    }
}

// Verifies the brief's "every input bounded": data bytes above 127 and
// statuses synth808 does not take are counted and change nothing.
// synth808.md S808-1.
#[test]
fn dec_7774_messages_out_of_range_and_of_no_kind_it_takes_are_counted_and_change_nothing() {
    let mut synth808 = instrument(&Patch::DEFAULT);
    synth808.event(NOTE_ON, 128, PLAIN);
    synth808.event(NOTE_ON, key::BASS_DRUM, 200);
    synth808.event(CONTROL, 20, 128);
    synth808.event(0xa0, key::BASS_DRUM, 10);
    synth808.event(0xd0, 10, 0);
    synth808.event(0xc0, 3, 0);
    synth808.event(0xf0, 0, 0);
    assert_eq!(synth808.ignored_events(), 7);
    assert_eq!(synth808.sounding(), 0);
    assert_eq!(*synth808.patch(), Patch::DEFAULT);
    assert!(render(&mut synth808, 0.02).iter().all(|&sample| sample == 0.0));
}

// --- the meter --------------------------------------------------------------------

// Verifies RULE-28 classes 5 to 7 and RULE-31 as synth808 gives them: the
// meter reads the circuit struck last, in its decay, at a level within 0
// to 255 that an accented hit raises; the count of circuits sounding,
// 0 to 11; idle when the circuit struck last has died away.
// synth808.md S808-22.
#[test]
fn dec_7774_the_meter_follows_the_circuit_struck_last_within_its_ranges() {
    let synth808 = instrument(&Patch::DEFAULT);
    let meter = synth808.meter();
    assert_eq!((meter.stage, meter.level, meter.voices), (MeterStage::Idle, 0, 0));
    let level_after = |velocity: u8| {
        let mut synth808 = instrument(&Patch::DEFAULT);
        synth808.event(NOTE_ON, key::LOW_TOM, velocity);
        let _ = render(&mut synth808, 0.01);
        let meter = synth808.meter();
        assert_eq!((meter.stage, meter.voices), (MeterStage::Decay, 1));
        meter.level
    };
    let (plain, accented) = (level_after(PLAIN), level_after(FULL_VELOCITY));
    assert!(plain > 0 && accented > 2 * plain, "plain {plain}, accented {accented}");
    // Every circuit: eleven voices, the last struck read.
    let mut synth808 = instrument(&Patch::DEFAULT);
    let mut highest = 0;
    for key in key::ALL {
        synth808.event(NOTE_ON, key, FULL_VELOCITY);
        let _ = render(&mut synth808, 0.002);
        highest = highest.max(synth808.meter().level);
    }
    assert_eq!(synth808.meter().voices, 11);
    assert_eq!(synth808.sounding(), 11);
    // The closed hat, struck last of a bass drum and a closed hat, dies
    // first: the meter is then idle with the bass drum still counted.
    let mut synth808 = instrument(&with(byte::BD_DECAY, 127));
    synth808.event(NOTE_ON, key::BASS_DRUM, PLAIN);
    synth808.event(NOTE_ON, key::CLOSED_HAT, PLAIN);
    let _ = render(&mut synth808, 0.01);
    assert_eq!((synth808.meter().stage, synth808.meter().voices), (MeterStage::Decay, 2));
    let mut waited = 0.0;
    while synth808.sounding() == 2 && waited < 2.0 {
        let _ = render(&mut synth808, 0.01);
        waited += 0.01;
    }
    assert_eq!(synth808.sounding(), 1, "the closed hat ends before the long bass drum");
    let meter = synth808.meter();
    assert_eq!((meter.stage, meter.level, meter.voices), (MeterStage::Idle, 0, 1));
    // Every drum comes to rest, the meter with it: the accented cymbal
    // last, after 4.5 s (measured).
    let mut synth808 = all_struck();
    let mut waited = 0.0;
    while synth808.sounding() > 0 && waited < 6.0 {
        let _ = render(&mut synth808, 0.05);
        waited += 0.05;
    }
    assert_eq!(synth808.sounding(), 0, "still sounding after {waited} s");
    let meter = synth808.meter();
    assert_eq!((meter.stage, meter.level, meter.voices), (MeterStage::Idle, 0, 0));
    assert!(highest > 0);
}

// --- the same samples however they are rendered ------------------------------

/// A phrase that touches every part of the instrument: every drum, plain
/// and accented, retriggers, the hat cut, knobs turned under sounding
/// drums, controller 7, all sound off with a hit during its fade.
fn phrase() -> Vec<(usize, [u8; 3])> {
    let at = samples;
    vec![
        (0, [NOTE_ON, key::BASS_DRUM, FULL_VELOCITY]),
        (0, [NOTE_ON, key::OPEN_HAT, PLAIN]),
        (at(0.03), [NOTE_ON, key::SNARE, PLAIN]),
        (at(0.05), [NOTE_ON, key::HAND_CLAP, FULL_VELOCITY]),
        (at(0.07), [NOTE_ON, key::CLOSED_HAT, PLAIN]),
        (at(0.08), [CONTROL, 21, 10]),
        (at(0.09), [NOTE_ON, key::LOW_TOM, PLAIN]),
        (at(0.1), [NOTE_ON, key::LOW_CONGA, FULL_VELOCITY]),
        (at(0.11), [NOTE_ON, key::BASS_DRUM, PLAIN]),
        (at(0.12), [NOTE_ON, key::CYMBAL, FULL_VELOCITY]),
        (at(0.13), [NOTE_ON, key::COWBELL, PLAIN]),
        (at(0.14), [NOTE_ON, key::RIM_SHOT, PLAIN]),
        (at(0.15), [NOTE_ON, key::CLAVES, FULL_VELOCITY]),
        (at(0.16), [NOTE_ON, key::MARACAS, PLAIN]),
        (at(0.17), [NOTE_ON, key::MID_TOM, PLAIN]),
        (at(0.18), [NOTE_ON, key::HIGH_CONGA, FULL_VELOCITY]),
        (at(0.19), [CONTROL, 7, 70]),
        (at(0.2), [CONTROL, 90, 127]),
        (at(0.22), [CONTROL, 120, 0]),
        (at(0.221), [NOTE_ON, key::SNARE, FULL_VELOCITY]),
        (at(0.25), [NOTE_ON, key::OPEN_HAT, FULL_VELOCITY]),
    ]
}

/// The phrase rendered in calls of `cut` samples, events placed between
/// them at their samples.
fn played(cut: usize) -> Vec<i16> {
    let mut synth808 = instrument(&Patch::DEFAULT.with(byte::ACCENT_LEVEL, 90));
    let events = phrase();
    let mut out = vec![0_i16; samples(0.35)];
    let (mut done, mut next) = (0, 0);
    while done < out.len() {
        while next < events.len() && events[next].0 <= done {
            let [status, data1, data2] = events[next].1;
            synth808.event(status, data1, data2);
            next += 1;
        }
        let until = events.get(next).map_or(out.len(), |event| event.0.min(out.len())).min(done.saturating_add(cut));
        synth808.render(&mut out[done..until]);
        done = until;
    }
    out
}

// Verifies the brief's determinism ("two instruments given the same patch
// and messages and rendered in calls of any lengths give the same
// samples"; the Instrument contract, MIDI-5): the phrase gives the same
// samples in calls of 1, 7, 128 and 960 samples as in one call, and two
// instruments give the same.
// synth808.md S808-13.
#[test]
fn dec_7774_the_same_samples_come_however_the_render_calls_are_cut() {
    let whole = played(usize::MAX);
    assert!(whole.iter().any(|&sample| sample != 0));
    for cut in [1, 7, 128, 960] {
        assert_eq!(played(cut), whole, "calls of {cut} samples");
    }
    assert_eq!(played(480), played(480));
}

// Verifies reset (the engine's `reset`): it empties every voice and keeps
// the patch and controller 7.
#[test]
fn dec_7774_reset_keeps_the_patch_and_volume_and_empties_the_voices() {
    let patch = with(byte::BD_TONE, 3).with(byte::CY_DECAY, 99);
    let mut synth808 = instrument(&patch);
    synth808.event(CONTROL, 7, 77);
    synth808.event(NOTE_ON, key::CYMBAL, PLAIN);
    synth808.event(NOTE_ON, 0, PLAIN);
    let _ = render(&mut synth808, 0.05);
    synth808.reset();
    assert_eq!(
        (*synth808.patch(), synth808.volume(), synth808.sounding(), synth808.ignored_events()),
        (patch, 77, 0, 0)
    );
}
