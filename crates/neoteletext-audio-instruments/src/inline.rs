//! A family's patch sent inline, as the messages it stands for
//! (`neoteletext-common/docs/audio/midi-architecture.md` MIDI-54 and
//! MIDI-60): what a local sound's setup block holds for a patch given at its
//! start, and what is sent to it for a patch given after
//! (`neoteletext-common/docs/script-api.md` section 3.5.4, the start's
//! `patches` and `MidiInstrument.patch`; section 3.5.5, the start's `patch`;
//! DEC-7830, TODO-7831).
//!
//! Each family's patch is checked by that family's own patch check, as the
//! server and the receiver check it (MIDI-63), and is then given as its
//! adopted interface's own message: for a family whose patch form is a
//! system exclusive message (synth6581, synth7, synth106, synth53) that one
//! message, after its `0xF0` as a block's event holds it (MIDI-27), with
//! synth60's three control changes after it; for a family whose patch form
//! is a list of control values (synthd, synth8, synth80, synth303,
//! synth808) the control changes the family document says it stands for,
//! in its order. One reading of each patch form serves every caller
//! (DEC-6462). It holds no synthesis, so it builds under the feature
//! `interface`, and it allocates nothing.

use crate::midi::{CHANNEL_MASK, ChannelMessage, Message, family, status};
use crate::synth7::interface as synth7;
use crate::synth8::interface as synth8;
use crate::synth53::interface as synth53;
use crate::synth80::interface as synth80;
use crate::synth106::interface as synth106;
use crate::synth303::interface as synth303;
use crate::synth808::interface as synth808;
use crate::synth6581::interface as synth6581;
use crate::synthd::interface as synthd;

/// The most messages one inline patch stands for: synth80's 85 control
/// changes (S80-33), the longest list of any family's patch form.
pub const MOST_PATCH_MESSAGES: usize = synth80::PATCH_BYTES;
const _: () = assert!(
    synthd::PATCH_BYTES <= MOST_PATCH_MESSAGES
        && synth8::PATCH_BYTES <= MOST_PATCH_MESSAGES
        && crate::synth303::patch::PATCH_BYTES <= MOST_PATCH_MESSAGES
        && crate::synth808::patch::PATCH_BYTES <= MOST_PATCH_MESSAGES
);

/// The bytes of one control change in synth60's patch after its system
/// exclusive message: a status and two data bytes (S106-31).
const CONTROL_CHANGE_BYTES: usize = 3;

/// Why a patch gives no messages.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refused {
    /// The code is no synthesizer family's, the variant one the family
    /// lacks, or the channel above 15: an effect has no patch (effects.md
    /// section 4 item 2).
    NoPatch,
    /// The family's own patch check refused the bytes (MIDI-63).
    Patch,
}

