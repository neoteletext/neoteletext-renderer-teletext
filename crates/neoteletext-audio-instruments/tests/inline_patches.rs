//! A family's patch as the messages it stands for, sent inline
//! (`neoteletext-common/docs/audio/midi-architecture.md` MIDI-54 and
//! MIDI-60): what a page's script puts in a local sound's setup block for
//! its start's patches and sends for `patch` after it
//! (`neoteletext-common/docs/script-api.md` sections 3.5.4 and 3.5.5;
//! DEC-7830 gap N3, TODO-7831).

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
    feature = "synth808",
    feature = "interface"
))]
#![allow(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "a test reports a failure by panicking, on data it built to a known size"
)]

use neoteletext_audio_instruments::inline::{MOST_PATCH_MESSAGES, Refused, patch_messages};
use neoteletext_audio_instruments::local::Local;
use neoteletext_audio_instruments::midi::{Banks, Message, Outcome, class, family, status};
use neoteletext_audio_instruments::watch::{Watched, accepts};
use neoteletext_audio_instruments::{
    synth7, synth8, synth53, synth80, synth106, synth303, synth808, synth6581, synthd,
};

/// A message as owned bytes: a channel message's three, or a system
/// exclusive message's bytes after its `0xF0` behind a `0xF0`.
fn owned(message: &Message<'_>) -> Vec<u8> {
    match message {
        Message::Channel(channel) => vec![channel.status, channel.data1, channel.data2],
        Message::SystemExclusive(bytes) => [&[status::SYSTEM_EXCLUSIVE][..], bytes].concat(),
        Message::RealTime(byte) => panic!("no real-time message here: {byte:#04x}"),
    }
}

/// The messages `bytes` stand for as a patch of `code` and `variant` on
/// MIDI channel `channel` less one.
fn messages(code: u8, variant: u8, bytes: &[u8], channel: u8) -> Result<Vec<Vec<u8>>, Refused> {
    let mut given = Vec::new();
    let count = patch_messages(code, variant, bytes, channel, &mut |message| given.push(owned(&message)))?;
    assert_eq!(count, given.len());
    assert!(count <= MOST_PATCH_MESSAGES);
    Ok(given)
}

/// Gives the owned message `bytes` to `local` and `watched`.
fn give(local: &mut Local, watched: &mut Watched, bytes: &[u8], banks: &Banks<'_>) -> Outcome {
    if bytes[0] == status::SYSTEM_EXCLUSIVE {
        watched.system_exclusive(&bytes[1..], banks);
        local.system_exclusive(&bytes[1..], banks)
    } else {
        watched.channel_message(bytes[0], bytes[1], bytes[2], banks);
        local.channel_message(bytes[0], bytes[1], bytes[2], banks)
    }
}

/// Each family and variant with a patch of its own form, its fields set
/// away from the default where the form makes that easy.
fn patches() -> Vec<(u8, u8, Vec<u8>)> {
    let mut registers = [0_u8; synth6581::interface::FULL_UPDATE_IDS];
    registers[21] = 0x0F;
    let synth53_dump = synth53::interface::edit_buffer_dump(&synth53::interface::Program::default_for(
        synth53::interface::Variant::synth52,
    ));
    let mut synth106 = [0; synth106::interface::MOST_PATCH_BYTES];
    let synth106_length = synth106::interface::pack_patch(
        synth106::Model::synth106,
        &synth106::interface::default_patch(synth106::Model::synth106),
        0,
        0,
        &mut synth106,
    );
    let mut synth60 = [0; synth106::interface::MOST_PATCH_BYTES];
    let synth60_length = synth106::interface::pack_patch(
        synth106::Model::synth60,
        &synth106::interface::default_patch(synth106::Model::synth60),
        0,
        0,
        &mut synth60,
    );
    vec![
        (
            family::synth6581,
            1,
            synth6581::interface::pack_patch(&synth6581::interface::Patch { values: registers }).to_vec(),
        ),
        (family::synth7, 0, synth7::interface::pack_patch(&synth7::Patch::DEFAULT, 0).to_vec()),
        (family::synth106, 0, synth106[..synth106_length].to_vec()),
        (family::synth106, 1, synth60[..synth60_length].to_vec()),
        (family::synth53, 1, synth53_dump.to_vec()),
        (family::synthd, 0, synthd::interface::pack_patch(&synthd::interface::Patch::default_patch()).to_vec()),
        (family::synth8, 0, synth8::Patch::DEFAULT.to_bytes().to_vec()),
        (family::synth80, 0, synth80::Patch::DEFAULT.to_bytes().to_vec()),
        (family::synth303, 0, synth303::Patch::DEFAULT.to_bytes().to_vec()),
        (family::synth808, 0, synth808::Patch::DEFAULT.to_bytes().to_vec()),
    ]
}

