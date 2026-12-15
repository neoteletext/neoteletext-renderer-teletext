//! What a page's script gives a local sound beyond a rule's channel message
//! (`neoteletext-common/docs/script-api.md` section 3.5; DEC-7830,
//! TODO-7831): a local synth6581 or synth8580 played by ASID register
//! writes (gap N1), and one system exclusive message to any local sound
//! with the check of a message against its family's interface (gap N2).

// Without every family and every effect there is nothing here to test.
#![cfg(all(
    feature = "synth6581",
    feature = "synth7",
    feature = "synth106",
    feature = "synthd",
    feature = "synth53",
    feature = "synth8",
    feature = "synth80",
    feature = "synth303",
    feature = "synth808",
    feature = "tapeecho",
    feature = "hallreverb",
    feature = "bandvocoder",
    feature = "graphicequaliser",
    feature = "interface"
))]
#![allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    reason = "a test reports a failure by panicking, on data it built to a known size"
)]

use neoteletext_audio_instruments::effects::interface::{
    ECHO_TIME_COARSE, ECHO_TIME_FINE, accepts_of_code as effect_accepts,
};
use neoteletext_audio_instruments::local::Local;
use neoteletext_audio_instruments::midi::{
    Banks, ChannelMessage, Instrument, MOST_SYSTEM_EXCLUSIVE_BYTES, Message, Outcome, class, family, status,
};
use neoteletext_audio_instruments::synth6581::interface::{
    CLOCK_NTSC, CLOCK_PAL, FULL_UPDATE_IDS, Patch, VARIANT_synth6581, VARIANT_synth8580, pack_patch,
};
use neoteletext_audio_instruments::watch::{Watched, accepts};

/// The samples rendered to hear a write: one block of 20 milliseconds.
const BLOCK: usize = 960;
/// The effects' codes.
const EFFECTS: [u8; 4] = [family::tapeecho, family::hallreverb, family::bandvocoder, family::graphicequaliser];

/// A full register update, the bytes after its `0xF0` (S6581-50), that
/// sounds voice 1: a frequency near 440 Hz on the PAL clock, a sawtooth
/// gated on, sustain at the top and the volume at 15. Its ASID register
/// IDs (S6581-11): 0 and 1 voice 1's frequency, 5 its sustain and release,
/// 21 the mode and volume, 22 its control register.
fn voice_1_sounding() -> Vec<u8> {
    let mut values = [0_u8; FULL_UPDATE_IDS];
    values[0] = 0x45;
    values[1] = 0x1D;
    values[5] = 0xF0;
    values[21] = 0x0F;
    values[22] = 0x21;
    pack_patch(&Patch { values })[1..].to_vec()
}

/// Renders a block of `local`.
fn block(local: &mut Local) -> Vec<i16> {
    let mut pcm = vec![0_i16; BLOCK];
    local.render(&mut pcm);
    pcm
}

/// Whether any sample of `pcm` differs from its first.
fn sounds(pcm: &[i16]) -> bool {
    pcm.iter().any(|&sample| sample != pcm[0])
}

// Verifies DEC-7830 gap N1 (RULE-60 as revised; S6581-2, S6581-36,
// S6581-39, S6581-52): a local sound of the synth6581 family is made for
// each chip and clock, reset and silent, sounds from an ASID register write
// given as a system exclusive message, takes no note, and its tracker reads
// the register written. A variant or a clock that is none is no sound.
#[test]
fn a_local_synth6581_is_played_by_register_writes() {
    let banks = Banks::none();
    let mut heard = Vec::new();
    for variant in [VARIANT_synth6581, VARIANT_synth8580] {
        for clock in [CLOCK_PAL, CLOCK_NTSC] {
            let mut local = Local::new(family::synth6581, variant, clock, 0).unwrap();
            let mut watched = Watched::new(family::synth6581, variant, &banks).unwrap();
            local.start_with(&banks, &[]);
            assert!(!sounds(&block(&mut local)), "a new chip is reset and silent (S6581-36)");
            // A note is no message of the family's (S6581-26, S6581-52).
            assert_eq!(local.channel_message(status::NOTE_ON, 60, 100, &banks), Outcome::PassedOver);
            assert!(!sounds(&block(&mut local)));
            let write = voice_1_sounding();
            assert_eq!(local.system_exclusive(&write, &banks), Outcome::Applied);
            watched.system_exclusive(&write, &banks);
            let pcm = block(&mut local);
            assert!(sounds(&pcm), "variant {variant}, clock {clock}: the write sounds");
            heard.push(pcm);
            // The tracker reads voice 1's control register as written
            // (page-rules.md appendix A.1).
            let control = watched.fields().iter().position(|field| field.name == "voice1_control").unwrap();
            assert_eq!(watched.read(class::FIELD, 0, u16::try_from(control).unwrap(), &banks), 0x21);
            assert!(local.meter(0).level > 0, "voice 1 is metered as part 0");
        }
    }
    // The chip and the clock each change what the same write sounds like.
    for (one, other) in [(0, 1), (0, 2), (1, 3), (2, 3)] {
        assert_ne!(heard[one], heard[other], "{one} and {other}");
    }
    assert!(Local::new(family::synth6581, VARIANT_synth8580 + 1, CLOCK_PAL, 0).is_none());
    assert!(Local::new(family::synth6581, VARIANT_synth6581, CLOCK_NTSC + 1, 0).is_none());
}

