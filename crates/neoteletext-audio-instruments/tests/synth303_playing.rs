//! Playing synth303 as a monophonic MIDI instrument (module
//! `synth303`, "How it is played"): legato slides with the slide's 22 ms
//! lag and no new gate, the slide switch (controller 65), the newest key
//! sounding, the sustain pedal, all notes off, reset all controllers; and
//! the crate's conventions: the same samples however the render calls are
//! cut, and the cost of rendering (DEC-7018, TODO-7019).

// Without the feature there is nothing here to test.
#![cfg(feature = "synth303")]
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "a test"
)]

#[path = "synth303_support.rs"]
mod support;

use std::time::{Duration, Instant};

use neoteletext_audio_instruments::synth303::{Patch, Probe, Synth303};
use support::{
    ACCENTED, CONTROL, NOTE_OFF, NOTE_ON, PITCH_BEND, PLAIN, RATE, instrument, octaves, peak, probes, q28, q30, render,
    samples,
};

/// The slide's time constant, in seconds: the pitch converter's 100 kohm
/// into C35 0.22 uF.
///
/// Source: specification, sections 2 and 8 (Devil Fish manual page 16).
const SLIDE: f64 = 0.022;

/// The probe's pitch in octaves from key 45, the oscillator's tracking
/// error taken out: near key 45 and 57 it is a hundredth of a cent.
fn pitch(probe: &Probe) -> f64 {
    octaves(probe.pitch)
}

#[test]
fn a_key_struck_while_another_is_held_slides_to_it_with_a_22_ms_lag_and_no_new_gate() {
    let mut synth303 = instrument(&Patch { decay: 0, ..Patch::DEFAULT });
    synth303.event(NOTE_ON, 45, PLAIN);
    let before = probes(&mut synth303, 0.05);
    synth303.event(NOTE_ON, 57, PLAIN);
    let after = probes(&mut synth303, 0.2);
    // The pitch: an exponential approach from key 45 to key 57.
    for (seconds, index) in [(SLIDE, samples(SLIDE)), (0.06, samples(0.06)), (0.15, samples(0.15))] {
        let share = pitch(&after[index - 1]) - pitch(&before[before.len() - 1]);
        let wanted = 1.0 - (-seconds / SLIDE).exp();
        println!("{:.0} ms into the slide: {share:.4} of the octave for {wanted:.4}", seconds * 1e3);
        assert!((share - wanted).abs() < 0.01, "{seconds} s: {share}");
    }
    // No new gate: the main envelope keeps falling and the amplifier's
    // gain neither stops nor starts again.
    let last = before[before.len() - 1];
    assert!(after.iter().all(|probe| probe.envelope <= last.envelope), "the envelope started again");
    let gains: Vec<f64> = after.iter().map(|probe| q28(probe.gain)).collect();
    assert!(gains.windows(2).all(|pair| pair[1] <= pair[0] + 1e-9), "the amplifier started again");
    assert!(gains[gains.len() - 1] > 0.8 * q28(last.gain), "the note was cut");
}

#[test]
fn a_slid_key_brings_its_own_accent() {
    // The accent is the new key's (module `synth303::voice`, `keys`): a
    // slid key of velocity 127 is accented, and its envelope then falls
    // in an accent's 174 ms.
    let mut synth303 = instrument(&Patch { decay: 127, accent: 127, ..Patch::DEFAULT });
    synth303.event(NOTE_ON, 45, PLAIN);
    let _ = probes(&mut synth303, 0.01);
    synth303.event(NOTE_ON, 48, ACCENTED);
    let slid = probes(&mut synth303, 0.4);
    assert!(slid.iter().any(|probe| probe.gain > 1 << 28), "the slid key is not accented");
    let level = q30(slid[slid.len() - 1].envelope);
    assert!(level < 0.1, "the envelope falls as a plain note's: {level}");
}

