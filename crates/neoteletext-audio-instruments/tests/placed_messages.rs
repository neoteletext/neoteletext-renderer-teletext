//! Messages placed at their sample inside one pull of a local sound: the
//! engine's side of a message's time `at` (`neoteletext-common/docs/
//! script-api.md` sections 3.5.3 and 3.5.13, gap M2; TODO-7831). Before it
//! the engine rendered a pull whole and every message took effect at the
//! pull's first sample, so the browser split each pull itself.

#![cfg(feature = "synth808")]
#![allow(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "a test reports a failure by panicking, on data it built to a known size"
)]

use neoteletext_audio_instruments::local::Local;
use neoteletext_audio_instruments::midi::{Banks, Instrument, family, status};
use neoteletext_audio_instruments::placed::{AT_UNITS_PER_SECOND, MOST_AT, place, samples_of_at, tap_part};

/// A pull of 20 milliseconds at 48 kHz.
const PULL: usize = 960;
/// The sample a hit is placed on: the middle of the pull.
const MIDDLE: usize = 480;
/// The bass drum's key on the drum map (DEC-7774 item 6).
const BASS_DRUM: u8 = 36;
/// An accented hit.
const VELOCITY: u8 = 127;
/// The samples a second of a local sound (RULE-62).
const RATE: u32 = 48_000;

/// A placed message as a caller holds it: its sample and its bytes.
struct Placed {
    offset: usize,
    message: [u8; 3],
}

fn drum_machine() -> Local {
    let mut local = Local::new(family::SYNTH808, 0, 0, 0).unwrap();
    local.start_with(&Banks::none(), &[]);
    local
}

fn hit(offset: usize) -> Placed {
    Placed { offset, message: [status::NOTE_ON, BASS_DRUM, VELOCITY] }
}

fn give(local: &mut Local, placed: &Placed) {
    let [status, data1, data2] = placed.message;
    let _ = local.channel_message(status, data1, data2, &Banks::none());
}

// Verifies gap M2 (script-api.md section 3.5.3): a hit placed at sample 480
// of a pull sounds from sample 480, with the samples before it as silent as
// a drum machine never struck, and the pull is exactly what rendering it in
// two calls around the hit gives. Fails on the old engine, which had no
// placement: the hit took effect at the pull's first sample.
#[test]
fn a_message_placed_mid_pull_is_heard_from_its_sample() {
    let mut placed_drum = drum_machine();
    let mut out = vec![0_i16; PULL];
    let given = placed_drum.render_placed(&mut out, &[hit(MIDDLE)], |placed| placed.offset, give);
    assert_eq!(given, 1);

    let mut split_drum = drum_machine();
    let mut expected = vec![0_i16; PULL];
    split_drum.render(&mut expected[..MIDDLE]);
    give(&mut split_drum, &hit(MIDDLE));
    split_drum.render(&mut expected[MIDDLE..]);
    assert_eq!(out, expected, "placed exactly as two renders around the hit");

    let mut silent = vec![0_i16; MIDDLE];
    drum_machine().render(&mut silent);
    assert_eq!(out[..MIDDLE], silent[..], "nothing is heard before the hit's sample");
    assert!(out[MIDDLE..].iter().any(|&sample| sample != out[MIDDLE - 1]), "the hit sounds from its sample");

    // The same hit unplaced sounds from the pull's first sample: what the
    // old engine did with every message.
    let mut at_once = drum_machine();
    give(&mut at_once, &hit(0));
    let mut early = vec![0_i16; PULL];
    at_once.render(&mut early);
    assert_ne!(early[..MIDDLE], silent[..]);
}

// Verifies gap M2: a message whose sample is at or past the pull belongs to
// the next pull and is left ungiven, with every message after it, and the
// count says where they begin; messages out of order are given in their
// order, never by going back.
#[test]
fn messages_past_the_pull_wait_and_order_is_kept() {
    let mut drum = drum_machine();
    let mut out = vec![0_i16; PULL];
    let placed = [hit(10), hit(PULL), hit(20)];
    assert_eq!(drum.render_placed(&mut out, &placed, |placed| placed.offset, give), 1);

    let mut segments = Vec::new();
    let mut order = Vec::new();
    let offsets = [300_usize, 100, 600, PULL + 1];
    let given = place(
        &mut (),
        PULL,
        &offsets,
        |&offset| offset,
        |(), range| segments.push(range),
        |(), &offset| order.push(offset),
    );
    assert_eq!(given, 3);
    assert_eq!(order, [300, 100, 600]);
    assert_eq!(segments, [0..300, 300..600, 600..PULL], "every sample rendered once, in order");
}

// Verifies gap M2's conversion: `at` is in tenths of a millisecond up to
// the one-second horizon, and turns into samples by floor(at × rate ÷
// 10,000) without overflow.
#[test]
fn a_time_turns_into_samples_at_the_rate() {
    assert_eq!((AT_UNITS_PER_SECOND, MOST_AT), (10_000, 10_000));
    assert_eq!(samples_of_at(0, RATE), 0);
    assert_eq!(samples_of_at(1, RATE), 4);
    assert_eq!(samples_of_at(100, RATE), 480);
    assert_eq!(samples_of_at(MOST_AT, RATE), 48_000);
    assert_eq!(samples_of_at(u32::MAX, u32::MAX), u64::from(u32::MAX) * u64::from(u32::MAX) / 10_000);
}

// Verifies the taps' alignment at their end (effects.md; Effect::render):
// a segment hears the part of a tap that lies under it, a longer tap's
// earlier samples are passed over, and a shorter tap covers only the end.
#[test]
fn a_segment_hears_its_own_part_of_a_tap() {
    let tap: Vec<i16> = (0..8).collect();
    assert_eq!(tap_part(&tap, 8, 2..5), [2, 3, 4]);
    assert_eq!(tap_part(&tap, 4, 0..2), [4, 5]);
    assert_eq!(tap_part(&tap, 12, 0..4), [0_i16; 0]);
    assert_eq!(tap_part(&tap, 12, 4..6), [0, 1]);
}
