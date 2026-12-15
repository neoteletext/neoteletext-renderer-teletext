//! The effect path (DEC-7769, `neoteletext-common/docs/audio/effects.md`): the
//! devices' core's effects (`neoteletext_audio_devices::effects`), re-exported
//! whole, and beside them what the audio profile adds: each effect's codec
//! code (DEC-7769 item 4), the reading of a setup block into the messages the
//! core sizes and makes an effect from, and the effects' settings named by
//! code ([`interface`]).

#[cfg(feature = "effects")]
pub use neoteletext_audio_devices::effects::*;
pub mod interface;

#[cfg(feature = "effects")]
use crate::midi::block::{Events, Read};
#[cfg(feature = "effects")]
use crate::midi::{ChannelMessage, MOST_EVENTS, Message};

/// The effect family of codec code `code`, where this build has its
/// kernel; `None` for any other code (DEC-7769 item 4).
#[cfg(feature = "effects")]
#[must_use]
pub const fn family_of_code(code: u8) -> Option<Family> {
    match code {
        #[cfg(feature = "tapeecho")]
        crate::midi::family::tapeecho => Some(Family::tapeecho),
        #[cfg(feature = "hallreverb")]
        crate::midi::family::hallreverb => Some(Family::hallreverb),
        #[cfg(feature = "bandvocoder")]
        crate::midi::family::bandvocoder => Some(Family::bandvocoder),
        #[cfg(feature = "graphicequaliser")]
        crate::midi::family::graphicequaliser => Some(Family::graphicequaliser),
        _ => None,
    }
}

/// The codec code of effect family `family`; `None` for the pass-through,
/// which has none.
#[cfg(feature = "effects")]
#[must_use]
pub const fn code_of_family(family: Family) -> Option<u8> {
    match family.kind() {
        Some(kind) => Some(interface::code_of_kind(kind)),
        None => None,
    }
}

/// The channel messages of a setup block (an event list, MIDI-23), in
/// order, at most [`MOST_EVENTS`]: what an effect's memory is sized from
/// ([`Family::storage`]) and made with ([`AnyEffect::new`]). Every other
/// event, and the rest of a block that cannot be read past a point, is
/// left out.
#[cfg(feature = "effects")]
#[derive(Clone, Copy, Debug)]
pub struct SetupMessages {
    messages: [ChannelMessage; MOST_EVENTS],
    count: usize,
}

#[cfg(feature = "effects")]
impl SetupMessages {
    /// The channel messages of setup block `setup`.
    #[must_use]
    pub fn read(setup: &[u8]) -> Self {
        let mut read = Self { messages: [ChannelMessage::new(0, 0, 0, 0); MOST_EVENTS], count: 0 };
        for event in Events::new(setup) {
            if let Read::Event(event) = event
                && let Message::Channel(message) = event.message
                && let Some(place) = read.messages.get_mut(read.count)
            {
                *place = message;
                read.count = read.count.saturating_add(1);
            }
        }
        read
    }

    /// The messages, in the order they stand in the block.
    #[must_use]
    pub fn as_slice(&self) -> &[ChannelMessage] {
        self.messages.get(..self.count).unwrap_or(&[])
    }
}
