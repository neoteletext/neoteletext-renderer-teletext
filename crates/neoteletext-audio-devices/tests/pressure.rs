//! Key pressure (`0xAn`) and channel pressure (`0xDn`) through every
//! family's one trait, `midi::Instrument::midi` (DEC-7904 item 8): each
//! family acts on them, or passes them over, exactly as its document
//! says, and what it passes over leaves its samples as they were.

// Without every family there is nothing here to test.
#![cfg(all(
    feature = "synth6581",
    feature = "synth7",
    feature = "synth106",
    feature = "synthd",
    feature = "synth53",
    feature = "synth8",
    feature = "synth80",
    feature = "synth303",
    feature = "synth808"
))]
#![allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    reason = "a test reports a failure by panicking, on data it built to a known size"
)]

#[path = "families_support.rs"]
mod support;

use neoteletext_audio_devices::SAMPLE_RATE;
use neoteletext_audio_devices::midi::{Banks, ChannelMessage, Instrument, Outcome, status};
use support::{Family, KINDS, Kind, Sent, field, instrument, note_on, set_field};

/// The key held: middle C.
const KEY: u8 = 60;
/// synth808's key held: its bass drum, the General MIDI percussion key
/// (DEC-7774 item 6).
const BASS_DRUM: u8 = 36;
/// The velocity of the note.
const VELOCITY: u8 = 100;
/// The pressure given: the firmest.
const FIRM: u8 = 127;
/// Samples rendered before the pressure and after it: a tenth of a second
/// and a fifth.
const BEFORE: usize = SAMPLE_RATE as usize / 10;
const AFTER: usize = SAMPLE_RATE as usize / 5;

/// Which pressures `kind` acts on, key pressure then channel pressure, by
/// its family document's list of the messages it takes.
fn acts(kind: Kind) -> (bool, bool) {
    match kind.family {
        // S80-1, S80-5 and S80-6: both, each key's pressure on its own
        // note.
        Family::Synth80 => (true, true),
        // S7-5 and S7-22: channel pressure through AFTER TOUCH RANGE and
        // ASSIGN; S7-23: no key pressure.
        Family::Synth7 => (false, true),
        // S106-30, SD-7, S53-7, S8-6, S303-7, S808-7: neither. S6581-26:
        // only ASID messages, every channel message passed over.
        Family::Synth106
        | Family::SynthD
        | Family::Synth53
        | Family::Synth8
        | Family::Synth303
        | Family::Synth808
        | Family::Synth6581 => (false, false),
    }
}

/// The family's own settings that let pressure be heard, where it takes
/// pressure: synth80's AFTER LEVEL and AFTER BRILLIANCE of channel I at
/// their tops (S80-5), synth7's AFTER TOUCH RANGE at 99 on the EG bias
/// (S7-36: assign bit 2), which reaches the operators whose amplitude
/// sensitivity is above 0: the carrier's at its most.
fn pressure_heard(kind: Kind) -> Vec<Sent> {
    let named: &[(&str, i32)] = match kind.family {
        Family::Synth80 => &[("channel_1_after_level", 127), ("channel_1_after_brilliance", 127)],
        Family::Synth7 => &[("op1_amplitude_sensitivity", 3), ("after_touch_range", 99), ("after_touch_assign", 4)],
        _ => &[],
    };
    named.iter().flat_map(|&(name, value)| set_field(kind, 0, field(kind, name), value)).collect()
}

/// `kind` set up to hear pressure, with its key held (synth6581 takes no
/// note: its notes are register writes, S6581-26).
fn holding(kind: Kind, banks: &Banks<'_>) -> Box<dyn Instrument> {
    let mut played = instrument(kind);
    played.start(banks);
    for sent in pressure_heard(kind) {
        assert_eq!(played.midi(&sent.message(), banks), Outcome::Applied, "{}: the family's own setting", kind.name);
    }
    let key = if kind.family == Family::Synth808 { BASS_DRUM } else { KEY };
    if kind.family != Family::Synth6581 {
        assert_eq!(played.midi(&note_on(0, key, VELOCITY).message(), banks), Outcome::Applied, "{}", kind.name);
    }
    played
}