#[test]
fn a_key_struck_after_the_last_is_up_starts_a_new_gate_at_its_pitch() {
    let mut synth303 = instrument(&Patch { decay: 0, ..Patch::DEFAULT });
    synth303.event(NOTE_ON, 45, PLAIN);
    let _ = probes(&mut synth303, 0.05);
    synth303.event(NOTE_OFF, 45, 0);
    let _ = probes(&mut synth303, 0.05);
    synth303.event(NOTE_ON, 57, PLAIN);
    let struck = probes(&mut synth303, 0.01);
    assert!((pitch(&struck[0]) - 1.0).abs() < 1e-4, "no slide: the pitch is there at once");
    // A new gate: the envelope charges again, and the amplifier waits its
    // 4 ms before rising.
    assert!(struck.iter().any(|probe| q30(probe.envelope) > 0.99), "the envelope did not charge again");
    assert_eq!(struck[samples(0.003)].gain, 0);
    assert!(struck[samples(0.008)].gain > 0);
}

#[test]
fn the_slide_switch_controller_65_slides_every_note_from_the_last() {
    let mut synth303 = instrument(&Patch { decay: 0, ..Patch::DEFAULT });
    synth303.event(CONTROL, 65, 127);
    assert!(synth303.slide());
    synth303.event(NOTE_ON, 45, PLAIN);
    let _ = probes(&mut synth303, 0.05);
    synth303.event(NOTE_OFF, 45, 0);
    let _ = probes(&mut synth303, 0.05);
    synth303.event(NOTE_ON, 57, PLAIN);
    let struck = probes(&mut synth303, 0.1);
    let share = pitch(&struck[samples(SLIDE) - 1]);
    assert!((share - (1.0 - (-1.0f64).exp())).abs() < 0.01, "{share}");
    // Each note is still a gate of its own.
    assert!(q30(struck[samples(0.002)].envelope) > 0.9, "the envelope did not start");
    // Off below 64, on from it.
    synth303.event(CONTROL, 65, 63);
    assert!(!synth303.slide());
    synth303.event(CONTROL, 65, 64);
    assert!(synth303.slide());
}

#[test]
fn the_newest_key_sounds_and_a_released_one_hands_back_to_the_one_still_held() {
    let mut synth303 = instrument(&Patch::DEFAULT);
    let settle = |synth303: &mut Synth303| pitch(&probes(synth303, 0.3)[samples(0.3) - 1]);
    synth303.event(NOTE_ON, 45, PLAIN);
    assert!(settle(&mut synth303).abs() < 1e-3);
    synth303.event(NOTE_ON, 52, PLAIN);
    assert!((settle(&mut synth303) - 7.0 / 12.0).abs() < 1e-3);
    synth303.event(NOTE_ON, 57, PLAIN);
    assert!((settle(&mut synth303) - 1.0).abs() < 1e-3);
    // Up goes the newest: back to 52, sliding, with the gate still on.
    synth303.event(NOTE_OFF, 57, 0);
    let back = probes(&mut synth303, 0.3);
    assert!((pitch(&back[back.len() - 1]) - 7.0 / 12.0).abs() < 1e-3);
    assert!(back.iter().all(|probe| probe.gain > 0), "the gate fell");
    // A key that does not sound goes up: nothing moves.
    synth303.event(NOTE_OFF, 45, 0);
    assert!((settle(&mut synth303) - 7.0 / 12.0).abs() < 1e-3);
    synth303.event(NOTE_OFF, 52, 0);
    let _ = probes(&mut synth303, 0.05);
    assert!(!synth303.sounding());
}

#[test]
fn the_sustain_pedal_holds_the_note_until_it_goes_up() {
    let mut synth303 = instrument(&Patch::DEFAULT);
    synth303.event(CONTROL, 64, 127);
    assert!(synth303.pedal());
    synth303.event(NOTE_ON, 45, PLAIN);
    let _ = render(&mut synth303, 0.05);
    synth303.event(NOTE_OFF, 45, 0);
    let held = render(&mut synth303, 0.2);
    assert!(peak(&held[samples(0.15)..]) > 0.01, "the pedal does not hold the note");
    synth303.event(CONTROL, 64, 0);
    let _ = render(&mut synth303, 0.03);
    assert!(!synth303.sounding(), "the note outlives the pedal");
}

