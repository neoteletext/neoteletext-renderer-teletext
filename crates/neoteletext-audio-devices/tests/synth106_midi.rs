//! synth106 and synth60 as a player plays them, through
//! `synth106::midi::Midi` (`neoteletext-common/docs/audio/synth106-synth60.md`,
//! "S106-n"): what each message does to the sound.

// Without the feature there is nothing here to test.
#![cfg(feature = "synth106")]
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "a test"
)]

#[path = "synth106_support.rs"]
mod support;

use neoteletext_audio_devices::midi::{Banks, ChannelMessage, Instrument, Message, Outcome, status};
use neoteletext_audio_devices::synth106::interface::{self, MOST_PATCH_BYTES, arpeggio as arp, panel};
use neoteletext_audio_devices::synth106::midi::Midi;
use neoteletext_audio_devices::synth106::{Model, Patch, Slider, synth106};
use support::{MODELS, cents, flat, pitch, samples, square};

/// A bank of one patch, program 0, of `model`.
fn bank(model: Model, patch: &Patch) -> Vec<u8> {
    let mut bytes = [0; MOST_PATCH_BYTES];
    let length = interface::pack_patch(model, patch, 0, 0, &mut bytes);
    bytes[..length].to_vec()
}

/// An instrument started on a bank whose program 0 is `patch`.
fn started(model: Model, image: &[u8]) -> Midi {
    let mut midi = Midi::new(synth106::new(model));
    assert_eq!(midi.start(&Banks::new(&[image])), Outcome::Applied);
    midi
}

fn channel(kind: u8, channel: u8, data1: u8, data2: u8) -> Message<'static> {
    Message::Channel(ChannelMessage::new(kind, channel, data1, data2))
}

fn note_on(key: u8, velocity: u8) -> Message<'static> {
    channel(status::NOTE_ON, 0, key, velocity)
}

fn cc(number: u8, value: u8) -> Message<'static> {
    channel(status::CONTROL_CHANGE, 0, number, value)
}

/// Renders `count` samples.
fn render(midi: &mut Midi, count: usize) -> Vec<i16> {
    let mut out = vec![0; count];
    midi.render(&mut out);
    out
}

