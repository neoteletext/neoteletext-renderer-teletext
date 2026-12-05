//! synth303's interface module as the server uses it, held against the
//! instrument the receiver plays (`neoteletext-common/docs/audio/synth303.md`,
//! cited as "S303-n"; DEC-7154): which messages it takes, every channel
//! alike, the two velocity bands, a patch as its control changes, the bank,
//! the tracker's restatement and a lost block.

// Without the feature there is no instrument to hold the interface to.
#![cfg(feature = "synth303")]
#![allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    reason = "a test reports a failure by panicking, on data it built to a known size"
)]

use neoteletext_audio_instruments::midi::common::{ChannelState, Selected};
use neoteletext_audio_instruments::midi::{
    Banks, ChannelMessage, Instrument, Message, Outcome, RPN_PITCH_BEND_SENSITIVITY, controller, status,
};
use neoteletext_audio_instruments::synth303::Synth303;
use neoteletext_audio_instruments::synth303::interface::{
    BankError, Base, CONTROLLERS, MOST_BANK_IMAGE_BYTES, PATCH_BYTES, Patch, PatchFault, SLIDE_CONTROLLER, Tracker,
    Waveform, accepts, build_bank, check_bank, check_patch, pack_patch, patch_messages,
};
use neoteletext_audio_instruments::synth303::law::ACCENT_VELOCITY;
use neoteletext_audio_instruments::synth303::midi::Midi;

/// The first velocity of an accented note (S303-3).
const ACCENTED_FROM: u8 = 100;
const _: () = assert!(ACCENT_VELOCITY == ACCENTED_FROM);
/// The most patches a bank holds, and the bytes of each (S303-21).
const MOST_PATCHES: usize = 128;
const _: () = assert!(MOST_BANK_IMAGE_BYTES == MOST_PATCHES * PATCH_BYTES);
/// The samples rendered after a message to hear what it changed: 20 ms.
const HEARD: usize = 960;
/// The samples of a phrase: a quarter of a second.
const PHRASE: usize = 12_000;

/// A message on `channel`.
fn on(channel: u8, kind: u8, data1: u8, data2: u8) -> Message<'static> {
    Message::Channel(ChannelMessage::new(kind, channel, data1, data2))
}

/// A message on channel 1.
fn first(kind: u8, data1: u8, data2: u8) -> Message<'static> {
    on(0, kind, data1, data2)
}

fn cc(number: u8, value: u8) -> Message<'static> {
    first(status::CONTROL_CHANGE, number, value)
}

/// A patch unlike the default in every byte.
fn bright() -> Patch {
    Patch {
        tuning: 70,
        cutoff: 100,
        resonance: 110,
        env_mod: 90,
        decay: 30,
        accent: 120,
        waveform: Waveform::Square,
        volume: 100,
    }
}

/// A patch unlike both the default and [`bright`] in every byte.
fn dark() -> Patch {
    Patch {
        tuning: 60,
        cutoff: 20,
        resonance: 10,
        env_mod: 5,
        decay: 127,
        accent: 0,
        waveform: Waveform::Sawtooth,
        volume: 80,
    }
}

/// A bank image of `patches`.
fn image(patches: &[Patch]) -> Vec<u8> {
    let mut out = [0; MOST_BANK_IMAGE_BYTES];
    let length = build_bank(patches, &mut out).unwrap();
    out[..length].to_vec()
}

/// The receiver's instrument, started with `banks`.
fn started(banks: &Banks<'_>) -> Midi {
    let mut midi = Midi::new(Synth303::new());
    assert_eq!(midi.start(banks), Outcome::Applied);
    midi
}

fn render(midi: &mut Midi, length: usize) -> Vec<i16> {
    let mut out = vec![0; length];
    midi.render(&mut out);
    out
}

/// What of the common layer's channel synth303 acts on: the pedal, the
/// slide switch, the bend, its range, controller 7 and the parameter
/// selected. The rest it keeps for no purpose of synth303's (channel
/// pressure, the bytes of a parameter number not selected).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Common {
    sustain: bool,
    portamento: bool,
    bend: u16,
    bend_range_cents: u16,
    volume: u8,
    selected: Selected,
}

