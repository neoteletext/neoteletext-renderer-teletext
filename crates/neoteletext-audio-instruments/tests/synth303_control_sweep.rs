//! synth303's control sweep: every knob and switch of the panel and
//! every message the instrument takes, changed under a sounding note,
//! and the step each makes in the signal (`control_sweep_support.rs`
//! says how it is measured), all sound off among them; and all sound off, which must silence
//! within 1,024 samples without a click (DEC-7018, TODO-7019).

#![cfg(feature = "synth303")]
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::too_many_lines,
    reason = "a test's table of controls, each value within its control's range"
)]

mod control_sweep_support;

use control_sweep_support::{
    AFTER, Allowed, CHANNEL_PRESSURE, CONTROL, Change, Clock, Instrument, KEY_PRESSURE, NOTE_OFF, NOTE_ON, PITCH_BEND,
    PROGRAM, Sound, all_sound_off_leaves_the_pedal, all_sound_off_silences, check, continuous,
    messages_after_all_sound_off_are_taken, on_off, run, sweep, switch, to_crest,
};
use neoteletext_audio_instruments::synth303::patch::CONTROLLERS;
use neoteletext_audio_instruments::synth303::{Patch, Synth303, Waveform};

impl Instrument for Synth303 {
    fn play(&mut self, out: &mut [i16]) {
        self.render(out);
    }
}

/// Something that sets one field of the patch of an instrument.
fn patched(
    set: impl Fn(&mut Patch, i32) + Send + Sync + Clone + 'static,
) -> impl Fn(&mut Synth303, i32) + Send + Sync + Clone {
    move |synth303: &mut Synth303, value: i32| {
        let mut patch = *synth303.patch();
        set(&mut patch, value);
        synth303.set_patch(&patch);
    }
}

/// The sawtooth through a filter half open, with some resonance and
/// envelope, the decay long: every knob has something to change.
fn working() -> Patch {
    Patch { cutoff: 70, resonance: 80, env_mod: 60, decay: 110, accent: 90, ..Patch::DEFAULT }
}

/// The open filter and no resonance: a bright sound, under which the
/// knobs of the filter show the most.
fn bright() -> Patch {
    Patch { cutoff: 127, resonance: 0, env_mod: 0, decay: 127, ..Patch::DEFAULT }
}

/// The square wave, resonant.
fn square() -> Patch {
    Patch { waveform: Waveform::Square, resonance: 110, ..working() }
}

fn sounds() -> Vec<Sound<Synth303>> {
    let held = |name, patch: fn() -> Patch, key: u8, velocity: u8| Sound {
        name,
        make: Box::new(move || {
            let mut synth303 = Synth303::new();
            synth303.set_patch(&patch());
            synth303
        }),
        play: Box::new(move |synth303: &mut Synth303, clock: &mut Clock| {
            synth303.event(NOTE_ON, key, velocity);
            to_crest(synth303, 4 * AFTER, clock)
        }),
    };
    vec![
        held("low bright", bright, 33, 80),
        held("middle", working, 45, 80),
        held("accented", working, 45, 127),
        held("high square", square, 69, 80),
        Sound {
            name: "release",
            make: Box::new(|| {
                let mut synth303 = Synth303::new();
                synth303.set_patch(&working());
                synth303
            }),
            play: Box::new(|synth303: &mut Synth303, clock: &mut Clock| {
                synth303.event(NOTE_ON, 45, 127);
                to_crest(synth303, 4 * AFTER, clock);
                synth303.event(NOTE_OFF, 45, 0);
                to_crest(synth303, AFTER / 2, clock)
            }),
        },
        Sound {
            name: "silence",
            make: Box::new(|| {
                let mut synth303 = Synth303::new();
                synth303.set_patch(&bright());
                synth303
            }),
            play: Box::new(|synth303: &mut Synth303, _clock: &mut Clock| {
                synth303.event(NOTE_ON, 45, 80);
                run(synth303, 2 * AFTER);
                synth303.event(NOTE_OFF, 45, 0);
                run(synth303, 6 * AFTER).last().copied().unwrap_or(0)
            }),
        },
    ]
}