/// Plays `score`, each entry a sample to render up to and the messages
/// given there, then renders to `total` samples.
fn play(model: Model, patch: &Patch, score: &[(usize, Vec<Message<'_>>)], total: usize) -> Vec<i16> {
    let image = bank(model, patch);
    let banks = Banks::new(&[&image]);
    let mut midi = started(model, &image);
    let mut out = Vec::new();
    for (at, messages) in score {
        out.extend(render(&mut midi, at - out.len()));
        for message in messages {
            midi.midi(message, &banks);
        }
    }
    out.extend(render(&mut midi, total - out.len()));
    out
}

fn as_float(signal: &[i16]) -> Vec<f64> {
    signal.iter().map(|&sample| f64::from(sample) / 32_768.0).collect()
}

/// A tenth of a second, in samples.
const TENTH: usize = 4_800;

// Verifies S106-3: the velocity does not change the sound.
#[test]
fn s106_3_velocity_changes_nothing() {
    for model in MODELS {
        let patch = flat(model, square());
        let run = |velocity| play(model, &patch, &[(0, vec![note_on(60, velocity)])], 3 * TENTH);
        let one = run(1);
        assert!(one.iter().any(|&sample| sample != 0));
        assert_eq!(one, run(64), "{model:?}");
        assert_eq!(one, run(127), "{model:?}");
    }
}

// Verifies S106-4 and MIDI-88: a note on of velocity 0 and note offs of
// release velocity 0 and 127 release alike.
#[test]
fn s106_4_note_off_in_every_form() {
    for model in MODELS {
        let patch = flat(model, square()).with(Slider::Release, 60);
        let run =
            |off: Message<'static>| play(model, &patch, &[(0, vec![note_on(60, 100)]), (TENTH, vec![off])], 5 * TENTH);
        let zero = run(note_on(60, 0));
        assert_eq!(zero, run(channel(status::NOTE_OFF, 0, 60, 0)), "{model:?}");
        assert_eq!(zero, run(channel(status::NOTE_OFF, 0, 60, 127)), "{model:?}");
    }
}

// Verifies S106-2: one score on each channel, and spread over all
// sixteen, gives the same samples.
#[test]
fn s106_2_all_channels_are_one_instrument() {
    for model in MODELS {
        let patch = flat(model, square());
        let score = |on: &dyn Fn(usize) -> u8| -> Vec<(usize, Vec<Message<'static>>)> {
            let messages = [
                (status::CONTROL_CHANGE, 101, 0),
                (status::CONTROL_CHANGE, 100, 0),
                (status::CONTROL_CHANGE, 6, 5),
                (status::NOTE_ON, 60, 100),
                (status::PITCH_BEND, 0, 80),
                (status::CONTROL_CHANGE, 64, 127),
                (status::NOTE_OFF, 60, 0),
                (status::CONTROL_CHANGE, panel::VCF_FREQUENCY, 40),
                (status::CONTROL_CHANGE, 64, 0),
            ];
            messages
                .iter()
                .enumerate()
                .map(|(index, &(kind, first, second))| (index * 960, vec![channel(kind, on(index), first, second)]))
                .collect()
        };
        let total = 12 * 960;
        let first = play(model, &patch, &score(&|_| 0), total);
        for one in 1..16u8 {
            assert_eq!(play(model, &patch, &score(&|_| one), total), first, "{model:?}: channel {one}");
        }
        assert_eq!(play(model, &patch, &score(&|index| (index * 7 % 16) as u8), total), first, "{model:?}: spread");
    }
}

// Verifies S106-5: keys outside 24 to 108 sound folded by whole octaves,
// and a key is known by the key received.
#[test]
fn s106_5_keys_outside_the_range_sound_folded_by_octaves() {
    let patch = flat(Model::synth106, square());
    let alone = |key| play(Model::synth106, &patch, &[(0, vec![note_on(key, 100)])], 2 * TENTH);
    for (key, sounds) in
        [(0, 24), (11, 35), (12, 24), (23, 35), (24, 24), (108, 108), (109, 97), (120, 108), (127, 103)]
    {
        assert_eq!(alone(key), alone(sounds), "key {key} sounds as {sounds}");
    }
    for model in MODELS {
        let image = bank(model, &flat(model, square()));
        let banks = Banks::new(&[&image]);
        let mut midi = started(model, &image);
        midi.midi(&note_on(24, 100), &banks);
        midi.midi(&note_on(12, 100), &banks);
        render(&mut midi, TENTH);
        assert_eq!(midi.engine().sounding_voices(), 2);
        midi.midi(&channel(status::NOTE_OFF, 0, 12, 0), &banks);
        render(&mut midi, 2 * TENTH);
        assert_eq!(midi.engine().sounding_voices(), 1, "{model:?}: key 12's note off released key 24");
    }
}

// Verifies S106-6: a note whose note off comes 1 ms after its note on
// sounds.
#[test]
fn s106_6_a_short_note_sounds() {
    for model in MODELS {
        let patch = flat(model, square()).with(Slider::Release, 40);
        let out = play(model, &patch, &[(0, vec![note_on(60, 100)]), (48, vec![note_on(60, 0)])], 2 * TENTH);
        assert!(out.iter().any(|&sample| sample.unsigned_abs() > 300), "{model:?}");
    }
}

/// The pitch of key 69 held under `messages`, given before it.
fn bent_pitch(model: Model, messages: Vec<Message<'static>>) -> f64 {
    let mut score = vec![(0, messages)];
    score.push((0, vec![note_on(69, 100)]));
    let out = play(model, &flat(model, square()), &score, samples(1.0));
    pitch(&as_float(&out)[samples(0.2)..])
}

// Verifies S106-7 and S106-26: the bend uses all 14 bits of its range,
// which controller 87 and registered parameter 0 set, at most twelve
// semitones. synth106's divider puts a bend within a cent or so.
#[test]
fn s106_7_and_s106_26_the_bend_and_its_range() {
    for model in MODELS {
        let centre = bent_pitch(model, vec![]);
        let bend = |low, high, range: Vec<Message<'static>>| {
            let mut messages = range;
            messages.push(channel(status::PITCH_BEND, 0, low, high));
            cents(centre, bent_pitch(model, messages))
        };
        for ((low, high), expected) in [((0, 0), -200.0), ((0, 64), 0.0), ((0, 96), 100.0), ((127, 127), 199.975_6)] {
            let found = bend(low, high, vec![]);
            assert!((found - expected).abs() < 1.5, "{model:?} ({low}, {high}): {found} cents");
        }
        let rpn = |semitones| vec![cc(101, 0), cc(100, 0), cc(6, semitones)];
        for (range, expected) in [(rpn(1), 100.0), (rpn(7), 700.0), (rpn(24), 1_200.0), (vec![cc(87, 30)], 300.0)] {
            let found = bend(127, 127, range);
            let mut wanted: f64 = expected * 8_191.0 / 8_192.0;
            if model == Model::synth60 {
                // synth60's bend moves its master oscillator, which the
                // service notes bound at 3.5 MHz from its 1.894 MHz at rest
                // (page 14, "Master Oscillators": "from 1MHz to 3.5MHz"):
                // 1,063 cents up, short of the twelve semitones S106-26
                // allows. The engine keeps the bound; the departure is
                // reported for the owner.
                wanted = wanted.min(1_200.0 * (3.5e6_f64 / (4_305.0 * 440.0)).log2());
            }
            assert!((found - wanted).abs() < 2.0, "{model:?}: {found} cents for {wanted}");
        }
    }
}

// Verifies S106-20: a patch message and a note at one tick, in either
// order, give the note the new patch: the panel moves the voices that
// sound at once (S106-13, "at that instant"), so the order at one tick is
// not heard; a note a block before the message began with the old patch.
#[test]
fn s106_20_a_patch_message_takes_effect_in_the_blocks_order() {
    for model in MODELS {
        let old = flat(model, square());
        let new = old.with(Slider::VcfFrequency, 40);
        let mut message = [0; MOST_PATCH_BYTES];
        interface::pack_patch(model, &new, 0, 0, &mut message);
        let exclusive = Message::SystemExclusive(&message[1..interface::PATCH_MESSAGE_BYTES]);
        let before = play(model, &old, &[(0, vec![exclusive, note_on(60, 100)])], 2 * TENTH);
        let reference = play(model, &new, &[(0, vec![note_on(60, 100)])], 2 * TENTH);
        assert_eq!(before, reference, "{model:?}: the note has the new patch");
        let after = play(model, &old, &[(0, vec![note_on(60, 100), exclusive])], 2 * TENTH);
        assert_eq!(after, reference, "{model:?}");
        let earlier = play(model, &old, &[(0, vec![note_on(60, 100)]), (960, vec![exclusive])], 2 * TENTH);
        let alone = play(model, &old, &[(0, vec![note_on(60, 100)])], 2 * TENTH);
        assert_eq!(earlier[..960], alone[..960], "{model:?}: the old patch until the message");
        assert_ne!(earlier[960..], alone[960..], "{model:?}: the new patch from the message");
    }
}

// Verifies S106-29 item 1 (MIDI-86): all sound off brings every voice to
// rest within 1,024 samples, held, sustained and releasing alike.
#[test]
fn s106_29_all_sound_off_within_1024_samples() {
    for model in MODELS {
        let mut patch = flat(model, square()).with(Slider::Release, 127);
        patch.vca_gate = false;
        let image = bank(model, &patch);
        let banks = Banks::new(&[&image]);
        let mut midi = started(model, &image);
        midi.midi(&note_on(60, 100), &banks);
        midi.midi(&note_on(64, 100), &banks);
        midi.midi(&cc(64, 127), &banks);
        midi.midi(&note_on(67, 100), &banks);
        render(&mut midi, TENTH);
        midi.midi(&channel(status::NOTE_OFF, 0, 64, 0), &banks);
        midi.midi(&cc(64, 0), &banks);
        render(&mut midi, 100);
        assert_eq!(midi.engine().sounding_voices(), 3);
        midi.midi(&cc(120, 0), &banks);
        render(&mut midi, 1_024);
        assert_eq!(midi.engine().sounding_voices(), 0, "{model:?}");
    }
}

// Verifies S106-35: controller 86 is counted at every value and changes
// nothing.
#[test]
fn s106_35_the_assignment_controller_is_counted() {
    for model in MODELS {
        let patch = flat(model, square());
        let image = bank(model, &patch);
        let banks = Banks::new(&[&image]);
        let mut midi = started(model, &image);
        for value in 0..=127 {
            assert_eq!(midi.midi(&cc(panel::ASSIGN_MODE, value), &banks), Outcome::PassedOver);
        }
        midi.midi(&note_on(60, 100), &banks);
        let plain = play(model, &patch, &[(0, vec![note_on(60, 100)])], TENTH);
        assert_eq!(render(&mut midi, TENTH), plain, "{model:?}");
    }
}

// Verifies S106-40 and MIDI-102: a lost block releases every note and
// lifts hold; the panel stays.
#[test]
fn s106_40_a_lost_block_releases_every_note() {
    for model in MODELS {
        let image = bank(model, &flat(model, square()));
        let banks = Banks::new(&[&image]);
        let mut midi = started(model, &image);
        midi.midi(&cc(panel::VCF_FREQUENCY, 50), &banks);
        midi.midi(&cc(64, 127), &banks);
        midi.midi(&note_on(60, 100), &banks);
        render(&mut midi, TENTH);
        let panel = *midi.panel();
        midi.lost();
        render(&mut midi, 2 * TENTH);
        assert_eq!(midi.engine().sounding_voices(), 0, "{model:?}");
        assert!(!midi.tracker().common().channel(0).sustain);
        assert_eq!(*midi.panel(), panel);
    }
}

/// The canonical value of position `at` of a switch of `positions`
/// (S106-24).
fn band(at: u8, positions: u8) -> u8 {
    interface::canonical(at, positions)
}

/// The keys the arpeggio plays in its first `steps` steps on its own
/// clock, read at each instant it names.
fn arpeggiated(midi: &mut Midi, steps: usize) -> Vec<u8> {
    let mut keys: Vec<u8> = midi.arpeggiator().sounding().into_iter().collect();
    while keys.len() < steps {
        let wait = midi.arpeggiator().until().expect("the arpeggio is running");
        let before = midi.arpeggiator().sounding();
        render(midi, wait as usize);
        if let Some(key) = midi.arpeggiator().sounding()
            && before.is_none()
        {
            keys.push(key);
        }
    }
    keys
}

// Verifies DEC-7904 item 11 on synth60: controllers 102 to 105 set the
// arpeggio, which plays the keys held in the order of their pitch, in
// each mode and range of the figure in the Juno-60 owner's manual (printed
// page 19), at its own rate.
#[test]
fn synth60_arpeggio_plays_each_mode_and_range() {
    let image = bank(Model::synth60, &flat(Model::synth60, square()));
    let banks = Banks::new(&[&image]);
    let (c, e, g) = (60, 64, 67);
    let cases: [(u8, u8, Vec<u8>); 6] = [
        (0, 1, vec![c, e, g, c, e, g]),
        (0, 2, vec![c, e, g, c + 12, e + 12, g + 12, c]),
        (1, 1, vec![c, e, g, e, c, e, g, e]),
        (1, 3, vec![c, e, g, c + 12, e + 12, g + 12, c + 24, e + 24, g + 24, e + 24, c + 24, g + 12]),
        (2, 1, vec![g, e, c, g, e, c]),
        (2, 3, vec![g + 24, e + 24, c + 24, g + 12, e + 12, c + 12, g, e, c, g + 24]),
    ];
    for (mode, octaves, wanted) in cases {
        let mut midi = started(Model::synth60, &image);
        for message in
            [cc(arp::MODE, band(mode, 3)), cc(arp::RANGE, band(octaves - 1, 3)), cc(arp::RATE, 127), cc(arp::ON, 127)]
        {
            assert_eq!(midi.midi(&message, &banks), Outcome::Applied);
        }
        for key in [g, c, e] {
            midi.midi(&note_on(key, 100), &banks);
        }
        assert_eq!(arpeggiated(&mut midi, wanted.len()), wanted, "mode {mode}, range {octaves}");
    }
}

// Verifies that the arpeggio's keys reach the voices: at the slowest
// rate, each step sounds its key's pitch for half a step and then
// nothing, and its rate is the RATE knob's 1.5 Hz.
#[test]
fn synth60_arpeggio_sounds_its_keys_at_its_rate() {
    let patch = flat(Model::synth60, square());
    let image = bank(Model::synth60, &patch);
    let banks = Banks::new(&[&image]);
    let mut midi = started(Model::synth60, &image);
    midi.midi(&cc(arp::RATE, 0), &banks);
    midi.midi(&cc(arp::ON, 127), &banks);
    midi.midi(&note_on(64, 100), &banks);
    midi.midi(&note_on(60, 100), &banks);
    // 1.5 steps a second: 32,000 samples a step.
    let step = samples(1.0 / 1.5);
    let out = as_float(&render(&mut midi, 2 * step));
    let plain = |key| pitch(&as_float(&play(Model::synth60, &patch, &[(0, vec![note_on(key, 100)])], step))[TENTH..]);
    let first = pitch(&out[TENTH..step / 2]);
    let second = pitch(&out[step + TENTH..step + step / 2]);
    assert!(cents(first, plain(60)).abs() < 5.0, "{first}");
    assert!(cents(second, plain(64)).abs() < 5.0, "{second}");
    assert_eq!(midi.arpeggiator().sounding(), Some(60), "the third step, C again, begins at 64,000");
}

// Verifies the arpeggio on the timing clock: controller 106 at its last
// band steps it each sixteenth note, 6 clocks of the 24 a quarter note
// (MIDI 1.0 4.2, printed page 30); stop lets its key go and halts, and
// start begins the sequence again.
#[test]
fn synth60_arpeggio_follows_the_timing_clock() {
    let image = bank(Model::synth60, &flat(Model::synth60, square()));
    let banks = Banks::new(&[&image]);
    let mut midi = started(Model::synth60, &image);
    midi.midi(&cc(arp::CLOCK, band(3, 4)), &banks);
    midi.midi(&cc(arp::ON, 127), &banks);
    midi.midi(&note_on(64, 100), &banks);
    midi.midi(&note_on(60, 100), &banks);
    assert_eq!(midi.arpeggiator().until(), None, "the RATE knob is idle");
    let mut heard = Vec::new();
    for _ in 0..24 {
        assert_eq!(midi.midi(&Message::RealTime(status::TIMING_CLOCK), &banks), Outcome::Applied);
        render(&mut midi, 100);
        heard.push(midi.arpeggiator().sounding());
    }
    let expected: Vec<Option<u8>> =
        [60, 64, 60, 64].iter().flat_map(|&key| [Some(key), Some(key), Some(key), None, None, None]).collect();
    assert_eq!(heard, expected);
    midi.midi(&Message::RealTime(status::TIMING_CLOCK), &banks);
    assert_eq!(midi.midi(&Message::RealTime(status::STOP), &banks), Outcome::Applied);
    assert_eq!(midi.arpeggiator().sounding(), None);
    midi.midi(&Message::RealTime(status::TIMING_CLOCK), &banks);
    assert_eq!(midi.arpeggiator().sounding(), None);
    midi.midi(&Message::RealTime(status::START), &banks);
    midi.midi(&Message::RealTime(status::TIMING_CLOCK), &banks);
    assert_eq!(midi.arpeggiator().sounding(), Some(60));
}

// Verifies the hold with the arpeggio: the pedal keeps it playing after
// the keys are released (Juno-60 manual, printed page 20), and the voices
// are not held; turned off, the arpeggio gives the keys under the fingers
// back to the voices.
#[test]
fn synth60_arpeggio_hold_and_turning_off() {
    let image = bank(Model::synth60, &flat(Model::synth60, square()));
    let banks = Banks::new(&[&image]);
    let mut midi = started(Model::synth60, &image);
    midi.midi(&cc(arp::RATE, 127), &banks);
    midi.midi(&cc(arp::ON, 127), &banks);
    midi.midi(&cc(64, 127), &banks);
    midi.midi(&note_on(60, 100), &banks);
    midi.midi(&note_on(64, 100), &banks);
    midi.midi(&note_on(60, 0), &banks);
    midi.midi(&note_on(64, 0), &banks);
    assert_eq!(arpeggiated(&mut midi, 4), [60, 64, 60, 64]);
    midi.midi(&cc(64, 0), &banks);
    assert_eq!(midi.arpeggiator().until(), None);
    midi.midi(&note_on(67, 100), &banks);
    midi.midi(&cc(arp::ON, 0), &banks);
    assert_eq!(midi.arpeggiator().sounding(), None);
    render(&mut midi, TENTH);
    assert_eq!(midi.engine().sounding_voices(), 1, "the finger's key, back with the voices");
}

// Verifies that the arpeggio off changes nothing: its controllers but
// ON, and every timing message, leave the samples as they were; on
// synth106, which has no arpeggio, every one of its controllers is
// counted as ignored, ON among them, and changes nothing (S106-30).
#[test]
fn the_arpeggio_off_changes_nothing() {
    for model in MODELS {
        let patch = flat(model, square());
        let notes = [(0, vec![note_on(60, 100), note_on(64, 100)]), (2 * TENTH, vec![note_on(60, 0)])];
        let plain = play(model, &patch, &notes, 5 * TENTH);
        let mut controls = vec![cc(arp::MODE, 127), cc(arp::RANGE, 127), cc(arp::RATE, 127), cc(arp::CLOCK, 127)];
        if model == Model::synth106 {
            controls.push(cc(arp::ON, 127));
        }
        let timing = [status::START, status::TIMING_CLOCK, status::CONTINUE, status::STOP, status::TIMING_CLOCK]
            .map(Message::RealTime);
        let mut score = vec![(0, controls.clone())];
        score.extend(notes.iter().cloned());
        score.push((3 * TENTH, timing.to_vec()));
        assert_eq!(play(model, &patch, &score, 5 * TENTH), plain, "{model:?}");
        if model == Model::synth106 {
            let image = bank(model, &patch);
            let banks = Banks::new(&[&image]);
            let mut midi = started(model, &image);
            for message in controls.iter().chain(&timing) {
                assert_eq!(midi.midi(message, &banks), Outcome::PassedOver, "{message:?}");
            }
        }
    }
}

// Verifies synth106's portamento (DEC-7904 item 11; Juno-106 manual,
// printed page 23): with controller 65 on and controller 5 at its top, a
// voice's pitch glides from its last key to its new one at a steady rate,
// an octave in 3 s by the own law (`law::portamento_step`), and stays
// there; and a voice that has had no key starts at its own.
#[test]
fn synth106_portamento_glides_at_its_law() {
    let model = Model::synth106;
    let patch = flat(model, square());
    let (from, to) = (57, 69);
    // The six voices take A3 and the five keys above it, the first voice
    // A3; let go, then A4 at 0.5 s, which goes to the first voice again
    // (S106-34).
    let mut score: Vec<(usize, Vec<Message<'static>>)> =
        vec![(0, vec![cc(panel::PORTAMENTO_SWITCH, 127), cc(panel::PORTAMENTO_TIME, 127)])];
    score.push((1, (from..from + 6).map(|key| note_on(key, 100)).collect()));
    score.push((TENTH, (from..from + 6).map(|key| note_on(key, 0)).collect()));
    let start = samples(0.5);
    score.push((start, vec![note_on(to, 100)]));
    let out = as_float(&play(model, &patch, &score, start + samples(3.5)));
    let reference = pitch(&as_float(&play(model, &patch, &[(0, vec![note_on(from, 100)])], samples(0.5)))[TENTH..]);
    let window = samples(0.05);
    let heard = |seconds: f64| {
        let at = start + samples(seconds);
        cents(reference, pitch(&out[at - window / 2..at + window / 2]))
    };
    for (seconds, wanted) in [(0.75, 300.0), (1.5, 600.0), (2.25, 900.0), (3.3, 1_200.0)] {
        let found = heard(seconds);
        assert!((found - wanted).abs() < 15.0, "at {seconds} s: {found} cents, {wanted} wanted");
    }
    // A fresh instrument's first key does not glide.
    let first = as_float(&play(
        model,
        &patch,
        &[(0, vec![cc(panel::PORTAMENTO_SWITCH, 127), cc(panel::PORTAMENTO_TIME, 127), note_on(to, 100)])],
        samples(0.3),
    ));
    assert!((cents(reference, pitch(&first[TENTH..])) - 1_200.0).abs() < 5.0);
}

// Verifies that the portamento off changes nothing: its knob moved with
// the switch off, or the switch on with the knob at 0, renders as no
// portamento; and synth60, which has none, counts both controllers.
#[test]
fn the_portamento_off_changes_nothing() {
    for model in MODELS {
        let patch = flat(model, square());
        let notes = |extra: Vec<Message<'static>>| -> Vec<(usize, Vec<Message<'static>>)> {
            let mut score = vec![(0, extra)];
            for (index, key) in [57u8, 64, 69, 60, 72, 48, 55, 67].into_iter().enumerate() {
                score.push((index * 2_000 + 1, vec![note_on(key, 100)]));
                score.push((index * 2_000 + 1_500, vec![note_on(key, 0)]));
            }
            score
        };
        let plain = play(model, &patch, &notes(vec![]), 4 * TENTH);
        let knob = notes(vec![cc(panel::PORTAMENTO_TIME, 127)]);
        assert_eq!(play(model, &patch, &knob, 4 * TENTH), plain, "{model:?}");
        let switch = notes(vec![cc(panel::PORTAMENTO_SWITCH, 127), cc(panel::PORTAMENTO_TIME, 0)]);
        assert_eq!(play(model, &patch, &switch, 4 * TENTH), plain, "{model:?}");
        let image = bank(model, &patch);
        let banks = Banks::new(&[&image]);
        let mut midi = started(model, &image);
        let wanted = if model == Model::synth60 { Outcome::PassedOver } else { Outcome::Applied };
        assert_eq!(midi.midi(&cc(panel::PORTAMENTO_SWITCH, 127), &banks), wanted);
        assert_eq!(midi.midi(&cc(panel::PORTAMENTO_TIME, 127), &banks), wanted);
        if model == Model::synth60 {
            let glided = notes(vec![cc(panel::PORTAMENTO_SWITCH, 127), cc(panel::PORTAMENTO_TIME, 127)]);
            assert_eq!(play(model, &patch, &glided, 4 * TENTH), plain);
        }
    }
}

// Verifies S106-29 item 2 and S106-41: controller 121 sets synth106's
// portamento switch off, as MIDI-84 item 2 requires of a family that
// takes controller 65 as the portamento switch, and leaves its knob, so
// that the notes after it do not glide; on synth60 it leaves the five
// arpeggio controllers (S106-42).
#[test]
fn s106_29_reset_all_controllers_sets_the_portamento_switch_off_and_leaves_the_knob() {
    let model = Model::synth106;
    let patch = flat(model, square());
    let image = bank(model, &patch);
    let banks = Banks::new(&[&image]);
    let mut midi = started(model, &image);
    for message in [cc(panel::PORTAMENTO_SWITCH, 127), cc(panel::PORTAMENTO_TIME, 64), cc(121, 0)] {
        assert_eq!(midi.midi(&message, &banks), Outcome::Applied);
    }
    let portamento = midi.tracker().live().portamento;
    assert!(!portamento.on, "the switch off");
    assert_eq!(portamento.time, 64, "the knob as it stood");
    assert_eq!(midi.engine().portamento(), (false, 64));
    // Heard: the keys after it are each at their own pitch at once, as
    // with the knob moved and the switch never on.
    let notes = |extra: Vec<Message<'static>>| -> Vec<(usize, Vec<Message<'static>>)> {
        let mut score = vec![(0, extra)];
        for (index, key) in [57u8, 69, 60, 72, 48, 67].into_iter().enumerate() {
            score.push((index * 2_000 + 1, vec![note_on(key, 100)]));
            score.push((index * 2_000 + 1_500, vec![note_on(key, 0)]));
        }
        score
    };
    let plain = play(model, &patch, &notes(vec![cc(panel::PORTAMENTO_TIME, 127)]), 3 * TENTH);
    let reset = notes(vec![cc(panel::PORTAMENTO_SWITCH, 127), cc(panel::PORTAMENTO_TIME, 127), cc(121, 0)]);
    assert_eq!(play(model, &patch, &reset, 3 * TENTH), plain);
    // synth60's arpeggio stays as its controllers set it.
    let image = bank(Model::synth60, &flat(Model::synth60, square()));
    let banks = Banks::new(&[&image]);
    let mut midi = started(Model::synth60, &image);
    for message in [
        cc(arp::MODE, band(2, 3)),
        cc(arp::RANGE, band(1, 3)),
        cc(arp::RATE, 99),
        cc(arp::CLOCK, band(2, 4)),
        cc(arp::ON, 127),
    ] {
        assert_eq!(midi.midi(&message, &banks), Outcome::Applied);
    }
    let before = midi.tracker().live().arpeggio;
    assert_eq!(midi.midi(&cc(121, 0), &banks), Outcome::Applied);
    assert_eq!(midi.tracker().live().arpeggio, before);
    assert!(midi.arpeggiator().on());
}