// Verifies DEC-7830 gap N2 (RULE-60 as revised; MIDI-27): a local sound
// takes one whole system exclusive message of its family's interface
// through `Local::system_exclusive`, and its tracker follows; bytes that
// are not one whole message, 1 to MOST_SYSTEM_EXCLUSIVE_BYTES after the
// 0xF0 with the last 0xF7 and every other a data byte, are passed over and
// change nothing.
#[test]
fn a_local_sound_takes_one_whole_system_exclusive_message() {
    let banks = Banks::none();
    let mut local = Local::new(family::synth7, 0, 0, 0).unwrap();
    let mut watched = Watched::new(family::synth7, 0, &banks).unwrap();
    local.start_with(&banks, &[]);
    let algorithm =
        u16::try_from(watched.fields().iter().position(|field| field.name == "algorithm").unwrap()).unwrap();
    let before = watched.read(class::FIELD, 0, algorithm, &banks);
    // synth7's voice parameter change on MIDI channel 1: parameter 134,
    // the algorithm, to 5 (DX7 manual, page 31; S7-41).
    let change = [0x43, 0x10, 0x01, 0x06, 5, 0xF7];
    let refused: [&[u8]; 5] = [
        &[],
        &change[..change.len() - 1],
        &[0x43, 0x10, 0x01, 0x86, 5, 0xF7],
        &[0x43, 0x10, 0x01, 0x06, 5, 0xF7, 0xF7],
        &[0; MOST_SYSTEM_EXCLUSIVE_BYTES + 1],
    ];
    for bytes in refused {
        assert_eq!(local.system_exclusive(bytes, &banks), Outcome::PassedOver, "{bytes:02X?}");
        watched.system_exclusive(bytes, &banks);
        assert_eq!(watched.read(class::FIELD, 0, algorithm, &banks), before);
    }
    assert_eq!(local.system_exclusive(&change, &banks), Outcome::Applied);
    watched.system_exclusive(&change, &banks);
    assert_eq!(watched.read(class::FIELD, 0, algorithm, &banks), 5);
    assert_ne!(before, 5);
    // The longest whole message is taken as a message; synth7 passes it
    // over as none of its own.
    let mut longest = vec![0_u8; MOST_SYSTEM_EXCLUSIVE_BYTES];
    longest[MOST_SYSTEM_EXCLUSIVE_BYTES - 1] = 0xF7;
    assert_eq!(local.system_exclusive(&longest, &banks), Outcome::PassedOver);
}

// Verifies DEC-7830 gap N2 (script-api.md section 3.5.1): one check of a
// message against the family's own interface, by codec code and variant,
// for every family and effect, as the server's SRV-24 makes it.
#[test]
fn a_message_is_checked_against_its_familys_interface() {
    let note = Message::Channel(ChannelMessage::new(status::NOTE_ON, 0, 60, 100));
    let change = Message::SystemExclusive(&[0x43, 0x10, 0x01, 0x06, 5, 0xF7]);
    let write = voice_1_sounding();
    let asid = Message::SystemExclusive(&write);
    // synth7 takes its parameter change and notes; the synth6581 family
    // takes ASID and no note; synthd takes notes and no system exclusive.
    assert!(accepts(family::synth7, 0, &change) && accepts(family::synth7, 0, &note));
    assert!(accepts(family::synth6581, VARIANT_synth8580, &asid) && !accepts(family::synth6581, 0, &note));
    assert!(!accepts(family::synth6581, 0, &change));
    assert!(accepts(family::synthd, 0, &note) && !accepts(family::synthd, 0, &change));
    for code in [family::synth106, family::synth53, family::synth8, family::synth80, family::synth303] {
        assert!(accepts(code, 0, &note), "{code}");
    }
    // synth808 takes the notes of its drum map alone.
    assert!(accepts(family::synth808, 0, &Message::Channel(ChannelMessage::new(status::NOTE_ON, 0, 36, 100))));
    // A variant the family lacks and a code that is no family's take nothing.
    assert!(!accepts(family::synth7, 1, &note) && !accepts(19, 0, &note) && !accepts(0, 0, &note));
    // An effect takes its settings' controllers and the mode messages; the
    // vocoder alone takes notes; none takes a program change.
    let control = |controller| Message::Channel(ChannelMessage::new(status::CONTROL_CHANGE, 3, controller, 64));
    for code in EFFECTS {
        assert!(accepts(code, 0, &control(7)) && accepts(code, 0, &control(25)) && accepts(code, 0, &control(120)));
        assert!(!accepts(code, 0, &control(122)) && !accepts(code, 0, &control(1)), "{code}");
        assert_eq!(accepts(code, 0, &note), code == family::bandvocoder, "{code}");
        assert!(!accepts(code, 0, &Message::Channel(ChannelMessage::new(status::PROGRAM_CHANGE, 0, 1, 0))));
        assert_eq!(effect_accepts(code, &control(7)), accepts(code, 0, &control(7)));
    }
    assert!(
        accepts(family::tapeecho, 0, &control(ECHO_TIME_COARSE))
            && accepts(family::tapeecho, 0, &control(ECHO_TIME_FINE))
    );
    assert!(!accepts(family::hallreverb, 0, &control(ECHO_TIME_COARSE)));
    assert!(!accepts(family::hallreverb, 0, &change));
}