/// Every change there is, from where `synth303` has its controls.
fn changes(synth303: &Synth303) -> Vec<Change<Synth303>> {
    let patch = *synth303.patch();
    let mut all = Vec::new();
    let mut knob = |name: &str, at: u8, set: fn(&mut Patch, i32)| {
        all.extend(continuous(name, (0, 127), at.into(), patched(set)));
    };
    knob("TUNING", patch.tuning, |patch, value| patch.tuning = value as u8);
    knob("CUT OFF FREQ", patch.cutoff, |patch, value| patch.cutoff = value as u8);
    knob("RESONANCE", patch.resonance, |patch, value| patch.resonance = value as u8);
    knob("ENV MOD", patch.env_mod, |patch, value| patch.env_mod = value as u8);
    knob("DECAY", patch.decay, |patch, value| patch.decay = value as u8);
    knob("ACCENT", patch.accent, |patch, value| patch.accent = value as u8);
    knob("VOLUME", patch.volume, |patch, value| patch.volume = value as u8);
    all.extend(switch(
        "WAVEFORM",
        2,
        i32::from(patch.waveform.byte()),
        |position| if position == 0 { "sawtooth".into() } else { "square".into() },
        patched(|patch, value| patch.waveform = if value == 0 { Waveform::Sawtooth } else { Waveform::Square }),
    ));

    // The panel's controllers, as a sequencer turns the knobs.
    let controller =
        |number: u8| move |synth303: &mut Synth303, value: i32| synth303.event(CONTROL, number, value as u8);
    let bytes = patch.to_bytes();
    for (place, &number) in CONTROLLERS.iter().enumerate() {
        if place == 6 {
            continue;
        }
        all.extend(continuous(&format!("controller {number}"), (0, 127), bytes[place].into(), controller(number)));
    }
    all.extend(continuous("volume (7)", (0, 127), 127, controller(7)));
    all.extend(switch("pedal (64)", 2, 0, on_off, |synth303: &mut Synth303, value| {
        synth303.event(CONTROL, 64, if value == 0 { 0 } else { 127 });
    }));
    all.extend(switch("slide switch (65)", 2, 0, on_off, |synth303: &mut Synth303, value| {
        synth303.event(CONTROL, 65, if value == 0 { 0 } else { 127 });
    }));
    all.extend(continuous("pitch bend", (0, 0x3fff), 0x2000, |synth303: &mut Synth303, value: i32| {
        synth303.event(PITCH_BEND, (value & 0x7f) as u8, (value >> 7) as u8);
    }));
    let message = |name: &str, status: u8, data1: u8, data2: u8| {
        Change::new(name, "sent", move |synth303: &mut Synth303| synth303.event(status, data1, data2))
    };
    all.push(message("all sound off (120)", CONTROL, 120, 0));
    all.push(Change::starting("all sound off (120), then a key", "sent", |synth303: &mut Synth303| {
        synth303.event(CONTROL, 120, 0);
        synth303.event(NOTE_ON, 50, 80);
    }));
    all.push(message("reset all controllers (121)", CONTROL, 121, 0));
    all.push(message("all notes off (123)", CONTROL, 123, 0));
    all.push(message("note off", NOTE_OFF, 45, 0));
    let strike = |name: &str, key: u8, velocity: u8| {
        Change::starting(name, "sent", move |synth303: &mut Synth303| synth303.event(NOTE_ON, key, velocity))
    };
    all.push(strike("note on, the key again", 45, 80));
    all.push(strike("note on, a key below", 33, 80));
    all.push(strike("note on, a key above", 57, 80));
    all.push(strike("note on, a key above, accented", 57, 127));
    // What the instrument does not take: nothing may move.
    all.push(message("key pressure (ignored)", KEY_PRESSURE, 45, 127));
    all.push(message("channel pressure (ignored)", CHANNEL_PRESSURE, 127, 0));
    all.push(message("program change (ignored)", PROGRAM, 5, 0));
    all.push(message("controller 1 (ignored)", CONTROL, 1, 127));
    all.push(Change::new("release_all", "called", Synth303::release_all));
    all.push(Change::new("reset", "called", Synth303::reset));
    all
}

#[test]
fn no_control_steps_the_signal() {
    // The WAVEFORM switch changes the filter's input at once, but the
    // input's coupling and the filter take the step out: it is no
    // exception.
    let rows = sweep(&sounds(), &changes);
    check(
        "synth303",
        &rows,
        &[Allowed {
            controls: &["reset"],
            why: "no control: the caller's own cut, which puts the instrument back as new at once",
        }],
    );
}

#[test]
fn all_sound_off_silences_within_1024_samples() {
    all_sound_off_silences(&sounds(), &|synth303: &mut Synth303| synth303.event(CONTROL, 120, 0), 1_024);
}

#[test]
fn all_sound_off_leaves_the_pedal_where_it_is() {
    all_sound_off_leaves_the_pedal(
        &|| {
            let mut synth303 = Synth303::new();
            synth303.set_patch(&bright());
            synth303
        },
        &Synth303::event,
    );
}

#[test]
fn messages_that_come_during_all_sound_off_are_taken_after_it() {
    messages_after_all_sound_off_are_taken(
        &|| {
            let mut synth303 = Synth303::new();
            synth303.set_patch(&bright());
            synth303
        },
        &Synth303::event,
    );
}