/// What `kind` renders with its key held, given `pressure` (or nothing)
/// after [`BEFORE`] samples, and the outcome of the pressure.
fn rendered(kind: Kind, pressure: Option<ChannelMessage>) -> (Vec<i16>, Option<Outcome>) {
    let banks = Banks::none();
    let mut played = holding(kind, &banks);
    let mut out = vec![0_i16; BEFORE + AFTER];
    played.render(&mut out[..BEFORE]);
    let outcome = pressure.map(|message| played.midi(&Sent::Channel(message).message(), &banks));
    played.render(&mut out[BEFORE..]);
    (out, outcome)
}

// Verifies S80-1, S80-5, S80-6, S7-5, S7-22, S7-23, S106-30, SD-7, S53-7,
// S8-6, S303-7, S808-7 and S6581-26 through `midi::Instrument::midi`: a
// family that acts on a pressure answers `Applied` and its sound moves; a
// family that does not answers `PassedOver` and its samples are those of
// the same playing without the message.
#[test]
fn every_family_acts_on_pressure_as_its_document_says() {
    for kind in KINDS {
        let key = if kind.family == Family::Synth808 { BASS_DRUM } else { KEY };
        let messages = [
            ("key pressure", ChannelMessage::new(status::KEY_PRESSURE, 0, key, FIRM)),
            ("channel pressure", ChannelMessage::new(status::CHANNEL_PRESSURE, 0, FIRM, 0)),
        ];
        let (without, _) = rendered(kind, None);
        let (key_acts, channel_acts) = acts(kind);
        for ((name, message), acted) in messages.into_iter().zip([key_acts, channel_acts]) {
            let (with, outcome) = rendered(kind, Some(message));
            let expected = if acted { Outcome::Applied } else { Outcome::PassedOver };
            assert_eq!(outcome, Some(expected), "{}: {name}", kind.name);
            assert_eq!(with[..BEFORE], without[..BEFORE], "{}: {name} before it came", kind.name);
            if acted {
                assert_ne!(with[BEFORE..], without[BEFORE..], "{}: {name} is heard", kind.name);
            } else {
                assert_eq!(with, without, "{}: {name} changes nothing", kind.name);
            }
        }
    }
}

// Verifies S80-5 and S80-6 through `midi::Instrument::midi`: synth80's key
// pressure moves the note of its key alone, and a key pressure on a key
// that is not held moves nothing; channel pressure moves every held note.
#[test]
fn synth80_key_pressure_is_the_pressed_keys_alone() {
    let kind = KINDS.into_iter().find(|kind| kind.family == Family::Synth80).unwrap();
    let banks = Banks::none();
    let play = |pressures: &[ChannelMessage]| {
        let mut played = holding(kind, &banks);
        assert_eq!(played.midi(&note_on(0, KEY + 7, VELOCITY).message(), &banks), Outcome::Applied);
        let mut out = vec![0_i16; BEFORE + AFTER];
        played.render(&mut out[..BEFORE]);
        for &message in pressures {
            assert_eq!(played.midi(&Sent::Channel(message).message(), &banks), Outcome::Applied);
        }
        played.render(&mut out[BEFORE..]);
        out
    };
    let press = |key: u8| ChannelMessage::new(status::KEY_PRESSURE, 0, key, FIRM);
    let still = play(&[]);
    // A key not held: taken, and nothing moves.
    assert_eq!(play(&[press(KEY + 1)]), still);
    // Both held keys pressed one by one are both keys pressed by channel
    // pressure: S80-6's "with the routes of S80-5".
    let one = play(&[press(KEY)]);
    let both = play(&[press(KEY), press(KEY + 7)]);
    let channel = play(&[ChannelMessage::new(status::CHANNEL_PRESSURE, 0, FIRM, 0)]);
    assert_ne!(one, still);
    assert_ne!(both, one);
    assert_eq!(channel, both);
}