// Verifies DEC-7830 gap N3's engine part (MIDI-60, MIDI-63): every
// family's patch in its own form gives the messages it stands for, each
// one the family takes, and each taken by a local sound of the family;
// bytes the family's patch check refuses, an effect's code and a channel
// above 15 give none.
#[test]
fn every_familys_patch_gives_the_messages_it_stands_for() {
    let banks = Banks::none();
    for (code, variant, bytes) in patches() {
        let given = messages(code, variant, &bytes, 0).unwrap_or_else(|refused| panic!("{code}: {refused:?}"));
        assert_ne!(given.len(), 0);
        let mut local = Local::new(code, variant, 0, 0).unwrap();
        let mut watched = Watched::new(code, variant, &banks).unwrap();
        local.start_with(&banks, &[]);
        for message in &given {
            let parsed = if message[0] == status::SYSTEM_EXCLUSIVE {
                Message::SystemExclusive(&message[1..])
            } else {
                Message::Channel(neoteletext_audio_instruments::midi::ChannelMessage {
                    status: message[0],
                    data1: message[1],
                    data2: message[2],
                })
            };
            assert!(accepts(code, variant, &parsed), "{code} {variant}: {message:02X?}");
            assert_eq!(give(&mut local, &mut watched, message, &banks), Outcome::Applied, "{code} {variant}");
        }
        // One byte short is no patch of any form.
        assert_eq!(messages(code, variant, &bytes[..bytes.len() - 1], 0), Err(Refused::Patch), "{code}");
        assert_eq!(messages(code, variant, &bytes, 16), Err(Refused::NoPatch));
    }
    assert_eq!(messages(family::tapeecho, 0, &[], 0), Err(Refused::NoPatch));
    assert_eq!(messages(family::synth7, 1, &patches()[1].2, 0), Err(Refused::NoPatch));
}

// Verifies MIDI-60: the patch reaches the part its channel names. synth7's
// voice dump is written again on that channel, and a control-value
// family's control changes are on it; synth8's 42 values set the lower
// half's panel when sent on MIDI channel 2 (S8-12, S8-23).
#[test]
fn a_patch_is_sent_to_the_part_its_channel_names() {
    let synth7 = synth7::interface::pack_patch(&synth7::Patch::DEFAULT, 0);
    let given = messages(family::synth7, 0, &synth7, 5).unwrap();
    assert_eq!(given.len(), 1);
    assert_eq!(given[0][2], 5, "the dump's channel byte, 0n (S7-38)");
    assert_eq!(given[0][..2], synth7[..2]);
    assert_eq!(given[0][3..], synth7[3..]);

    let banks = Banks::none();
    let mut watched = Watched::new(family::synth8, 0, &banks).unwrap();
    // A slider's field: a range of 0 to 127 read as its byte.
    let (number, param) = (0_u16..)
        .zip(watched.fields())
        .find_map(|(number, field)| {
            let param = synth8::interface::param_of(number)?;
            (field.least == 0 && field.greatest == 127).then_some((number, param))
        })
        .unwrap();
    let mut bytes = synth8::Patch::DEFAULT.to_bytes();
    let default = bytes[param.byte()];
    bytes[param.byte()] = (default + 33) % 128;
    let given = messages(family::synth8, 0, &bytes, 1).unwrap();
    assert_eq!(given.len(), synth8::PATCH_BYTES);
    assert!(given.iter().all(|message| message[0] == status::CONTROL_CHANGE | 1));
    for message in &given {
        watched.channel_message(message[0], message[1], message[2], &banks);
    }
    assert_eq!(
        watched.read(class::FIELD, 1, number, &banks),
        i32::from(bytes[param.byte()]),
        "the lower half's control"
    );
    assert_eq!(watched.read(class::FIELD, 0, number, &banks), i32::from(default), "the upper half's is untouched");
}
