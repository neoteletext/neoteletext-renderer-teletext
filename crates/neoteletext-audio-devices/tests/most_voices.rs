//! The host's "most voices" control (DEC-7888 step (a), DEC-7904 item 7):
//! every polyphonic family answers its full polyphony, sounds no more than
//! the most it is given, steals past it, releases what is past it when it
//! is lowered, and plays as before when it is given back its full
//! polyphony; the others answer 1 and are left as they are.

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
use neoteletext_audio_devices::midi::{Banks, Instrument, Outcome};
use support::{Family, KINDS, Kind, instrument, note_off, note_on};

/// A hundredth of a second: what is rendered between two readings of the
/// meter, and after a chord before its voices are counted.
const STEP: usize = SAMPLE_RATE as usize / 100;
/// The longest a chord's release is waited for: twenty seconds.
const MOST_STEPS: usize = 2_000;
/// The lowest key of a chord, and the keys between two of its notes.
const LOWEST: u8 = 40;
const SPACING: u8 = 2;
/// The velocity of every note.
const VELOCITY: u8 = 100;

/// The full polyphony each family's document gives (S7-3, S106-n section
/// 13, S53 section 13, S8's specifications, S80-30); 1 for the families
/// that play one note at a time or whose voices are fixed.
fn polyphony(kind: Kind) -> u8 {
    match kind.family {
        Family::synth7 => 16,
        Family::synth8 | Family::synth80 => 8,
        Family::synth106 => 6,
        Family::synth53 => 5,
        Family::synthd | Family::synth303 | Family::synth808 | Family::synth6581 => 1,
    }
}

/// A new instrument of `kind`, started with no banks.
fn started(kind: Kind) -> Box<dyn Instrument> {
    let mut played = instrument(kind);
    played.start(&Banks::none());
    played
}

/// The keys of a chord of `count` notes.
fn chord(count: u8) -> impl Iterator<Item = u8> {
    (0..count).map(|index| LOWEST + index * SPACING)
}

/// Strikes a chord of `count` notes and renders a step. synth6581 takes
/// no note and synth808 only its drums' keys (S6581-26, S808-3): what
/// each answers is its own document's, tested elsewhere.
fn strike(played: &mut dyn Instrument, count: u8) {
    for key in chord(count) {
        played.midi(&note_on(0, key, VELOCITY).message(), &Banks::none());
    }
    played.render(&mut [0; STEP]);
}

/// Renders a step at a time until `until` holds of the voices sounding, or
/// [`MOST_STEPS`] have passed; answers the voices then.
fn render_until(played: &mut dyn Instrument, until: impl Fn(u8) -> bool) -> u8 {
    for _ in 0..MOST_STEPS {
        let voices = played.meter(0).voices;
        if until(voices) {
            return voices;
        }
        played.render(&mut [0; STEP]);
    }
    played.meter(0).voices
}

// Verifies DEC-7888 step (a) for every polyphonic family: with the most
// voices halved, a chord of its full polyphony sounds only half of them;
// given its full polyphony again, the same chord sounds every voice.
#[test]
fn halving_the_most_voices_halves_a_full_chord_and_restoring_it_restores_them() {
    for kind in KINDS {
        let full = polyphony(kind);
        let mut played = started(kind);
        assert_eq!(played.polyphony(), full, "{}", kind.name);
        if full == 1 {
            continue;
        }
        let half = full / 2;
        played.set_most_voices(half);
        strike(played.as_mut(), full);
        assert_eq!(played.meter(0).voices, half, "{}: a full chord at half", kind.name);
        // More keys still sound no more.
        strike(played.as_mut(), full);
        assert_eq!(played.meter(0).voices, half, "{}: keys past the most steal", kind.name);
        for key in chord(full) {
            played.midi(&note_off(0, key).message(), &Banks::none());
        }
        assert_eq!(render_until(played.as_mut(), |voices| voices == 0), 0, "{}: the chord dies away", kind.name);
        played.set_most_voices(full);
        strike(played.as_mut(), full);
        assert_eq!(played.meter(0).voices, full, "{}: restored", kind.name);
    }
}

// Verifies DEC-7888 step (a) when the most is lowered under a sounding
// chord: the notes past it are released and die away, leaving the most,
// and a key struck then sounds no more than it.
#[test]
fn lowering_the_most_voices_under_a_chord_releases_the_excess() {
    for kind in KINDS.into_iter().filter(|&kind| polyphony(kind) > 1) {
        let full = polyphony(kind);
        let half = full / 2;
        let mut played = started(kind);
        strike(played.as_mut(), full);
        assert_eq!(played.meter(0).voices, full, "{}: the full chord", kind.name);
        played.set_most_voices(half);
        let left = render_until(played.as_mut(), |voices| voices <= half);
        assert_eq!(left, half, "{}: the excess released and gone", kind.name);
        let key = LOWEST + full * SPACING;
        assert_eq!(played.midi(&note_on(0, key, VELOCITY).message(), &Banks::none()), Outcome::Applied);
        played.render(&mut [0; STEP]);
        assert_eq!(played.meter(0).voices, half, "{}: a key after", kind.name);
    }
}

// Verifies that the control is the instrument itself at its full
// polyphony, and nothing for the families it does not limit: the samples
// are those of an instrument never given it.
#[test]
fn the_full_polyphony_and_the_unlimited_families_render_as_before() {
    for kind in KINDS {
        let full = polyphony(kind);
        let render = |most: Option<u8>| {
            let mut played = started(kind);
            if let Some(most) = most {
                played.set_most_voices(most);
            }
            // Twice the polyphony of keys, so that the stealing is heard.
            strike(played.as_mut(), full.saturating_mul(2).min(24));
            let mut out = vec![0_i16; SAMPLE_RATE as usize / 2];
            played.render(&mut out);
            out
        };
        let before = render(None);
        assert_eq!(render(Some(full)), before, "{}: at its full polyphony", kind.name);
        if full == 1 {
            assert_eq!(render(Some(0)), before, "{}: not limited", kind.name);
        }
    }
}