impl From<&ChannelState> for Common {
    fn from(state: &ChannelState) -> Self {
        Self {
            sustain: state.sustain,
            portamento: state.portamento,
            bend: state.bend,
            bend_range_cents: state.bend_range_cents,
            volume: state.volume,
            selected: state.selected,
        }
    }
}

/// Where an instrument stands: its panel, its bend, its pedal, its slide
/// switch, its controller 7, and what synth303 acts on of the common
/// layer's channel.
fn stands(midi: &Midi) -> (Patch, u16, bool, bool, u8, Common) {
    let synth303 = midi.synth303();
    (
        *synth303.patch(),
        synth303.pitch_bend(),
        synth303.pedal(),
        synth303.slide(),
        synth303.volume(),
        Common::from(midi.common().channel(0)),
    )
}

// --- S303-1, S303-7, S303-11: the messages synth303 takes --------------

/// Every channel message of every kind with data bytes that reach each
/// controller, a key and a program, and data bytes above 127.
fn every_message() -> Vec<Message<'static>> {
    let mut messages = Vec::new();
    for kind in (0..=0xF0_u8).step_by(0x10) {
        for (data1, data2) in [(0, 0), (60, 100), (127, 127), (128, 0), (0, 128)] {
            messages.push(on(3, kind, data1, data2));
        }
    }
    for number in 0..=127 {
        for value in [0, 64, 127] {
            messages.push(cc(number, value));
        }
    }
    messages
}

/// Whether a message is one of data entry, increment or decrement, which
/// synth303 acts on only while registered parameter 0 is selected (S303-6).
fn is_data_entry(message: &Message<'_>) -> bool {
    let Message::Channel(message) = message else { return false };
    message.kind() == status::CONTROL_CHANGE
        && matches!(
            message.data1,
            controller::DATA_ENTRY
                | controller::DATA_ENTRY_FINE
                | controller::DATA_INCREMENT
                | controller::DATA_DECREMENT
        )
}

/// Registered parameter 0 selected, as a data entry needs.
fn bend_range_selected() -> [Message<'static>; 2] {
    [cc(controller::RPN_COARSE, 0), cc(controller::RPN_FINE, 0)]
}

/// The instrument with a bank of 128 patches, so that every program is
/// there, after `before`.
fn ready(banks: &Banks<'_>, before: &[Message<'_>]) -> Midi {
    let mut midi = started(banks);
    for message in before {
        assert_eq!(midi.midi(message, banks), Outcome::Applied);
    }
    midi
}