/// Gives the messages the patch `bytes` of the family of codec code `code`
/// and variant `variant` stands for, sent inline to the part on MIDI
/// channel `channel` less one, 0 to 15 (MIDI-60), to `out` in order, and
/// answers how many, at most [`MOST_PATCH_MESSAGES`]. `bytes` are the
/// family's patch form (MIDI-54) as its family document gives it: from the
/// `0xF0` for a system exclusive form, the values alone for a list of
/// control values. synth7's voice dump and synth106's patch message are
/// written again on `channel`, which addresses the part; the synth53
/// family's edit buffer dump and the synth6581 family's register update
/// carry no channel and are given as they are.
///
/// # Errors
/// [`Refused::NoPatch`] for a code, variant or channel with no patch;
/// [`Refused::Patch`] for bytes the family's patch check refuses. Nothing
/// is given to `out` then.
pub fn patch_messages(
    code: u8,
    variant: u8,
    bytes: &[u8],
    channel: u8,
    out: &mut dyn FnMut(Message<'_>),
) -> Result<usize, Refused> {
    if channel > CHANNEL_MASK {
        return Err(Refused::NoPatch);
    }
    match (code, variant) {
        (family::synth6581, synth6581::VARIANT_synth6581 | synth6581::VARIANT_synth8580) => {
            synth6581::check_patch(bytes).map_err(|_| Refused::Patch)?;
            out(Message::SystemExclusive(after_start(bytes)));
            Ok(1)
        }
        (family::synth7, 0) => {
            let patch = synth7::check_patch(bytes).map_err(|_| Refused::Patch)?;
            let packed = synth7::pack_patch(&patch, channel);
            out(Message::SystemExclusive(after_start(&packed)));
            Ok(1)
        }
        (family::synth106, 0 | 1) => {
            let model = if variant == 0 { synth106::Model::synth106 } else { synth106::Model::synth60 };
            let patch = synth106::check_patch(model, bytes).map_err(|_| Refused::Patch)?;
            let message = bytes.get(..synth106::PATCH_MESSAGE_BYTES).unwrap_or(&[]);
            let Ok(synth106::Exclusive::Patch { program, .. }) = synth106::read_message(message) else {
                return Err(Refused::Patch);
            };
            let mut packed = [0; synth106::MOST_PATCH_BYTES];
            let length = synth106::pack_patch(model, &patch, program, channel, &mut packed);
            let (exclusive, controls) = packed.get(..length).unwrap_or(&[]).split_at(synth106::PATCH_MESSAGE_BYTES);
            out(Message::SystemExclusive(after_start(exclusive)));
            let mut count = 1_usize;
            for &[kind, number, value] in controls.as_chunks::<CONTROL_CHANGE_BYTES>().0 {
                out(Message::Channel(ChannelMessage { status: kind, data1: number, data2: value }));
                count = count.saturating_add(1);
            }
            Ok(count)
        }
        (family::synth53, variant) if synth53::Variant::from_tag(variant).is_some() => {
            synth53::check_patch(bytes).map_err(|_| Refused::Patch)?;
            out(Message::SystemExclusive(after_start(bytes)));
            Ok(1)
        }
        (family::synthd, 0) => {
            let values = synthd::check_values(bytes).map_err(|_| Refused::Patch)?;
            synthd::control_changes(&values, channel, out);
            Ok(synthd::PATCH_BYTES)
        }
        (family::synth8, 0) => {
            let patch = synth8::check_patch(bytes).map_err(|_| Refused::Patch)?;
            for param in synth8::Param::ALL {
                out(control(channel, param.controller(), patch.get(param)));
            }
            Ok(synth8::PATCH_BYTES)
        }
        (family::synth80, 0) => {
            let patch = synth80::check_patch(bytes).map_err(|_| Refused::Patch)?;
            Ok(give(synth80::patch_messages(&patch, channel), out))
        }
        (family::synth303, 0) => {
            let patch = synth303::check_patch(bytes).map_err(|_| Refused::Patch)?;
            Ok(give(synth303::patch_messages(&patch, channel), out))
        }
        (family::synth808, 0) => {
            let patch = synth808::check_patch(bytes).map_err(|_| Refused::Patch)?;
            Ok(give(synth808::patch_messages(&patch, channel), out))
        }
        _ => Err(Refused::NoPatch),
    }
}

/// The bytes of a system exclusive message after its `0xF0` (MIDI-27).
fn after_start(bytes: &[u8]) -> &[u8] {
    bytes.split_first().map_or(&[], |(_, after)| after)
}

/// A control change on `channel`, 0 to 15.
const fn control(channel: u8, number: u8, value: u8) -> Message<'static> {
    Message::Channel(ChannelMessage::new(status::CONTROL_CHANGE, channel, number, value))
}

/// Gives every message of `messages` to `out`, answering how many.
fn give<'a>(messages: impl Iterator<Item = Message<'a>>, out: &mut dyn FnMut(Message<'_>)) -> usize {
    let mut count = 0_usize;
    for message in messages {
        out(message);
        count = count.saturating_add(1);
    }
    count
}