#[test]
fn all_notes_off_releases_every_key_but_what_the_pedal_holds() {
    let mut synth303 = instrument(&Patch::DEFAULT);
    synth303.event(NOTE_ON, 45, PLAIN);
    synth303.event(NOTE_ON, 50, PLAIN);
    let _ = render(&mut synth303, 0.05);
    synth303.event(CONTROL, 123, 0);
    let _ = render(&mut synth303, 0.03);
    assert!(!synth303.sounding());
    // The mode messages 124 to 127 are all notes off too (MIDI-89).
    for mode in 124..=127 {
        synth303.event(NOTE_ON, 45, PLAIN);
        let _ = render(&mut synth303, 0.02);
        synth303.event(CONTROL, mode, 0);
        let _ = render(&mut synth303, 0.03);
        assert!(!synth303.sounding(), "controller {mode}");
    }
    // The pedal still holds the note.
    synth303.event(CONTROL, 64, 127);
    synth303.event(NOTE_ON, 45, PLAIN);
    let _ = render(&mut synth303, 0.02);
    synth303.event(CONTROL, 123, 0);
    let _ = render(&mut synth303, 0.1);
    assert!(synth303.sounding());
    synth303.event(CONTROL, 64, 0);
    let _ = render(&mut synth303, 0.03);
    assert!(!synth303.sounding());
}

#[test]
fn reset_all_controllers_centres_the_bend_lifts_the_pedal_and_turns_the_slide_off_and_keeps_the_rest() {
    let mut synth303 = instrument(&Patch { cutoff: 20, ..Patch::DEFAULT });
    synth303.event(PITCH_BEND, 0, 0);
    synth303.event(CONTROL, 64, 127);
    synth303.event(CONTROL, 65, 127);
    synth303.event(CONTROL, 7, 50);
    synth303.event(CONTROL, 121, 0);
    assert_eq!(synth303.pitch_bend(), 0x2000);
    assert!(!synth303.pedal());
    assert!(!synth303.slide());
    assert_eq!(synth303.volume(), 50);
    assert_eq!(synth303.patch().cutoff, 20);
}

#[test]
fn all_sound_off_silences_within_1024_samples_and_the_next_note_plays() {
    // The voice fades over 5.3 ms (256 samples) and empties; the
    // decimators' tail follows. Its smoothness is the control sweep's.
    let mut synth303 = instrument(&Patch { resonance: 127, accent: 127, ..Patch::DEFAULT });
    synth303.event(NOTE_ON, 45, ACCENTED);
    let _ = render(&mut synth303, 0.1);
    synth303.event(CONTROL, 120, 0);
    let mut out = vec![0i16; 1_024];
    synth303.render(&mut out);
    let mut after = vec![0i16; 4_800];
    synth303.render(&mut after);
    assert!(after.iter().all(|&sample| sample == 0), "it still sounds");
    assert!(!synth303.sounding());
    synth303.event(NOTE_ON, 45, PLAIN);
    assert!(peak(&render(&mut synth303, 0.05)) > 0.01);
}

/// A phrase that touches every part of the instrument: slides, accents,
/// the slide switch, the pedal, panel moves, a bend, all sound off and a
/// key after it.
fn phrase() -> Vec<(usize, [u8; 3])> {
    let at = samples;
    vec![
        (0, [NOTE_ON, 33, PLAIN]),
        (at(0.07), [NOTE_OFF, 33, 0]),
        (at(0.125), [NOTE_ON, 45, ACCENTED]),
        (at(0.19), [NOTE_ON, 48, PLAIN]),
        (at(0.2), [NOTE_OFF, 45, 0]),
        (at(0.25), [CONTROL, 74, 100]),
        (at(0.26), [NOTE_OFF, 48, 0]),
        (at(0.3), [CONTROL, 65, 127]),
        (at(0.31), [NOTE_ON, 36, ACCENTED]),
        (at(0.33), [PITCH_BEND, 0, 80]),
        (at(0.35), [CONTROL, 64, 127]),
        (at(0.36), [NOTE_OFF, 36, 0]),
        (at(0.38), [CONTROL, 19, 127]),
        (at(0.4), [CONTROL, 120, 0]),
        (at(0.4), [NOTE_ON, 40, ACCENTED]),
        (at(0.45), [CONTROL, 71, 10]),
        (at(0.5), [CONTROL, 64, 0]),
    ]
}

/// The phrase rendered in calls of `cut` samples, events placed between
/// them at their samples.
fn played(cut: usize) -> Vec<i16> {
    let mut synth303 = instrument(&Patch { resonance: 100, env_mod: 90, accent: 110, ..Patch::DEFAULT });
    let events = phrase();
    let mut out = vec![0i16; samples(0.7)];
    let mut done = 0;
    let mut next = 0;
    while done < out.len() {
        while next < events.len() && events[next].0 <= done {
            let [status, data1, data2] = events[next].1;
            synth303.event(status, data1, data2);
            next += 1;
        }
        let until = events.get(next).map_or(out.len(), |event| event.0.min(out.len())).min(done.saturating_add(cut));
        synth303.render(&mut out[done..until]);
        done = until;
    }
    out
}