// Verifies S303-1, S303-7 and S303-11: the server's check, `accepts`,
// agrees with the instrument for every kind of message and every
// controller: what it refuses the instrument counts as ignored and is
// changed by in nothing heard, and what it takes the instrument acts on.
#[test]
fn s303_1_accepts_agrees_with_the_instrument_for_every_message() {
    let image = image(&[Patch::DEFAULT; MOST_PATCHES]);
    let banks = Banks::new(&[&image]);
    let mut taken = Vec::new();
    for message in every_message() {
        let before: &[Message<'_>] = if is_data_entry(&message) { &bend_range_selected() } else { &[] };
        let mut midi = ready(&banks, before);
        let mut reference = ready(&banks, before);
        let outcome = midi.midi(&message, &banks);
        let accepted = accepts(&message);
        assert_eq!(
            outcome == Outcome::Applied,
            accepted,
            "{message:?}: accepts {accepted}, the instrument {outcome:?}"
        );
        if accepted {
            if let Message::Channel(channel) = message
                && channel.kind() == status::CONTROL_CHANGE
            {
                taken.push(channel.data1);
            }
        } else {
            assert_eq!(outcome, Outcome::PassedOver, "{message:?}");
            assert_eq!(stands(&midi), stands(&reference), "{message:?} changed the instrument");
            for instrument in [&mut midi, &mut reference] {
                instrument.midi(&first(status::NOTE_ON, 45, 90), &banks);
            }
            assert_eq!(render(&mut midi, HEARD), render(&mut reference, HEARD), "{message:?} changed the sound");
        }
    }
    // S303-11: the controllers named, exactly.
    taken.sort_unstable();
    taken.dedup();
    let mut named: Vec<u8> = vec![6, 7, 16, 17, 18, 19, 38, 64, 65, 71, 74, 75, 80];
    named.extend(96..=101);
    named.extend([120, 121]);
    named.extend(123..=127);
    assert_eq!(taken, named);
    // System exclusive is never taken (S303-7).
    for bytes in [&[0x7D, 0x01, 0xF7][..], &[0x41, 0x10, 0x00, 0xF7], &[]] {
        let message = Message::SystemExclusive(bytes);
        assert!(!accepts(&message));
        assert_eq!(started(&banks).midi(&message, &banks), Outcome::PassedOver);
    }
}

// Verifies S303-6, as S303-1 names it: a data entry, increment or
// decrement with no parameter, a non-registered parameter or a registered
// parameter other than 0 selected is counted as ignored and leaves the
// bend range.
#[test]
fn s303_6_a_data_entry_to_no_bend_range_is_counted_as_ignored() {
    let banks = Banks::none();
    let selections: [&[Message<'_>]; 3] = [
        &[],
        &[cc(controller::NRPN_COARSE, 0), cc(controller::NRPN_FINE, 0)],
        &[cc(controller::RPN_COARSE, 0), cc(controller::RPN_FINE, 1)],
    ];
    for selection in selections {
        for number in [
            controller::DATA_ENTRY,
            controller::DATA_ENTRY_FINE,
            controller::DATA_INCREMENT,
            controller::DATA_DECREMENT,
        ] {
            let mut midi = ready(&banks, selection);
            let before = stands(&midi);
            assert_eq!(midi.midi(&cc(number, 5), &banks), Outcome::PassedOver, "{selection:?} then {number}");
            assert_eq!(midi.common().channel(0).bend_range_cents, before.5.bend_range_cents);
            assert_eq!(midi.synth303().patch(), &before.0);
        }
    }
}

// --- S303-2: every channel is the one instrument -----------------------

/// A phrase on `channel`: a program change, panel moves, the slide switch,
/// a bend range, a bend, controller 7, the pedal, legato and separate
/// notes, plain and accented.
fn phrase(channel: u8) -> Vec<(usize, Message<'static>)> {
    let at = |kind, data1, data2| on(channel, kind, data1, data2);
    let control = |number, value| at(status::CONTROL_CHANGE, number, value);
    vec![
        (0, at(status::PROGRAM_CHANGE, 1, 0)),
        (0, at(status::NOTE_ON, 45, 90)),
        (900, control(CONTROLLERS[1], 30)),
        (1_500, at(status::NOTE_ON, 48, 120)),
        (2_400, at(status::NOTE_OFF, 45, 0)),
        (2_400, control(controller::RPN_COARSE, 0)),
        (2_400, control(controller::RPN_FINE, 0)),
        (2_400, control(controller::DATA_ENTRY, 5)),
        (2_600, at(status::PITCH_BEND, 0, 80)),
        (3_000, at(status::NOTE_OFF, 48, 0)),
        (3_500, control(SLIDE_CONTROLLER, 127)),
        (3_500, control(controller::VOLUME, 90)),
        (3_600, at(status::NOTE_ON, 36, 100)),
        (4_800, control(controller::SUSTAIN, 127)),
        (5_000, at(status::NOTE_OFF, 36, 0)),
        (6_000, control(CONTROLLERS[6], 127)),
        (7_000, control(controller::SUSTAIN, 0)),
        (7_500, at(status::NOTE_ON, 50, 1)),
        (9_000, at(status::NOTE_OFF, 50, 0)),
    ]
}

/// Plays timed messages with `banks` for [`PHRASE`] samples.
fn played(events: &[(usize, Message<'_>)], banks: &Banks<'_>) -> Vec<i16> {
    let mut midi = started(banks);
    let mut out = Vec::new();
    for (at, message) in events {
        out.extend(render(&mut midi, at - out.len()));
        midi.midi(message, banks);
    }
    out.extend(render(&mut midi, PHRASE - out.len()));
    out
}

// Verifies S303-2: the same phrase on each of the sixteen channels gives
// the same samples.
#[test]
fn s303_2_every_channel_plays_the_one_instrument() {
    let image = image(&[Patch::DEFAULT, bright()]);
    let banks = Banks::new(&[&image]);
    let heard = played(&phrase(0), &banks);
    assert!(heard.iter().any(|&sample| sample != 0));
    for channel in 1..16 {
        assert!(played(&phrase(channel), &banks) == heard, "channel {}", channel + 1);
    }
}

// --- S303-3: two bands of velocity --------------------------------------

/// One note of `velocity` on the accent's full patch, held and released.
fn struck(velocity: u8) -> Vec<i16> {
    let banks = Banks::none();
    let mut midi = started(&banks);
    for message in patch_messages(&Patch { accent: 127, decay: 60, ..Patch::DEFAULT }, 0) {
        midi.midi(&message, &banks);
    }
    midi.midi(&first(status::NOTE_ON, 45, velocity), &banks);
    let mut out = render(&mut midi, PHRASE);
    midi.midi(&first(status::NOTE_OFF, 45, 0), &banks);
    out.extend(render(&mut midi, HEARD));
    out
}

// Verifies S303-3: within each band the velocity changes nothing; the
// bands sound unlike; a velocity of 0 is a note off.
#[test]
fn s303_3_velocity_is_two_bands_plain_and_accented() {
    let plain = struck(1);
    assert!(plain == struck(ACCENTED_FROM - 1), "1 and 99");
    assert!(plain == struck(64), "1 and 64");
    let accented = struck(ACCENTED_FROM);
    assert!(accented == struck(127), "100 and 127");
    assert!(accented != plain, "99 and 100 are the two bands");
    // A note on of velocity 0 ends the note as a note off does.
    let banks = Banks::none();
    let ended = |off: Message<'static>| {
        let mut midi = started(&banks);
        midi.midi(&first(status::NOTE_ON, 45, 90), &banks);
        let mut out = render(&mut midi, HEARD);
        midi.midi(&off, &banks);
        out.extend(render(&mut midi, PHRASE));
        out
    };
    assert_eq!(ended(first(status::NOTE_ON, 45, 0)), ended(first(status::NOTE_OFF, 45, 0)));
}

// --- S303-17, S303-19, S303-20: the patch and its control changes -------

// Verifies S303-19 and S303-20: a patch packs to its 8 bytes and checks
// back; its control changes are the 8 controllers in the patch's order,
// the WAVEFORM switch at its canonical value, on the channel asked.
#[test]
fn s303_20_a_patch_is_its_8_control_changes() {
    for patch in [Patch::DEFAULT, bright(), dark()] {
        let bytes = pack_patch(&patch);
        assert_eq!(check_patch(&bytes), Ok(patch));
        for channel in [0, 9] {
            let messages: Vec<Message<'_>> = patch_messages(&patch, channel).collect();
            let expected: Vec<Message<'_>> = CONTROLLERS
                .into_iter()
                .zip(bytes)
                .enumerate()
                .map(|(place, (number, byte))| {
                    // S303-17: the switch's canonical values are 0 and 127.
                    let value = if place == 6 { [0, 127][usize::from(byte)] } else { byte };
                    on(channel, status::CONTROL_CHANGE, number, value)
                })
                .collect();
            assert_eq!(messages, expected);
            assert!(messages.iter().all(accepts));
        }
    }
    assert_eq!(check_patch(&[0; 7]), Err(PatchFault::Length(7)));
}

// Verifies S303-19 and S303-20: a patch set at an instant, by a program
// change of the bank, gives the samples its 8 control changes at that
// instant give: at rest, and under a sounding note.
#[test]
fn s303_20_a_patch_set_at_an_instant_equals_its_control_changes_at_that_instant() {
    for patch in [bright(), dark()] {
        let image = image(&[Patch::DEFAULT, patch]);
        let banks = Banks::new(&[&image]);
        for sounding in [false, true] {
            let run = |inline: bool| {
                let mut midi = started(&banks);
                let mut out = Vec::new();
                if sounding {
                    midi.midi(&first(status::NOTE_ON, 45, 90), &banks);
                    out.extend(render(&mut midi, HEARD));
                }
                if inline {
                    for message in patch_messages(&patch, 0) {
                        assert_eq!(midi.midi(&message, &banks), Outcome::Applied);
                    }
                } else {
                    assert_eq!(midi.midi(&first(status::PROGRAM_CHANGE, 1, 0), &banks), Outcome::Applied);
                }
                assert_eq!(midi.synth303().patch(), &patch);
                midi.midi(&first(status::NOTE_ON, 48, 110), &banks);
                out.extend(render(&mut midi, PHRASE));
                out
            };
            assert!(run(true) == run(false), "{patch:?}, a note sounding {sounding}");
        }
    }
}

// --- S303-21: the bank ----------------------------------------------------

// Verifies S303-21: a bank of 1 and of 128 patches is built back to back,
// checked, and read by the instrument patch by patch; none, 129, a length
// that is not whole patches and a faulty patch are refused, the faulty
// patch by its number.
#[test]
fn s303_21_build_bank_and_check_bank() {
    let mut out = [0; MOST_BANK_IMAGE_BYTES];
    // One patch.
    assert_eq!(build_bank(&[bright()], &mut out), Ok(PATCH_BYTES));
    assert_eq!(out[..PATCH_BYTES], pack_patch(&bright()));
    assert_eq!(check_bank(&out[..PATCH_BYTES]), Ok(1));
    // 128 patches, each unlike its neighbours.
    let patches: Vec<Patch> = (0..MOST_PATCHES).map(|number| Patch { cutoff: number as u8, ..dark() }).collect();
    assert_eq!(build_bank(&patches, &mut out), Ok(MOST_BANK_IMAGE_BYTES));
    for (number, patch) in patches.iter().enumerate() {
        assert_eq!(out[number * PATCH_BYTES..(number + 1) * PATCH_BYTES], pack_patch(patch), "patch {number}");
    }
    assert_eq!(check_bank(&out), Ok(MOST_PATCHES));
    let banks = Banks::new(&[&out]);
    let mut midi = started(&banks);
    for program in [0_u8, 1, 64, 127] {
        assert_eq!(midi.midi(&first(status::PROGRAM_CHANGE, program, 0), &banks), Outcome::Applied);
        assert_eq!(midi.synth303().patch(), &patches[usize::from(program)], "program {program}");
    }
    // None, and one too many.
    assert_eq!(build_bank(&[], &mut out), Err(BankError::Length(0)));
    let too_many = vec![Patch::DEFAULT; MOST_PATCHES + 1];
    assert_eq!(build_bank(&too_many, &mut out), Err(BankError::Length((MOST_PATCHES + 1) * PATCH_BYTES)));
    // Images of no patch, too many, and lengths that are not whole patches.
    let long = vec![0_u8; MOST_BANK_IMAGE_BYTES + PATCH_BYTES];
    for length in
        [0, 1, PATCH_BYTES - 1, PATCH_BYTES + 1, 12, MOST_BANK_IMAGE_BYTES + 1, MOST_BANK_IMAGE_BYTES + PATCH_BYTES]
    {
        assert_eq!(check_bank(&long[..length]), Err(BankError::Length(length)), "{length} bytes");
    }
    // A faulty patch is named by its number: the first faulty one.
    let mut faulty = image(&patches);
    faulty[5 * PATCH_BYTES + 6] = 2;
    faulty[9 * PATCH_BYTES] = 200;
    assert_eq!(check_bank(&faulty), Err(BankError::Patch(5, PatchFault::Waveform(2))));
    let mut last = image(&patches);
    last[127 * PATCH_BYTES + 3] = 128;
    assert_eq!(check_bank(&last), Err(BankError::Patch(127, PatchFault::Knob { byte: 3, value: 128 })));
}

// --- S303-22: the restatement -------------------------------------------

/// One step of what the server writes: a message, or an inline patch.
#[derive(Clone, Copy, Debug)]
enum Step {
    Send(Message<'static>),
    Inline(Patch),
}

/// The restatement of `tracker`, gathered.
fn restatement(tracker: &Tracker) -> Vec<ChannelMessage> {
    let mut out = Vec::new();
    tracker.restate(&mut |message| match message {
        Message::Channel(message) => out.push(message),
        Message::SystemExclusive(_) => panic!("synth303 restates no system exclusive message"),
    });
    out
}

/// Gives `steps` to an instrument and to a tracker, then the tracker's
/// restatement to a fresh instrument, and answers both instruments and the
/// restatement.
fn restated(steps: &[Step], banks: &Banks<'_>) -> (Midi, Midi, Vec<ChannelMessage>) {
    let mut source = started(banks);
    let mut tracker = Tracker::new();
    for step in steps {
        match step {
            Step::Send(message) => {
                assert!(accepts(message), "{message:?}");
                source.midi(message, banks);
                tracker.take(message);
            }
            Step::Inline(patch) => {
                for message in patch_messages(patch, 0) {
                    source.midi(&message, banks);
                }
                tracker.inline_patch(patch);
            }
        }
    }
    let messages = restatement(&tracker);
    let mut fresh = started(banks);
    for message in &messages {
        assert_ne!(fresh.midi(&Message::Channel(*message), banks), Outcome::PassedOver, "{message:?}");
    }
    (source, fresh, messages)
}

// Verifies S303-22: a fresh instrument given a tracker's restatement
// stands where the instrument given the tracker's messages stands: after
// a program change, an inline patch, moved controls, a bend range, a
// parameter selection, a bend, controller 7, the pedal and the slide
// switch, each alone and all together, on any channel.
#[test]
fn s303_22_the_restatement_brings_a_fresh_instrument_to_where_the_tracker_stands() {
    let image = image(&[Patch::DEFAULT, bright(), dark()]);
    let banks = Banks::new(&[&image]);
    let send = |kind, data1, data2| Step::Send(on(5, kind, data1, data2));
    let control = |number, value| send(status::CONTROL_CHANGE, number, value);
    let program = send(status::PROGRAM_CHANGE, 2, 0);
    let moved = [control(CONTROLLERS[1], 33), control(CONTROLLERS[6], 100), control(CONTROLLERS[7], 3)];
    let range = [control(101, 0), control(100, 0), control(6, 7), control(38, 50)];
    let scenarios: Vec<(&str, Vec<Step>)> = vec![
        ("a program change", vec![program]),
        ("an inline patch", vec![Step::Inline(bright())]),
        ("controls moved", moved.to_vec()),
        ("controls moved after a program change", [&[program][..], &moved].concat()),
        ("controls moved after an inline patch", [&[Step::Inline(dark())][..], &moved].concat()),
        ("a program change after moved controls", [&moved[..], &[program]].concat()),
        ("a bend range", range.to_vec()),
        ("a bend range, then a non-registered parameter", [&range[..], &[control(99, 1), control(98, 2)]].concat()),
        ("a bend range, then none selected", [&range[..], &[control(101, 127), control(100, 127)]].concat()),
        ("a registered parameter selected", vec![control(101, 0), control(100, 3)]),
        ("a non-registered parameter selected", vec![control(99, 4), control(98, 9)]),
        ("a bend", vec![send(status::PITCH_BEND, 5, 100)]),
        ("controller 7", vec![control(7, 40)]),
        ("the pedal", vec![control(64, 100)]),
        ("the slide switch", vec![control(65, 64)]),
        (
            "the pedal and the slide switch up again",
            vec![control(64, 127), control(65, 127), control(64, 0), control(65, 0)],
        ),
    ];
    let mut everything = Vec::new();
    for (name, steps) in &scenarios {
        everything.extend_from_slice(steps);
        let (source, fresh, messages) = restated(steps, &banks);
        assert_eq!(stands(&fresh), stands(&source), "{name}: restated as {messages:?}");
        assert!(messages.iter().all(|message| message.channel() == 0), "{name}: on channel 1");
    }
    let (source, fresh, _) = restated(&everything, &banks);
    assert_eq!(stands(&fresh), stands(&source), "everything");
    // A fresh tracker restates nothing.
    assert_eq!(restatement(&Tracker::new()), []);
    assert_eq!(Tracker::new().base(), Base::Start);
}

// Verifies S303-22's order and form: the program change, the controls
// moved in the patch's order, the bend range's sequence, the selection,
// then the bend, controller 7, the pedal and the slide switch.
#[test]
fn s303_22_the_restatement_is_written_in_its_order() {
    let mut tracker = Tracker::new();
    let messages = [
        cc(65, 70),
        cc(64, 64),
        cc(7, 50),
        first(status::PITCH_BEND, 1, 2),
        cc(99, 3),
        cc(98, 4),
        cc(101, 0),
        cc(100, 0),
        cc(6, 3),
        cc(38, 25),
        cc(99, 3),
        cc(98, 4),
        cc(CONTROLLERS[7], 9),
        cc(CONTROLLERS[6], 64),
        cc(CONTROLLERS[0], 1),
        first(status::PROGRAM_CHANGE, 7, 0),
        cc(CONTROLLERS[5], 11),
        cc(CONTROLLERS[6], 90),
        cc(CONTROLLERS[2], 12),
    ];
    for message in &messages {
        tracker.take(message);
    }
    let expected: Vec<ChannelMessage> = [
        first(status::PROGRAM_CHANGE, 7, 0),
        cc(CONTROLLERS[2], 12),
        cc(CONTROLLERS[5], 11),
        cc(CONTROLLERS[6], 127),
        cc(101, 0),
        cc(100, 0),
        cc(6, 3),
        cc(38, 25),
        // The non-registered parameter 3 × 128 + 4, coarse then fine.
        cc(99, 3),
        cc(98, 4),
        first(status::PITCH_BEND, 1, 2),
        cc(7, 50),
        cc(64, 127),
        cc(65, 127),
    ]
    .iter()
    .map(|message| match message {
        Message::Channel(message) => *message,
        Message::SystemExclusive(_) => unreachable!(),
    })
    .collect();
    assert_eq!(restatement(&tracker), expected);
    assert_eq!(tracker.base(), Base::Program(7));
    assert_eq!((tracker.moved(0), tracker.moved(6), tracker.moved(7), tracker.moved(8)), (None, Some(1), None, None));
}

// --- S303-23: a lost block ------------------------------------------------

// Verifies S303-23: lost input releases the note, lifts the pedal and
// clears the parameter selection, and leaves the panel, the slide switch,
// the bend, its range and controller 7.
#[test]
fn s303_23_a_lost_block_releases_the_note_lifts_the_pedal_and_clears_the_selection() {
    let image = image(&[Patch::DEFAULT, bright()]);
    let banks = Banks::new(&[&image]);
    let mut midi = ready(
        &banks,
        &[
            first(status::PROGRAM_CHANGE, 1, 0),
            cc(CONTROLLERS[1], 40),
            cc(65, 127),
            cc(7, 60),
            cc(101, 0),
            cc(100, 0),
            cc(6, 5),
            first(status::PITCH_BEND, 0, 90),
            cc(64, 127),
            first(status::NOTE_ON, 45, 90),
        ],
    );
    render(&mut midi, HEARD);
    let before = stands(&midi);
    assert!(before.2 && midi.synth303().sounding());
    midi.lost();
    let after = stands(&midi);
    assert!(!after.2, "the pedal is lifted");
    assert_eq!(after.5.selected, Selected::None, "no parameter is selected");
    assert!(!after.5.sustain);
    assert_eq!((after.0, after.1, after.3, after.4), (before.0, before.1, before.3, before.4), "the rest stays");
    assert_eq!(after.5.bend_range_cents, 500);
    assert_eq!(
        (after.5.bend, after.5.volume, after.5.portamento),
        (before.5.bend, before.5.volume, before.5.portamento)
    );
    // The note was released: it ends 16 ms after its key, so a tenth of a
    // second later nothing sounds.
    render(&mut midi, 5 * HEARD);
    assert!(!midi.synth303().sounding(), "the note is released");
    assert!(render(&mut midi, HEARD).iter().all(|&sample| sample == 0));
    // With no parameter selected a data entry changes nothing (S303-6).
    assert_eq!(midi.midi(&cc(6, 2), &banks), Outcome::PassedOver);
    assert_eq!(midi.common().channel(0).bend_range_cents, 500);
    // What was cleared was registered parameter 0, selected before.
    assert_eq!(before.5.selected, Selected::Registered(RPN_PITCH_BEND_SENSITIVITY));
}