// Verifies S106-42's last item, as `neoteletext-common/docs/audio/synth8.md`
// S8-33 item 6 has it: on the arpeggio's own clock start, continue (which
// synth60 takes as start) and stop change nothing that is heard, wherever they
// fall in a step, and the timing clock steps nothing there.
#[test]
fn synth60_start_continue_and_stop_on_its_own_clock_change_nothing() {
    let model = Model::synth60;
    let patch = flat(model, square());
    // 50 steps a second at the RATE knob's top: 960 samples a step.
    let setup = vec![cc(arp::RANGE, band(1, 3)), cc(arp::MODE, band(1, 3)), cc(arp::RATE, 127), cc(arp::ON, 127)];
    let chord = vec![note_on(60, 100), note_on(64, 100), note_on(67, 100)];
    let plain = play(model, &patch, &[(0, setup.clone()), (1, chord.clone())], 4 * TENTH);
    let real = Message::RealTime;
    for transport in [status::START, status::CONTINUE, status::STOP] {
        let mut score = vec![(0, setup.clone()), (1, chord.clone())];
        for at in [700, 1_500, 2_250, 4_000, 9_999] {
            score.push((at, vec![real(transport), real(status::TIMING_CLOCK)]));
        }
        assert_eq!(play(model, &patch, &score, 4 * TENTH), plain, "{transport:#04x}");
    }
}