#[test]
fn the_same_samples_come_however_the_render_calls_are_cut() {
    let whole = played(usize::MAX);
    assert!(whole.iter().any(|&sample| sample != 0));
    for cut in [1, 7, 128, 960] {
        assert_eq!(played(cut), whole, "calls of {cut} samples");
    }
    // And two instruments given the same give the same.
    assert_eq!(played(480), played(480));
}

#[test]
fn reset_keeps_the_patch_and_empties_the_voice() {
    let patch = Patch { cutoff: 3, resonance: 99, ..Patch::DEFAULT };
    let mut synth303 = instrument(&patch);
    synth303.event(NOTE_ON, 45, PLAIN);
    synth303.event(PITCH_BEND, 0, 0);
    let _ = render(&mut synth303, 0.05);
    synth303.reset();
    assert_eq!(*synth303.patch(), patch);
    assert!(!synth303.sounding());
    assert_eq!(synth303.pitch_bend(), 0x2000);
    // As a new instrument with the patch.
    let mut fresh = instrument(&patch);
    synth303.event(NOTE_ON, 50, PLAIN);
    fresh.event(NOTE_ON, 50, PLAIN);
    assert_eq!(render(&mut synth303, 0.1), render(&mut fresh, 0.1));
}

#[test]
fn messages_out_of_range_and_of_no_kind_it_takes_are_counted_and_change_nothing() {
    let mut synth303 = instrument(&Patch::DEFAULT);
    synth303.event(NOTE_ON, 128, PLAIN);
    synth303.event(NOTE_ON, 45, 200);
    synth303.event(0xa0, 45, 10);
    synth303.event(0xd0, 10, 0);
    synth303.event(0xc0, 3, 0);
    assert_eq!(synth303.ignored_events(), 5);
    assert!(!synth303.sounding());
    assert!(render(&mut synth303, 0.02).iter().all(|&sample| sample == 0.0));
}

/// The samples of one block of a local sound, and the device buffers
/// measured, as `local_render_cost.rs` takes them (RULE-62, RULE-64).
const BLOCK: usize = 128;
const BUFFERS: [usize; 3] = [128, 256, 480];

#[test]
#[cfg_attr(
    any(debug_assertions, all(target_os = "linux", not(target_arch = "x86_64"))),
    ignore = "it measures a release build run natively: run it with --release on the machine itself; the full gate runs the Arm and RISC-V Linux targets' tests under qemu-user (scripts/build-targets.sh), whose wall time measures the emulator"
)]
fn a_held_note_renders_well_within_the_buffers_time() {
    // synth303 is one voice; it is held, accented, with the filter's
    // resonance and envelope at work, and rendered in blocks of 128.
    let mut synth303 = instrument(&Patch { resonance: 120, env_mod: 100, decay: 127, accent: 127, ..Patch::DEFAULT });
    synth303.event(NOTE_ON, 36, ACCENTED);
    println!("frames  buffer(us)  mean(us)  longest(us)  mean share");
    for frames in BUFFERS {
        let mut buffer = vec![0i16; frames];
        let (mut total, mut longest) = (Duration::ZERO, Duration::ZERO);
        for round in 0..700 {
            let began = Instant::now();
            for block in buffer.chunks_mut(BLOCK) {
                synth303.render(block);
            }
            std::hint::black_box(&buffer);
            let took = began.elapsed();
            if round >= 200 {
                total += took;
                longest = longest.max(took);
            }
        }
        let mean = total / 500;
        let time = Duration::from_micros(frames as u64 * 1_000_000 / RATE as u64);
        println!(
            "{frames:6}  {:10}  {:8.1}  {:11.1}  {:5.1} %",
            time.as_micros(),
            mean.as_secs_f64() * 1e6,
            longest.as_secs_f64() * 1e6,
            mean.as_secs_f64() / time.as_secs_f64() * 100.0
        );
        assert!(mean < time / 4, "{frames} frames took {mean:?} of {time:?}");
    }
}
