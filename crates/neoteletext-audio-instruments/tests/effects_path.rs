//! The effect path's NeoTeletext layer (rdm DEC-7769,
//! `neoteletext-common/docs/audio/effects.md`; TODO-7797 item 9): an effect
//! held as a page's local sound, made from its setup block. The effects
//! themselves, their common controllers, fades, masks and storage, are
//! the devices' core's and are tested in `neoteletext-audio-devices`.

// Without the effect path there is nothing here to test.
#![cfg(feature = "effects")]
#![allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::unwrap_used,
    reason = "a test reports a failure by panicking, on data it built to a known size"
)]

use neoteletext_audio_instruments::effects::passthrough::DELAY_BLOCKS;
use neoteletext_audio_instruments::effects::{CHANNELS, Family, PULLED_BLOCK_SAMPLES, SetupMessages, Storage};
use neoteletext_audio_instruments::local::Local;
use neoteletext_audio_instruments::midi::{Banks, Instrument, Meter, status};
#[cfg(feature = "synth7")]
use neoteletext_audio_instruments::midi::{ChannelMessage, Message};

/// A controller's top value.
const TOP: u8 = 127;

/// A pulled block, as a length.
const BLOCK: usize = PULLED_BLOCK_SAMPLES;

/// The input level from channel 0 (effects.md section 3).
const LEVEL_0: u8 = 20;

/// The take mask.
const TAKE: u8 = 24;

/// The mix.
const MIX: u8 = 25;

/// A setup block (MIDI-23): each control change at tick 0.
fn setup(controls: &[(u8, u8)]) -> Vec<u8> {
    controls.iter().flat_map(|&(controller, value)| [0x00, status::CONTROL_CHANGE, controller, value]).collect()
}

/// A seeded signal of 16-bit samples, never at the extremes, so that no
/// sum or rounding is held at a bound.
fn signal(length: usize, seed: u64) -> Vec<i16> {
    let mut state = seed | 1;
    (0..length)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            ((state >> 48) as i16) / 2
        })
        .collect()
}

/// The taps of channel 0 alone.
fn on_channel_0(tap: &[i16]) -> [&[i16]; CHANNELS] {
    [tap, &[], &[], &[]]
}

// Verifies DEC-7769, effects.md section 13 step 1 and RULE-60 (TODO-7797
// item 9): an effect held as a local sound: `Local::start_with` applies its
// setup block; `Instrument::render` of it is its render from silent taps;
// `release_all` empties its memory behind the fade; its meter is idle; and
// it takes and reads by its settings.
#[test]
fn an_effect_as_a_local_sound() {
    let block = setup(&[(DELAY_BLOCKS, 2), (LEVEL_0, TOP), (TAKE, 1), (MIX, TOP)]);
    let storage = Family::PassThrough.storage(SetupMessages::read(&block).as_slice());
    assert_eq!(storage, Storage { cells: 0, words: 256 });
    let make = || {
        let mut local =
            Local::effect(Family::PassThrough, &block, vec![0_i16; storage.cells], vec![0_i32; storage.words]).unwrap();
        let played = local.start_with(&Banks::none(), &block);
        assert_eq!(played.patches_refused, 0);
        local
    };
    let mut local = make();
    assert_eq!((local.reads(), local.take()), (0b0001, 1), "the setup was applied");
    assert!(local.as_effect().is_some_and(|effect| effect.family() == Family::PassThrough));
    assert_eq!(local.meter(0), Meter::IDLE);
    let input = signal(1_000, 51);
    let mut out = vec![0_i16; input.len()];
    local.render_effect(&on_channel_0(&input), &mut out);
    assert_eq!(&out[256..], &input[..1_000 - 256]);
    // Instrument::render is the render from silent taps.
    let mut twin = make();
    twin.render_effect(&on_channel_0(&input), &mut out);
    let mut from_render = vec![0_i16; 600];
    Instrument::render(&mut local, &mut from_render);
    let mut from_silence = vec![0_i16; 600];
    twin.render_effect(&[&[]; CHANNELS], &mut from_silence);
    assert_eq!(from_render, from_silence);
    assert_eq!(&from_render[..256], &input[1_000 - 256..], "the line's last sound, then silence");
    assert!(from_render[256..].iter().all(|&sample| sample == 0));
    // release_all empties the memory behind the fade: the line holding
    // sound gives nothing after the fade's foot.
    let mut released = make();
    released.render_effect(&on_channel_0(&input), &mut out);
    released.release_all();
    let mut after = vec![0_i16; 1_000];
    released.render_effect(&[&[]; CHANNELS], &mut after);
    assert!(after[..2 * BLOCK].iter().any(|&sample| sample != 0));
    assert!(after[2 * BLOCK..].iter().all(|&sample| sample == 0));
    assert!(released.as_effect().unwrap().is_idle());
    assert_eq!(released.meter(5), Meter::IDLE);
}

// Verifies DEC-7769, effects.md section 4 (TODO-7797 item 9): the effects'
// codes are made by Local::effect, never by Local::new, which makes the
// instruments as before; an instrument held in storage-generic Local reads
// no tap and takes no channel, and renders as itself whatever taps it is
// given.
#[test]
fn an_instrument_is_no_effect() {
    for code in [22, 23, 24] {
        assert!(Local::new(code, 0, 0, 0).is_none(), "code {code} is made by Local::effect, not Local::new");
    }
    #[cfg(feature = "synth7")]
    {
        let code = neoteletext_audio_instruments::midi::family::synth7;
        let mut held = Local::<Vec<i16>, Vec<i32>>::instrument(code, 0, 0, 0).unwrap();
        let mut plain = Local::new(code, 0, 0, 0).unwrap();
        assert_eq!((held.reads(), held.take()), (0, 0));
        assert!(held.as_effect().is_none());
        let on = Message::Channel(ChannelMessage::new(status::NOTE_ON, 0, 60, 100));
        let banks = Banks::none();
        held.midi(&on, &banks);
        plain.midi(&on, &banks);
        let loud = vec![9_000_i16; 1_000];
        let (mut from_taps, mut alone) = (vec![0_i16; 1_000], vec![0_i16; 1_000]);
        held.render_effect(&[&loud, &loud, &loud, &loud], &mut from_taps);
        Instrument::render(&mut plain, &mut alone);
        assert_eq!(from_taps, alone);
        assert!(alone.iter().any(|&sample| sample != 0));
    }
}
